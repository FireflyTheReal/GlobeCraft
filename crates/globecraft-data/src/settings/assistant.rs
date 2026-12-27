//! The AI assistant's provider choice. API keys are not part of `settings.json`: they come from
//! the environment, the session, or (when the user opts in) `assistant-keys.json`, which only
//! the current user may read.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantPreferences {
    /// A provider preset id; empty until chosen.
    pub provider: String,
    /// Model per provider, so switching back keeps the last choice.
    pub models: BTreeMap<String, String>,
    /// Base address per provider, for local and compatible servers.
    pub base_urls: BTreeMap<String, String>,
    /// Whether keys typed in the settings are saved for the next launch.
    pub remember_keys: bool,
    /// Whether conversations are kept on this computer.
    pub keep_chats: bool,
}

impl Default for AssistantPreferences {
    fn default() -> Self {
        Self {
            provider: String::new(),
            models: BTreeMap::new(),
            base_urls: BTreeMap::new(),
            remember_keys: false,
            keep_chats: true,
        }
    }
}

/// More conversations than this are not kept: the oldest go.
const MOST_CHATS: usize = 100;
const MAX_CHAT_BYTES: u64 = 4_000_000;

/// A conversation kept on this computer; its content is the assistant's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptChat {
    pub id: u64,
    pub saved_unix: f64,
    pub content: serde_json::Value,
}

fn chats_dir() -> PathBuf {
    crate::paths::config_dir().join("assistant-chats")
}

fn chat_path(dir: &std::path::Path, id: u64) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// The conversations kept, the newest first. Reads files: call it from a background task.
pub fn load_chats() -> Vec<KeptChat> {
    read_chats(&chats_dir())
}

fn read_chats(dir: &std::path::Path) -> Vec<KeptChat> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut chats: Vec<KeptChat> = files
        .filter(|file| file.path().extension().is_some_and(|kind| kind == "json"))
        .filter(|file| {
            file.metadata()
                .is_ok_and(|about| about.len() < MAX_CHAT_BYTES)
        })
        .filter_map(|file| serde_json::from_slice(&std::fs::read(file.path()).ok()?).ok())
        .collect();
    chats.sort_by(|a, b| b.saved_unix.total_cmp(&a.saved_unix));
    chats
}

/// Writes a conversation, readable by the current user only.
pub fn save_chat(chat: &KeptChat) -> Result<(), crate::Error> {
    write_chat(&chats_dir(), chat)
}

fn write_chat(dir: &std::path::Path, chat: &KeptChat) -> Result<(), crate::Error> {
    let bytes = serde_json::to_vec(chat)?;
    crate::paths::write_atomic(&chat_path(dir, chat.id), &bytes, true)?;
    for old in read_chats(dir).iter().skip(MOST_CHATS) {
        std::fs::remove_file(chat_path(dir, old.id))?;
    }
    Ok(())
}

pub fn remove_chat(id: u64) -> Result<(), crate::Error> {
    match std::fs::remove_file(chat_path(&chats_dir(), id)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

impl AssistantPreferences {
    pub(super) fn apply(&mut self, value: &serde_json::Value) {
        super::lenient::apply(self, value, &[]);
        // The tables keep their text entries and drop the rest.
        for (field, target) in [
            ("models", &mut self.models),
            ("base_urls", &mut self.base_urls),
        ] {
            if let Some(map) = value.get(field).and_then(|v| v.as_object()) {
                *target = map
                    .iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect();
            }
        }
    }
}

pub(crate) fn keys_path() -> PathBuf {
    crate::paths::config_dir().join("assistant-keys.json")
}

/// Saved API keys by provider id (empty when none were saved or the file is unreadable).
pub fn load_keys() -> BTreeMap<String, String> {
    crate::keys::read_private(&keys_path())
}

/// Replaces the saved API keys; an empty map removes the file. Runs on the caller's thread:
/// call it from a background task.
pub fn save_keys(keys: &BTreeMap<String, String>) -> Result<(), crate::Error> {
    crate::keys::write_private(&keys_path(), keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_are_kept_up_to_a_number() {
        let dir = std::env::temp_dir().join(format!("globecraft-chats-{}", std::process::id()));
        for id in 0..MOST_CHATS as u64 + 3 {
            let chat = KeptChat {
                id,
                saved_unix: id as f64,
                content: serde_json::json!({"lines": []}),
            };
            write_chat(&dir, &chat).unwrap();
        }
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        let read = read_chats(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            (read.len(), read[0].id),
            (MOST_CHATS, MOST_CHATS as u64 + 2)
        );
        assert_eq!(read.last().unwrap().id, 3);
    }

    #[test]
    fn preferences_roundtrip_without_keys() {
        let mut prefs = AssistantPreferences {
            provider: "ollama".into(),
            remember_keys: true,
            ..Default::default()
        };
        prefs.models.insert("ollama".into(), "qwen3".into());
        let json = serde_json::to_value(&prefs).unwrap();
        assert!(
            !json.to_string().contains("key\":\""),
            "no key material in settings"
        );
        let mut restored = AssistantPreferences::default();
        restored.apply(&json);
        assert_eq!(restored, prefs);
        restored.apply(&serde_json::json!({"models": {"a": 1}, "remember_keys": "yes"}));
        assert!(restored.models.is_empty());
        assert!(restored.remember_keys);
    }
}
