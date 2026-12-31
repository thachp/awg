//! Exact reviewed hosted assistant identities. Never grant an arbitrary MCP client
//! a health-data permission based solely on its display name or redirect URI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assistant {
    ChatGpt,
    Claude,
    Grok,
}
pub const CHATGPT: &str = "https://chatgpt.com/oauth/client.json";
pub const CLAUDE: &str = "https://claude.ai/oauth/mcp-oauth-client-metadata";
pub const CLAUDE_CONFIDENTIAL: &str =
    "https://claude.ai/oauth/mcp-oauth-client-metadata/confidential_client";
pub const GROK: &str = "https://grok.com/oauth/mcp-client.json";
impl Assistant {
    pub fn from_client(id: &str) -> Option<Self> {
        match id {
            CHATGPT => Some(Self::ChatGpt),
            CLAUDE | CLAUDE_CONFIDENTIAL => Some(Self::Claude),
            GROK => Some(Self::Grok),
            _ => None,
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "chatgpt" => Some(Self::ChatGpt),
            "claude" => Some(Self::Claude),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::ChatGpt => "chatgpt",
            Self::Claude => "claude",
            Self::Grok => "grok",
        }
    }
    pub fn grant_id(self) -> &'static str {
        match self {
            Self::ChatGpt => CHATGPT,
            Self::Claude => CLAUDE,
            Self::Grok => GROK,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::ChatGpt => "ChatGPT",
            Self::Claude => "Claude",
            Self::Grok => "Grok",
        }
    }
    pub fn supports_real(self) -> bool {
        self != Self::Grok
    }
    #[cfg(target_arch = "wasm32")]
    pub fn available(self, env: &worker::Env) -> bool {
        match self {
            Self::ChatGpt => true,
            Self::Claude => env
                .var("AWG_CLAUDE_MCP_MODE")
                .ok()
                .is_some_and(|v| v.to_string() == "enabled"),
            Self::Grok => env
                .var("AWG_GROK_DEMO_MODE")
                .ok()
                .is_some_and(|v| v.to_string() == "enabled"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_reviewed_client_ids() {
        assert_eq!(
            Assistant::from_client(CLAUDE_CONFIDENTIAL),
            Some(Assistant::Claude)
        );
        assert_eq!(Assistant::from_client(CLAUDE).unwrap().grant_id(), CLAUDE);
        assert!(Assistant::from_client("https://claude.ai/attacker").is_none());
        assert!(Assistant::from_client(
            "https://claude.ai.evil.invalid/oauth/mcp-oauth-client-metadata"
        )
        .is_none());
        assert_ne!(Assistant::Claude.grant_id(), Assistant::ChatGpt.grant_id());
    }
}
