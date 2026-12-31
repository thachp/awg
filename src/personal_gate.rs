//! Deployment activation is independent of stored consumer consent and grants.
//! A paused deployment must not erase the user's evidence or prevent rights requests.
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PersonalGate {
    pub fixture: bool,
    pub collect: bool,
    pub mcp: bool,
}

impl PersonalGate {
    pub fn new(mode: &str, mcp_mode: &str, fixture_owner: bool) -> Self {
        if mode == "test" && fixture_owner {
            return Self {
                fixture: true,
                collect: true,
                mcp: true,
            };
        }
        // Pausing real collection suspends all real MCP access, including writes.
        // Legacy enabled without the explicit second flag activates web only.
        let collect = mode == "enabled";
        Self {
            fixture: false,
            collect,
            mcp: collect && mcp_mode == "enabled",
        }
    }

    pub fn preserve_real_rights(self, real_state: &Value) -> Self {
        if self.fixture && (real_state["hasJournal"] == true || real_state["deleted"] == true) {
            Self::default()
        } else {
            self
        }
    }

    pub fn web_visible(self, state: &Value) -> bool {
        self.collect || state["hasJournal"] == true || state["deleted"] == true
    }

    pub fn web_action(self, body: &Value) -> bool {
        match body["action"].as_str() {
            Some("accept_collection" | "log") => self.collect,
            Some("set_assistant") => self.mcp || (body["read"] == false && body["write"] == false),
            Some("list" | "export" | "audit" | "void" | "delete" | "withdraw_collection") => true,
            _ => false,
        }
    }

    pub fn decorate(self, mut state: Value) -> Value {
        state["testMode"] = Value::Bool(self.fixture);
        state["collectionAvailable"] = Value::Bool(self.collect);
        state["assistantAvailable"] = Value::Bool(self.mcp);
        // Do not modify stored grants or suggest they can operate while paused.
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn default_and_unknown_flags_deny_collection_and_mcp() {
        for mode in ["", "disabled", "unknown", "test", "ENABLED"] {
            assert_eq!(
                PersonalGate::new(mode, "enabled", false),
                PersonalGate::default()
            );
        }
        assert!(!PersonalGate::new("enabled", "", false).mcp);
        assert!(!PersonalGate::new("enabled", "unknown", false).mcp);
        assert!(PersonalGate::new("enabled", "enabled", false).mcp);
        assert!(!PersonalGate::new("", "enabled", true).mcp);
    }
    #[test]
    fn fixture_remains_allowlisted_and_isolated() {
        let gate = PersonalGate::new("test", "", true);
        assert!(gate.fixture && gate.collect && gate.mcp);
        assert_eq!(
            gate.preserve_real_rights(&json!({"hasJournal":true})),
            PersonalGate::default()
        );
        assert_eq!(
            gate.preserve_real_rights(&json!({"deleted":true})),
            PersonalGate::default()
        );
        assert_eq!(
            gate.preserve_real_rights(&json!({"hasJournal":false})),
            gate
        );
        assert_eq!(
            PersonalGate::new("test", "enabled", false),
            PersonalGate::default()
        );
    }
    #[test]
    fn paused_journal_rights_and_deletion_status_remain_visible() {
        let paused = PersonalGate::default();
        assert!(!paused.web_visible(&json!({"hasJournal":false})));
        assert!(paused.web_visible(&json!({"hasJournal":true})));
        assert!(paused.web_visible(&json!({"deleted":true})));
        for action in [
            "list",
            "export",
            "audit",
            "void",
            "delete",
            "withdraw_collection",
        ] {
            assert!(paused.web_action(&json!({"action":action})), "{action}");
        }
        for action in ["accept_collection", "log", "unknown"] {
            assert!(!paused.web_action(&json!({"action":action})), "{action}");
        }
        assert!(paused.web_action(&json!({"action":"set_assistant","read":false,"write":false})));
        for (read, write) in [(true, false), (false, true), (true, true)] {
            assert!(
                !paused.web_action(&json!({"action":"set_assistant","read":read,"write":write}))
            );
        }
        assert!(!paused.web_action(&json!({"action":"set_assistant","read":false})));
        let state =
            paused.decorate(json!({"collection":true,"assistant":{"read":true,"write":true}}));
        assert_eq!(state["collection"], true);
        assert_eq!(state["assistant"]["read"], true);
        assert_eq!(state["collectionAvailable"], false);
        assert_eq!(state["assistantAvailable"], false);
    }
    #[test]
    fn web_only_can_collect_but_cannot_grant_mcp() {
        let web = PersonalGate::new("enabled", "", false);
        assert!(web.web_visible(&json!({"hasJournal":false})));
        assert!(web.web_action(&json!({"action":"accept_collection"})));
        assert!(web.web_action(&json!({"action":"log"})));
        assert!(!web.web_action(&json!({"action":"set_assistant","read":true,"write":false})));
        assert!(web.web_action(&json!({"action":"set_assistant","read":false,"write":false})));
    }
}
