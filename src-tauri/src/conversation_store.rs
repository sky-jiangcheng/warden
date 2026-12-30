//! Warden's local conversation store — the single source of truth for topics
//! and messages (direction B, 2026-12-30).
//!
//! Before B, shared topics lived in Cinder's SQLite via `repotory_chat`, so
//! Warden could not start or keep history without `repotory-mcp`. Here the
//! topics live in `<app_config_dir>/conversations.json` beside `repos.json`
//! and the provider config, following `RepoStore`'s JSON-file discipline:
//! no SQLite dependency, atomic replace-on-save, and a JSON shape that keeps
//! the existing Tauri commands unchanged for the frontend.
//!
//! Cinder is now an OPTIONAL sync target, never a prerequisite. Callers read
//! and write this store first; `sync.rs` mirrors best-effort when available.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const FORMAT_VERSION: u32 = 1;
const MAX_MESSAGES_PER_TOPIC: usize = 500;

fn now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    secs.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Data {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    migrated_from_cinder: bool,
    #[serde(default)]
    topics: Vec<Topic>,
    #[serde(default)]
    messages: HashMap<String, Vec<Message>>,
}

pub struct ConversationStore {
    path: PathBuf,
    data: Mutex<Data>,
}

impl ConversationStore {
    pub fn open(path: PathBuf) -> Self {
        let data = Self::read_file(&path).unwrap_or_default();
        Self {
            path,
            data: Mutex::new(data),
        }
    }

