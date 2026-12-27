//! The assistant's conversations between launches: each is written to its own file when a
//! run has ended, listed in a new conversation, and goes on from there.
use super::App;
use globecraft_assistant::Conversation;
use globecraft_data::settings::assistant::{KeptChat, load_chats, remove_chat, save_chat};
use serde_json::{Value, json};
use std::sync::mpsc;

#[derive(Default)]
pub(in crate::app) struct Chats {
    /// The newest first; `None` until they are read.
    pub(in crate::app) kept: Option<Vec<Chat>>,
    reading: Option<mpsc::Receiver<Vec<Chat>>>,
    /// The conversation shown, once it is kept, and how much of it is.
    current: Option<u64>,
    saved: Option<Conversation>,
}

pub(in crate::app) struct Chat {
    pub id: u64,
    pub unix: f64,
    pub conversation: Conversation,
}

impl Chat {
    fn read(kept: &KeptChat) -> Option<Self> {
        Some(Self {
            id: kept.id,
            unix: kept.saved_unix,
            conversation: Conversation::from_json(&kept.content)?,
        })
    }
}

impl App {
    /// Reads the conversations kept, once, and keeps the one shown when its run has ended.
    pub(in crate::app) fn follow_chats(&mut self) {
        let keep = self.settings.assistant.keep_chats;
        let chats = &mut self.assistant.chats;
        if let Some(read) = chats.reading.as_ref().and_then(|read| read.try_recv().ok()) {
            chats.kept = Some(read);
            chats.reading = None;
        }
        if chats.kept.is_none() && chats.reading.is_none() {
            let (sender, receiver) = mpsc::channel();
            chats.reading = Some(receiver);
            let ctx = self.ctx.clone();
            self.runtime.handle().spawn_blocking(move || {
                let _ = sender.send(load_chats().iter().filter_map(Chat::read).collect());
                ctx.request_repaint();
            });
        }
        if !keep || self.assistant.busy() {
            return;
        }
        let conversation = self.assistant.agent.as_ref().and_then(|a| a.conversation());
        let chats = &mut self.assistant.chats;
        let (Some(conversation), Some(kept)) = (conversation, &mut chats.kept) else {
            return;
        };
        if chats.saved.as_ref() == Some(&conversation) {
            return;
        }
        let unix = globecraft_core::math::now_unix();
        let id = *chats.current.get_or_insert(unix as u64);
        kept.retain(|chat| chat.id != id);
        let chat = KeptChat {
            id,
            saved_unix: unix,
            content: conversation.to_json(),
        };
        chats.saved = Some(conversation.clone());
        kept.insert(
            0,
            Chat {
                id,
                unix,
                conversation,
            },
        );
        self.runtime.handle().spawn_blocking(move || {
            if let Err(error) = save_chat(&chat) {
                globecraft_data::log_line!("Keeping the conversation failed: {error}");
            }
        });
    }

    /// The conversation shown is another from now on.
    pub(in crate::app) fn leave_chat(&mut self) {
        self.assistant.chats.current = None;
        self.assistant.chats.saved = None;
    }

    /// `assistant.resume`: goes on with a conversation kept.
    pub(in crate::app) fn resume_chat(&mut self, id: u64) -> Result<Value, String> {
        if self.assistant.busy() {
            return Err("the assistant is still answering".into());
        }
        self.ensure_agent();
        let kept = self.assistant.chats.kept.iter().flatten();
        let chat = kept.into_iter().find(|chat| chat.id == id);
        let conversation = chat
            .ok_or("no such conversation is kept")?
            .conversation
            .clone();
        self.assistant_clear();
        if let Some(agent) = &mut self.assistant.agent {
            agent.resume(&conversation);
        }
        self.assistant.chats.current = Some(id);
        // Nothing new to keep yet.
        self.assistant.chats.saved = Some(conversation);
        Ok(json!({"resumed": id}))
    }

    /// `assistant.forget`: deletes a conversation kept, or all of them.
    pub(in crate::app) fn forget_chats(&mut self, id: Option<u64>) -> Value {
        let chats = &mut self.assistant.chats;
        let mut gone = Vec::new();
        if let Some(kept) = &mut chats.kept {
            kept.retain(|chat| {
                let goes = id.is_none_or(|id| chat.id == id);
                if goes {
                    gone.push(chat.id);
                }
                !goes
            });
        }
        if chats.current.is_some_and(|current| gone.contains(&current)) {
            // The one shown stays on screen and is kept again only when it goes on.
            chats.current = None;
        }
        let ids = gone.clone();
        self.runtime.handle().spawn_blocking(move || {
            for id in ids {
                if let Err(error) = remove_chat(id) {
                    globecraft_data::log_line!("Deleting a conversation failed: {error}");
                }
            }
        });
        json!({"deleted": gone.len()})
    }
}
