//! Looks at each answer of another gateway, and keeps the state of the way to it. When the room is gone, nothing more
//! goes out with its permit. A permit that ends soon gets a new one before the next turn.

use serde_json::{Value, json};

use super::runtime_error;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    automation::rooms::{
        driver::can,
        links::{catalog::Catalog, task},
        remote::http::{changed, dropped},
    },
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
    },
    turn::tools::{or_nothing, set_all, tell},
};

const ASK: &str =
    "tui_gateway.hosted_room_service:_RouteStatusPeerClient.__getattr__.<locals>.tracked";
/// Whether a permit ends soon.
const ENDS_SOON: &str = "gateway.hosted_room_peer:room_grant_needs_dispatch_refresh";
const FIELDS: [&str; 6] = [
    "client",
    "live",
    "on_ready",
    "on_refreshed",
    "on_reauthorization",
    "on_unavailable",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:_RouteStatusPeerClient.__init__",
        |call| async {
            let own = FIELDS.map(|name| (format!("_{name}"), json!(Live::argument(call, name))));
            let rows: Vec<_> = own
                .iter()
                .map(|(name, value)| (name.as_str(), value.clone()))
                .collect();
            set_all(&Live::argument(call, "self"), &rows).await
        }
    )
    .keeps(&FIELDS),
    flow!(
        "tui_gateway.hosted_room_service:_RouteStatusPeerClient.__getattr__",
        |call, name: String| async {
            let own = Live::argument(call, "self");
            let client = own.part("_client").await?;
            let value = own.made_by("builtins:getattr", (&client, &name)).await?;
            let can_ask: bool = own.function("builtins:callable", [&value]).await?;
            if !can_ask {
                return Ok(value);
            }
            own.callback(
                ASK,
                json!({"tracked": own, "step": name, "ask": value}),
                &[],
            )
            .await
        }
    ),
    inner!(ASK, |call| async {
        let step: String = call.get("step").unwrap_or_default();
        let named = call.others(&["ask", "step", "tracked"]);
        let named = Dictionary::or_empty(Some(&named.into()));
        let client = Tracked(Live::argument(call, "tracked"));
        client.ask(&step, &Live::argument(call, "ask"), named).await
    })
    .keeps(&["ask", "tracked"]),
];

/// `tui_gateway.hosted_room_service:_RouteStatusPeerClient` of Hermes.
struct Tracked<'a>(Live<'a>);

impl<'a> Tracked<'a> {
    async fn ask(
        &self,
        step: &str,
        ask: &Live<'a>,
        mut named: Dictionary,
    ) -> Done<Option<Live<'a>>> {
        if !self.0.call::<bool>("_live", ()).await? {
            return Err(dropped());
        }
        if matches!(step, "dispatch" | "recover_dispatch") && named.has("grant") {
            self.renew(&mut named).await?;
        }
        let answer = match except(ask.make_named("", (), named.into()).await)? {
            Ok(answer) => answer,
            Err(error) => {
                if *error.field("needs_reauthorization") == true {
                    tell(&self.0, "_on_reauthorization", ()).await?;
                } else if *error.field("not_admitted") == true {
                    tell(&self.0, "_on_unavailable", ()).await?;
                }
                return Err(error);
            }
        };
        if step != "prepare" {
            tell(&self.0, "_on_ready", ()).await?;
        }
        Ok(answer)
    }

    async fn ends_soon(&self, grant: &Value, more: Value) -> Done<bool> {
        self.0.other(ENDS_SOON).call_named("", [grant], more).await
    }

    /// Asks for a new permit when the old one ends soon. When the other gateway gives none, the old one still counts
    /// to its end. `tui_gateway.hosted_room_service:_RouteStatusPeerClient._refresh_grant` of Hermes.
    async fn renew(&self, named: &mut Dictionary) -> Done<()> {
        let grant = named.value("grant");
        if !self.ends_soon(&grant, json!({})).await? {
            return Ok(());
        }
        let task = task::task(&named.value("dispatch"))?;
        let client = self.0.part("_client").await?;
        if !can(&client, "refresh_grant").await? {
            return Ok(());
        }
        let part = |name: &str| or_nothing(&task.value(name));
        let (catalog, policy) = (part("capability_digest"), part("execution_policy_digest"));
        let ask = json!({
            "grant": grant, "capability_digest": catalog, "execution_policy_digest": policy,
        });
        let new: Dictionary = match except(client.call_named("refresh_grant", (), ask).await)? {
            Ok(new) => new,
            Err(error) => {
                let is_over = *error.field("needs_reauthorization") == true
                    || self.ends_soon(&grant, json!({"leeway_seconds": 0})).await?;
                if is_over {
                    tell(&self.0, "_on_reauthorization", ()).await?;
                    return Err(error);
                }
                return Ok(());
            }
        };
        let replacement = or_nothing(&new.value("grant"));
        if replacement.is_empty() {
            return Err(runtime_error("peer returned no refreshed room grant"));
        }
        let given = new.value("catalog");
        let given = if given.is_null() {
            None
        } else {
            Some(Catalog::of(&given)?)
        };
        if let Some(given) = &given
            && let Some(error) = changed(given, Some(&catalog), Some(&policy))
        {
            tell(&self.0, "_on_reauthorization", ()).await?;
            return Err(error);
        }
        let given = given.map(Catalog::in_python);
        let before = json!({"previous": grant});
        let keep = self
            .0
            .call_named::<()>("_on_refreshed", (&replacement, given), before);
        keep.await?;
        named.put("grant", replacement);
        Ok(())
    }
}