    fn read_file(path: &Path) -> Result<Data, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let data: Data = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if data.version > FORMAT_VERSION {
            return Err(format!(
                "unsupported conversation store version {}",
                data.version
            ));
        }
        Ok(data)
    }

    /// Apply `mutate` to a copy of the state and persist it before swapping it
    /// in. A failed disk write leaves both memory and disk untouched, so a
    /// retry can replay the same immutable message id without a split brain.
    fn commit(&self, mutate: impl FnOnce(&mut Data) -> Result<(), String>) -> Result<(), String> {
        let mut data = self.data.lock().map_err(|_| "store lock poisoned")?.clone();
        mutate(&mut data)?;
        self.persist(&data)?;
        *self.data.lock().map_err(|_| "store lock poisoned")? = data;
        Ok(())
    }

    fn persist(&self, data: &Data) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, body).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn migration_done(&self) -> bool {
        self.data
            .lock()
            .map(|d| d.migrated_from_cinder)
            .unwrap_or(false)
    }

    pub fn mark_migrated(&self) -> Result<(), String> {
        self.commit(|data| {
            data.migrated_from_cinder = true;
            Ok(())
        })
    }

    pub fn is_empty(&self) -> bool {
        self.data
            .lock()
            .map(|d| d.topics.is_empty())
            .unwrap_or(true)
    }

    /// Import one Cinder chat read result into the local store. Idempotent on
    /// topic and message ids; existing local content is never overwritten.
    pub fn import_topic(&self, value: &Value) -> Result<bool, String> {
        let thread = value["thread"].as_object().ok_or("missing thread")?;
        let id = thread["id"]
            .as_str()
            .ok_or("missing thread id")?
            .to_string();
        let title = thread["title"].as_str().unwrap_or("新主题").to_string();
        let path = thread["path"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let created_at = thread["createdAt"].as_str().unwrap_or("").to_string();
        let updated_at = thread["updatedAt"].as_str().unwrap_or("").to_string();
        let raw_messages = value["messages"].as_array();
        let mut messages: Vec<Message> = match raw_messages {
            Some(items) => items
                .iter()
                .filter_map(|m| serde_json::from_value::<Message>(m.clone()).ok())
                .collect(),
            None => Vec::new(),
        };

        let mut inserted = false;
        self.commit(|data| {
            inserted = if data.topics.iter().any(|t| t.id == id) {
                false
            } else {
                data.topics.push(Topic {
                    id: id.clone(),
                    title: title.clone(),
                    path: path.clone(),
                    created_at: created_at.clone(),
                    updated_at: updated_at.clone(),
                });
                true
            };
            let entry = data.messages.entry(id.clone()).or_default();
            let known: Vec<String> = entry.iter().map(|m| m.id.clone()).collect();
            messages.retain(|m| !known.contains(&m.id));
            entry.extend(messages.iter().cloned());
            if entry.len() > MAX_MESSAGES_PER_TOPIC {
                let excess = entry.len() - MAX_MESSAGES_PER_TOPIC;
                entry.drain(..excess);
            }
            Ok(())
        })?;
        Ok(inserted)
    }

    pub fn list(&self, path: Option<String>) -> Result<Value, String> {
        let data = self.data.lock().map_err(|_| "store lock poisoned")?;
        let scope = path.unwrap_or_default();
        let mut threads: Vec<&Topic> = data
            .topics
            .iter()
            .filter(|t| t.path.as_deref().unwrap_or("") == scope)
            .collect();
        threads.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(json!({ "threads": threads }))
    }

    pub fn create(&self, id: String, title: String, path: Option<String>) -> Result<Value, String> {
        super_valid_id(&id)?;
        validate_title(&title)?;
        let at = now();
        let topic = Topic {
            id: id.clone(),
            title: title.clone(),
            path: path.clone().filter(|p| !p.is_empty()),
            created_at: at.clone(),
            updated_at: at,
        };
        let value = serde_json::to_value(&topic).map_err(|e| e.to_string())?;
        self.commit(|data| {
            if data.topics.iter().any(|t| t.id == id) {
                return Err("conversation id already exists".into());
            }
            data.topics.push(topic.clone());
            data.messages.entry(id.clone()).or_default();
            Ok(())
        })?;
        Ok(json!({ "thread": value }))
    }

    pub fn read(&self, thread_id: &str) -> Result<Value, String> {
        let data = self.data.lock().map_err(|_| "store lock poisoned")?;
        let topic = data
            .topics
            .iter()
            .find(|t| t.id == thread_id)
            .ok_or("conversation not found")?;
        let mut messages: Vec<&Message> = data
            .messages
            .get(thread_id)
            .map(|m| m.iter().collect())
            .unwrap_or_default();
        if messages.len() > MAX_MESSAGES_PER_TOPIC {
            messages.drain(..messages.len() - MAX_MESSAGES_PER_TOPIC);
        }
        Ok(json!({
            "thread": serde_json::to_value(topic).map_err(|e| e.to_string())?,
            "messages": messages,
        }))
    }

    pub fn rename(&self, thread_id: &str, title: String) -> Result<Value, String> {
        validate_title(&title)?;
        let mut value = Value::Null;
        self.commit(|data| {
            let topic = data
                .topics
                .iter_mut()
                .find(|t| t.id == thread_id)
                .ok_or("conversation not found")?;
            topic.title = title.clone();
            topic.updated_at = now();
            value = serde_json::to_value(&topic).map_err(|e| e.to_string())?;
            Ok(())
        })?;
        Ok(json!({ "thread": value }))
    }

    pub fn set_path(&self, thread_id: &str, path: Option<String>) -> Result<Value, String> {
        let mut value = Value::Null;
        self.commit(|data| {
            let topic = data
                .topics
                .iter_mut()
                .find(|t| t.id == thread_id)
                .ok_or("conversation not found")?;
            topic.path = path.clone().filter(|p| !p.is_empty());
            topic.updated_at = now();
            value = serde_json::to_value(&topic).map_err(|e| e.to_string())?;
            Ok(())
        })?;
        Ok(json!({ "thread": value }))
    }

    /// Append an immutable message. An identical re-append is idempotent,
    /// which is what makes a failed-reply replay safe; a conflicting id is
    /// refused rather than silently overwritten.
    pub fn append(
        &self,
        thread_id: &str,
        id: &str,
        role: &str,
        content: &str,
        source: &str,
        reply_to: Option<&str>,
    ) -> Result<Value, String> {
        {
            let data = self.data.lock().map_err(|_| "store lock poisoned")?;
            if !data.topics.iter().any(|t| t.id == thread_id) {
                return Err("conversation not found".into());
            }
            if let Some(existing) = data
                .messages
                .get(thread_id)
                .and_then(|m| m.iter().find(|m| m.id == id))
            {
                if existing.role != role
                    || existing.content != content
                    || existing.source != source
                    || existing.reply_to.as_deref() != reply_to
                {
                    return Err("messageId already belongs to a different immutable message".into());
                }
                // Already durable with identical content: no disk write needed.
                return Ok(json!({ "message": existing }));
            }
        }
        let mut value = Value::Null;
        self.commit(|data| {
            let entry = data.messages.entry(thread_id.to_string()).or_default();
            let message = Message {
                id: id.to_string(),
                role: role.to_string(),
                content: content.to_string(),
                source: source.to_string(),
                reply_to: reply_to.map(str::to_string),
                created_at: now(),
            };
            value = serde_json::to_value(&message).map_err(|e| e.to_string())?;
            entry.push(message);
            if entry.len() > MAX_MESSAGES_PER_TOPIC {
                let excess = entry.len() - MAX_MESSAGES_PER_TOPIC;
                entry.drain(..excess);
            }
            if let Some(topic) = data.topics.iter_mut().find(|t| t.id == thread_id) {
                topic.updated_at = now();
            }
            Ok(())
        })?;
        Ok(json!({ "message": value }))
    }
}

