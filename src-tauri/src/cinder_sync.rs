//! Optional Cinder mirror for Warden's local conversation store (direction B).
//!
//! `ConversationStore` is the single source of truth. This adapter only
//! mirrors operations to Cinder's `repotory_chat` when that MCP tool is
//! actually reachable, and imports existing shared topics once on first
//! launch. A missing or failing Cinder is audited to stderr and disables
//! further mirroring for the rest of the process — it never blocks a turn.

use crate::{conversation_store::ConversationStore, mcp_client::McpSession};
use serde_json::{Value, json};

/// One-shot migration from Cinder's shared chat history into the local store.
/// Runs only when the local store has no topics and has not been migrated yet.
pub async fn migrate_once(session: &McpSession, store: &ConversationStore) {
    if store.migration_done() || !store.is_empty() {
        return;
    }
    let list = match session
        .call_tool("repotory_chat", json!({"operation":"list"}))
        .await
    {
        Ok(raw) => match parse_tool_json(&raw) {
            Ok(value) => value,
            Err(e) => {
                eprintln!("[chat-migrate] {e}");
                return;
            }
        },
        Err(e) => {
            eprintln!("[chat-migrate] Cinder unavailable, staying local-only: {e}");
            return;
        }
    };
    let threads = list["threads"].as_array().cloned().unwrap_or_default();
    for thread in threads {
        let Some(id) = thread["id"].as_str() else {
            continue;
        };
        if let Ok(raw) = session
            .call_tool("repotory_chat", json!({"operation":"read", "thread_id":id}))
            .await
            && let Ok(value) = parse_tool_json(&raw)
            && let Err(e) = store.import_topic(&value)
        {
            eprintln!("[chat-migrate] failed to import thread {id}: {e}");
        }
    }
    if let Err(e) = store.mark_migrated() {
        eprintln!("[chat-migrate] could not record migration: {e}");
    }
}

/// Best-effort mirror of one `repotory_chat` operation. The local write has
/// already succeeded; failures here are logged once and never returned.
pub async fn mirror(session: &McpSession, arguments: Value) {
    if let Err(e) = session.call_tool("repotory_chat", arguments).await {
        eprintln!("[chat-sync] Cinder mirror skipped: {e}");
    }
}

fn parse_tool_json(raw: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(raw).map_err(|e| format!("invalid tool JSON: {e}"))?;
    // MCP text content is sometimes wrapped as [{"type":"text","text":"..."}].
    if value.is_array() && value[0]["text"].is_string() {
        return serde_json::from_str(value[0]["text"].as_str().unwrap())
            .map_err(|e| format!("invalid tool text JSON: {e}"));
    }
    Ok(value)
}
