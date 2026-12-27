//! A conversation as it is kept between launches: what was said and which commands ran, in
//! no provider's format, so it goes on with any model. Results of commands and pictures are
//! not kept.
use crate::agent::{Agent, Entry};
use crate::compact;
use crate::provider::Turn;
use serde_json::{Value, json};

/// A title is cut to so many characters.
const TITLE_CHARS: usize = 60;
/// Longer conversations keep their end.
const MOST_LINES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    User,
    Assistant,
    /// A command the model ran.
    Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub speaker: Speaker,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    pub lines: Vec<Line>,
}

impl Conversation {
    /// The first thing asked, on one line.
    pub fn title(&self) -> String {
        let first = self.lines.iter().find(|line| line.speaker == Speaker::User);
        let words = first.map_or("", |line| line.text.as_str());
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        match words.char_indices().nth(TITLE_CHARS) {
            Some((end, _)) => format!("{}…", words[..end].trim_end()),
            None => words,
        }
    }

    pub fn to_json(&self) -> Value {
        let lines = self.lines.iter().map(|line| {
            let speaker = match line.speaker {
                Speaker::User => "user",
                Speaker::Assistant => "assistant",
                Speaker::Command => "command",
            };
            json!([speaker, line.text])
        });
        json!({"version": 1, "lines": lines.collect::<Vec<_>>()})
    }

    /// `None` for anything but a conversation somebody asked something in.
    pub fn from_json(value: &Value) -> Option<Self> {
        let lines: Vec<Line> = value["lines"]
            .as_array()?
            .iter()
            .filter_map(|line| {
                let speaker = match line[0].as_str()? {
                    "user" => Speaker::User,
                    "assistant" => Speaker::Assistant,
                    "command" => Speaker::Command,
                    _ => return None,
                };
                let text = line[1].as_str()?.to_owned();
                Some(Line { speaker, text })
            })
            .collect();
        let asked = lines.iter().any(|line| line.speaker == Speaker::User);
        asked.then_some(Self { lines })
    }
}

impl Agent {
    /// The conversation so far, to keep; `None` before anything was asked.
    pub fn conversation(&self) -> Option<Conversation> {
        let line = |speaker, text: &str| Line {
            speaker,
            text: text.to_owned(),
        };
        let mut lines: Vec<Line> = (self.transcript.iter())
            .filter_map(|entry| match entry {
                Entry::User(text) => Some(line(Speaker::User, text)),
                Entry::Assistant(text) => Some(line(Speaker::Assistant, text)),
                Entry::Tool { summary, error, .. } => {
                    (!error).then(|| line(Speaker::Command, summary))
                }
                Entry::Error(_) | Entry::Note(_) | Entry::Usage(_) => None,
            })
            .collect();
        lines.drain(..lines.len().saturating_sub(MOST_LINES));
        let asked = lines.iter().any(|line| line.speaker == Speaker::User);
        asked.then_some(Conversation { lines })
    }

    /// Goes on with a conversation kept: the model is told what was said and which commands
    /// ran.
    pub fn resume(&mut self, conversation: &Conversation) {
        self.clear();
        let mut turns: Vec<Turn> = Vec::new();
        for Line { speaker, text } in &conversation.lines {
            self.transcript.push(match speaker {
                Speaker::User => Entry::User(text.clone()),
                Speaker::Assistant => Entry::Assistant(text.clone()),
                Speaker::Command => Entry::Tool {
                    name: String::new(),
                    summary: text.clone(),
                    result: String::new(),
                    error: false,
                },
            });
            let said = match speaker {
                Speaker::User => compact::escape_user(text).to_string(),
                Speaker::Assistant => text.clone(),
                Speaker::Command => format!("(ran {text})"),
            };
            let user = *speaker == Speaker::User;
            // Turns of one side after the other: what follows on the same side joins.
            match turns.last_mut() {
                Some(Turn::User(last, _)) if user => {
                    last.push_str("\n\n");
                    last.push_str(&said);
                }
                Some(Turn::Assistant { text: last, .. }) if !user => {
                    last.push('\n');
                    last.push_str(&said);
                }
                _ if user => turns.push(Turn::User(said, None)),
                // A conversation begins with the user.
                None => {}
                _ => turns.push(Turn::Assistant {
                    text: said,
                    calls: Vec::new(),
                    native: None,
                }),
            }
        }
        self.restore(turns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Config;

    #[test]
    fn a_conversation_is_kept_and_goes_on() {
        let line = |speaker, text: &str| Line {
            speaker,
            text: text.into(),
        };
        let kept = Conversation {
            lines: vec![
                line(Speaker::User, "Fly to   Paris\nplease"),
                line(Speaker::Command, "camera.flyTo {\"lat\":48.9}"),
                line(Speaker::Assistant, "Here is Paris."),
            ],
        };
        assert_eq!(kept.title(), "Fly to Paris please");
        let read = Conversation::from_json(&kept.to_json()).unwrap_or_default();
        assert_eq!(read, kept);
        let mut agent = Agent::new(Config::from_env("ollama"));
        assert_eq!(agent.conversation(), None);
        agent.resume(&read);
        assert_eq!(agent.conversation(), Some(kept));
        assert_eq!(agent.transcript.len(), 3);
        for wrong in [json!({}), json!({"lines": [["assistant", "x"]]}), json!(3)] {
            assert_eq!(Conversation::from_json(&wrong), None, "{wrong}");
        }
    }
}