fn super_valid_id(id: &str) -> Result<(), String> {
    let valid = id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    if valid {
        Ok(())
    } else {
        Err("conversation id must be a UUID supplied by the caller".into())
    }
}

fn validate_title(title: &str) -> Result<(), String> {
    if title.trim().is_empty() || title.chars().count() > 160 {
        return Err("title must contain 1–160 characters".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> ConversationStore {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        ConversationStore::open(std::env::temp_dir().join(format!(
            "warden-local-store-{}-{}-{}.json",
            std::process::id(),
            now(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )))
    }

    #[test]
    fn topics_and_messages_survive_reopen() {
        let path = std::env::temp_dir().join(format!(
            "warden-local-store-reopen-{}-{}.json",
            std::process::id(),
            now()
        ));
        let id = "11111111-1111-4111-8111-111111111111";
        {
            let s = ConversationStore::open(path.clone());
            s.create(id.into(), "第一主题".into(), Some("/tmp/repo".into()))
                .unwrap();
            s.append(id, "m1", "user", "你好", "warden", None).unwrap();
            s.append(id, "m1-reply", "assistant", "你好呀", "warden", Some("m1"))
                .unwrap();
        }
        let s = ConversationStore::open(path.clone());
        let read = s.read(id).unwrap();
        assert_eq!(read["thread"]["title"], "第一主题");
        assert_eq!(read["thread"]["path"], "/tmp/repo");
        assert_eq!(read["messages"].as_array().unwrap().len(), 2);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn append_is_idempotent_and_refuses_conflicts() {
        let s = store();
        let id = "22222222-2222-4222-8222-222222222222";
        s.create(id.into(), "主题".into(), None).unwrap();
        s.append(id, "m1", "user", "A", "warden", None).unwrap();
        s.append(id, "m1", "user", "A", "warden", None).unwrap();
        assert_eq!(s.read(id).unwrap()["messages"].as_array().unwrap().len(), 1);
        assert!(s.append(id, "m1", "user", "B", "warden", None).is_err());
    }

    #[test]
    fn list_filters_by_repository_scope() {
        let s = store();
        let a = "33333333-3333-4333-8333-333333333333";
        let b = "44444444-4444-4444-8444-444444444444";
        s.create(a.into(), "已挂仓库".into(), Some("/tmp/repo".into()))
            .unwrap();
        s.create(b.into(), "未挂仓库".into(), None).unwrap();
        assert_eq!(
            s.list(Some("/tmp/repo".into())).unwrap()["threads"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            s.list(None).unwrap()["threads"].as_array().unwrap().len(),
            1
        );
    }

    #[test]
    fn import_topic_is_idempotent() {
        let s = store();
        let id = "55555555-5555-4555-8555-555555555555";
        let value = json!({
            "thread": {"id": id, "title": "来自 Cinder", "path": "", "createdAt": "1", "updatedAt": "2"},
            "messages": [{"id":"m1","role":"user","content":"旧问题","source":"vscode"}]
        });
        assert!(s.import_topic(&value).unwrap());
        assert!(!s.import_topic(&value).unwrap());
        assert_eq!(s.read(id).unwrap()["messages"].as_array().unwrap().len(), 1);
    }
}
