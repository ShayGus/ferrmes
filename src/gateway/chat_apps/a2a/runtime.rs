//! What the connection of `Agent2Agent` asks from the gateway.

use std::collections::BTreeMap;

use async_trait::async_trait;
use ferrmes_channels::{A2aForward, A2aReceipt, A2aRuntime, UrlPolicy};

use super::super::{port::Port, runner::both};

const ALLOWS_PRIVATE: &str = "HERMES_ALLOW_PRIVATE_URLS";

#[async_trait]
impl A2aRuntime for Port {
    fn ready(&self) -> bool {
        self.is_ready()
    }

    fn toolsets(&self) -> BTreeMap<String, Vec<String>> {
        let gateway = self.gateway.upgrade();
        gateway.map_or_default(|gateway| gateway.agent.registered_tools())
    }

    /// Nothing leaves without the check, also while the gateway ends.
    fn redact_for_egress(&self, reply: &str) -> String {
        const UNAVAILABLE: &str = "[redaction-unavailable]";
        self.gateway.upgrade().map_or_else(
            || UNAVAILABLE.to_owned(),
            |gateway| gateway.agent.redactor().outgoing(false).redact(reply),
        )
    }

    /// Hermes reads it under profile scope for each callback, so a change counts at once.
    fn url_policy(&self) -> UrlPolicy {
        let Some((_, bot)) = both(&self.gateway, &self.bot) else {
            return UrlPolicy::default();
        };
        let (profile, managed) = bot.live.raw_policy_layers();
        UrlPolicy::read(
            &profile,
            &managed,
            bot.live.variable(ALLOWS_PRIVATE).as_deref(),
        )
    }

    async fn forward_to_owner(&self, _request: A2aForward) -> A2aReceipt {
        A2aReceipt::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Weak;

    use ferrmes_channels::{A2aForward, A2aReceipt, A2aRuntime};

    use super::Port;

    #[tokio::test]
    async fn closed_gateway_fails_closed_for_egress_redaction_and_forwarding() {
        let port = Port::new(0, Weak::new(), Weak::new());
        assert!(!port.ready());
        assert!(port.toolsets().is_empty());
        assert_eq!(
            port.redact_for_egress("sk-proj-Synthetic0123456789abcdefABCD"),
            "[redaction-unavailable]"
        );
        let forward = A2aForward {
            profile: "other".to_owned(),
            agent: "other".to_owned(),
            tenant: String::new(),
            peer: "alice".to_owned(),
            context_id: "ctx-1".to_owned(),
            input_id: "in-1".to_owned(),
            text: "hi".to_owned(),
            timeout: 30,
        };
        assert_eq!(
            port.forward_to_owner(forward).await,
            A2aReceipt::Unavailable
        );
    }
}
