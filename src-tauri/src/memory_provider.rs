//! Domain-shaped seam for Warden's optional memory source (direction B2).
//!
//! Warden owns its conversations and execution. Memory is a PLUGGABLE
//! provider: `CinderMcpProvider` is the first implementation, speaking MCP
//! to Cinder's read-only tool face, and `LocalOnlyProvider` is the honest
//! fallback when no provider is connected. Business code in `conversations`
//! talks to this trait instead of hard-coding a dependency on `McpSession`.

use crate::llm::ToolSpec;
use crate::mcp_client::McpSession;
use serde_json::Value;

/// The three memory operations Warden needs from any provider.
///
/// `call` is intentionally domain-shaped around the tool name the server
/// advertised: Warden never copies or invents schemas, it forwards the
/// server's own `tools/list` entries verbatim. What the trait buys is a
/// replaceable source and an explicit local-only mode.
#[allow(async_fn_in_trait)] // used generically, never as a trait object
pub trait MemoryProvider: Send + Sync {
    /// Human-readable provider name for status and logs.
    fn name(&self) -> &'static str;

    /// The model-facing tool schemas this provider offers, already filtered
    /// to the allowed read-only face (plus confirmed writes).
    async fn tool_specs(&self) -> Result<Vec<ToolSpec>, String>;

    /// A short, freshness-stamped briefing for one repository path.
    async fn context(&self, repository: &str) -> Result<String, String>;

    /// One provider tool call, returning the raw text answer.
    async fn call(&self, name: &str, arguments: Value) -> Result<String, String>;

    /// Whether a live provider is actually reachable.
    fn connected(&self) -> bool {
        true
    }
}

/// Cinder over MCP — the first optional `MemoryProvider`.
pub struct CinderMcpProvider<'a> {
    session: &'a McpSession,
}

impl<'a> CinderMcpProvider<'a> {
    pub fn new(session: &'a McpSession) -> Self {
        Self { session }
    }
}

impl MemoryProvider for CinderMcpProvider<'_> {
    fn name(&self) -> &'static str {
        "Cinder"
    }

    async fn tool_specs(&self) -> Result<Vec<ToolSpec>, String> {
        let (_, tools) = self
            .session
            .ensure()
            .await
            .map_err(|e| format!("Cinder MCP unavailable: {e}"))?;
        Ok(tools
            .iter()
            .filter(|tool| {
                crate::conversations::MODEL_TOOLS.contains(&tool.name.as_str())
                    || crate::conversations::KNOWLEDGE_WRITE_TOOLS.contains(&tool.name.as_str())
            })
            .map(|tool| ToolSpec {
                kind: "function".to_string(),
                function: crate::llm::ToolFunctionSpec {
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    parameters: tool.input_schema.clone(),
                },
            })
            .collect())
    }

    async fn context(&self, repository: &str) -> Result<String, String> {
        crate::conversations::call_text(
            self.session,
            "repotory_context",
            serde_json::json!({ "path": repository }),
        )
        .await
    }

    async fn call(&self, name: &str, arguments: Value) -> Result<String, String> {
        crate::conversations::call_text(self.session, name, arguments).await
    }
}

/// Honest fallback when no memory source is connected: no tools, no briefing,
/// and any attempt to call memory is an explicit error rather than silence.
pub struct LocalOnlyProvider;

impl MemoryProvider for LocalOnlyProvider {
    fn name(&self) -> &'static str {
        "LocalOnly"
    }

    fn connected(&self) -> bool {
        false
    }

    async fn tool_specs(&self) -> Result<Vec<ToolSpec>, String> {
        Ok(Vec::new())
    }

    async fn context(&self, _repository: &str) -> Result<String, String> {
        Ok(String::new())
    }

    async fn call(&self, name: &str, _arguments: Value) -> Result<String, String> {
        Err(format!(
            "no memory provider is connected; {name} is unavailable in local-only mode"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_only_provider_is_explicitly_absent() {
        let p = LocalOnlyProvider;
        assert_eq!(p.name(), "LocalOnly");
        assert!(!p.connected());
        assert!(p.tool_specs().await.unwrap().is_empty());
        assert_eq!(p.context("/repo").await.unwrap(), "");
        let err = p.call("repotory_context", Value::Null).await.unwrap_err();
        assert!(err.contains("local-only mode"));
    }
}
