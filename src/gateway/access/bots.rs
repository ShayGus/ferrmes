//! The last check of a sender, with the limit for bots that answer each other. It is a part of
//! `gateway/authz_mixin.py` of Hermes. `loops.rs` counts the messages, and `rights.rs` has the lists.

use serde_json::{Value, json};

use super::adapters::{Gateway, object};
use crate::gateway::rules::{
    Answer, HermesError, Rule,
    live::{Live, Scope},
    values::{AnyText, Object, Truth, Tuple, is_true, to_text},
};

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._is_user_authorized",
        BOT,
        |call| {
            Box::pin(async move { Some(Answer::result(Gateway::of(&call).is_authorized().await)) })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._bot_loop_guard_instance",
        &[],
        |call| Box::pin(async move { Some(object(Gateway::of(&call).guard().await.map(Some))) }),
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._bot_loop_guard_conversation",
        BOT,
        |call| {
            Box::pin(async move { Some(Answer::result(Gateway::of(&call).talk("source").await)) })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._admit_bot_message",
        BOT,
        |call| {
            Box::pin(async move {
                let answer = Gateway::of(&call).admit_message().await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._admit_bot_chain",
        &[
            ".event.source.is_bot",
            ".event.source.platform.value",
            ".event.source.chat_id",
            ".event.source.user_id",
            ".event.internal",
            ".event.text",
        ],
        |call| {
            Box::pin(async move {
                let answer = Gateway::of(&call).admit_chain().await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._note_bot_reply",
        BOT,
        |call| {
            Box::pin(async move {
                let answer = Gateway::of(&call).note_answer().await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._hold_bot_chain_after_failure",
        BOT,
        |call| {
            Box::pin(async move {
                let answer = Gateway::of(&call).note_end_of_turn().await;
                Some(Answer::result(answer))
            })
        },
    ),
    Rule::flow(
        "gateway.authz_mixin:GatewayAuthorizationMixin._resume_candidates_when_prepared",
        &[],
        |call| {
            Box::pin(async move {
                let homes = call.get("homes")?;
                let answer = Gateway::of(&call).resume_after_loading(homes).await;
                Some(Answer::result(answer))
            })
        },
    ),
];

const BOT: &[&str] = &[
    ".source.is_bot",
    ".source.platform.value",
    ".source.chat_id",
    ".source.user_id",
];

const GUARD: &str = "_bot_loop_guard";

impl<'a> Gateway<'a> {
    /// The limits. The first call makes them, and two calls at the same time get the same ones.
    async fn guard(&self) -> Result<Live<'a>, HermesError> {
        if let Some(guard) = self.this.child(GUARD).await? {
            return Ok(guard);
        }
        let new = self.name("gateway.authz_mixin:BotLoopGuard");
        let new = new.make("", json!([]), json!({})).await?;
        if let Some(fields) = self.this.child("__dict__").await? {
            let args = json!([GUARD, new]);
            fields.make("setdefault", args, json!({})).await?;
        }
        let guard = self.this.child(GUARD).await?;
        guard.ok_or_else(|| HermesError::new("builtins:RuntimeError", "no bot loop guard"))
    }

    /// The conversation that a limit belongs to, with all its bots: the profile, the app and the chat.
    async fn talk(&self, source: &str) -> Result<Value, HermesError> {
        let args = json!([Object::argument(source)]);
        let profile = self
            .this
            .call("_adapter_profile_for_source", args, json!({}));
        let profile: Option<String> = profile.await?;
        let app: Option<String> = self.call.need(&format!(".{source}.platform.value"));
        let chat = self.id(&format!(".{source}.chat_id")).await?;
        let items = (profile.unwrap_or_default(), app.unwrap_or_default(), chat);
        Ok(json!(Tuple { items }))
    }

    /// `str(value or "")`.
    async fn id(&self, need: &str) -> Result<String, HermesError> {
        if let Some(AnyText(id)) = self.call.need(need) {
            return Ok(id);
        }
        let write = self.name("builtins:str");
        let value = Object::argument(need.trim_start_matches('.'));
        write.call("", json!([value]), json!({})).await
    }

    fn is_bot(&self, need: &str) -> bool {
        self.call.need(need).is_some_and(|Truth(is_bot)| is_bot)
    }

    /// For the log. `None` of Python has a text too.
    fn shown(&self, need: &str) -> String {
        let value: Value = self.call.need(need).unwrap_or_default();
        to_text(&value).unwrap_or_default()
    }

    async fn is_authorized(&self) -> Result<bool, HermesError> {
        let source = json!([Object::argument("source")]);
        let named =
            json!({"allow_adapter_delegation": Object::argument("allow_adapter_delegation")});
        let Truth(has_right) = self
            .this
            .call("_principal_authorized", source, named)
            .await?;
        if !has_right || !self.is_bot(".source.is_bot") {
            return Ok(has_right);
        }
        let talk = json!([self.talk("source").await?]);
        let Truth(waits) = self.guard().await?.call("blocked", talk, json!({})).await?;
        Ok(!waits)
    }

    /// Counts a message of a bot. The answer is no while there were too many of them.
    async fn admit_message(&self) -> Result<Value, HermesError> {
        if !self.is_bot(".source.is_bot") {
            return Ok(true.into());
        }
        let talk = json!([self.talk("source").await?]);
        let guard = self.guard().await?;
        let answer = guard.call("admit", talk, json!({}));
        let Tuple {
            items: (is_allowed, state),
        }: Tuple<(Value, Value)> = answer.await?;
        if state == "tripped" {
            let app: Option<String> = self.call.need(".source.platform.value");
            tracing::warn!(
                "Bot loop guard is dropping bot messages in {} chat {}: bot {} sent one message too many for the \
                 window, cooling down (gateway.bot_loop_guard in config.yaml).",
                app.unwrap_or_default(),
                self.shown(".source.chat_id"),
                self.shown(".source.user_id"),
            );
        }
        Ok(is_allowed)
    }

    /// Calls a method of the limits with the settings of the profile with the bot.
    async fn with_rights(
        &self,
        source: &str,
        method: &str,
        args: Vec<Value>,
        named: Value,
    ) -> Result<Value, HermesError> {
        let method = self.guard().await?.child(method).await?;
        let args = [vec![json!(method)], args].concat();
        let partial = self.name("functools:partial");
        let work = partial.make("", args.into(), named).await?;
        let args = json!([Object::argument(source), work]);
        self.this
            .call("_under_authorization_profile", args, json!({}))
            .await
    }

    /// Whether a message can start a turn. A person always can, and that also ends the chain of the bots. A bot cannot
    /// when the chain is too long, when it asks the same again, or when it only answers the last answer.
    async fn admit_chain(&self) -> Result<Value, HermesError> {
        let source = "event.source";
        let is_bot = self.is_bot(".event.source.is_bot");
        // The intake already checked a message that comes here again.
        let again = self.name("gateway.session_ingress:executing_admission");
        let Truth(again) = again.call("get", json!([]), json!({})).await?;
        if again || self.is_bot(".event.internal") {
            return Ok(true.into());
        }
        if !is_bot && !self.has_chains().await? {
            return Ok(true.into());
        }
        let talk = self.talk(source).await?;
        let person = self.id(".event.source.user_id").await?;
        let text = self.id(".event.text").await?;
        let args = vec![talk, person.into(), text.into()];
        let answer = self.with_rights(source, "chain_admit", args, json!({"is_bot": is_bot}));
        let answer = answer.await?;
        let known = serde_json::from_value(answer);
        let Tuple {
            items: (is_allowed, state),
        }: Tuple<(Value, Value)> =
            known.map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
        if !is_true(&is_allowed) {
            let app: Option<String> = self.call.need(".event.source.platform.value");
            tracing::info!(
                "Bot loop guard ended a bot exchange in {} chat {} ({} from {}; gateway.bot_loop_guard).",
                app.unwrap_or_default(),
                self.shown(".event.source.chat_id"),
                to_text(&state).unwrap_or_default(),
                self.shown(".event.source.user_id"),
            );
        }
        Ok(is_allowed)
    }

    async fn has_chains(&self) -> Result<bool, HermesError> {
        let Truth(has_chains) = self.guard().await?.field("tracking_chains").await?;
        Ok(has_chains)
    }

    /// A bot got an answer, so its next message is an answer to an answer.
    async fn note_answer(&self) -> Result<(), HermesError> {
        if self.is_bot(".source.is_bot") {
            let args = vec![
                self.talk("source").await?,
                self.id(".source.user_id").await?.into(),
            ];
            self.with_rights("source", "note_reply", args, json!({}))
                .await?;
        }
        Ok(())
    }

    /// After an error, the chain of the bots waits.
    async fn note_end_of_turn(&self) -> Result<(), HermesError> {
        let result: Option<Value> = self.call.get("agent_result");
        let failed = result.is_some_and(|result| result.get("failed").is_some_and(is_true));
        if failed || self.has_chains().await? {
            let args = vec![
                self.talk("source").await?,
                json!(Object::argument("agent_result")),
            ];
            self.with_rights("source", "settle_turn", args, json!({}))
                .await?;
        }
        Ok(())
    }

    /// Goes on with the conversations of the last run, for profiles whose list of people was not loaded yet. A home
    /// that Hermes cannot read is left out, and its conversations wait.
    async fn resume_after_loading(&self, homes: Vec<Value>) -> Result<(), HermesError> {
        let mut known: Vec<Value> = Vec::new();
        for home in homes.into_iter().filter(|home| !home.is_null()) {
            if !known.contains(&home) {
                known.push(home);
            }
        }
        let (mut failed, mut scopes) = (Vec::new(), Vec::new());
        for home in known {
            if let Ok(scope) = self.load(&home).await {
                scopes.push(scope);
                continue;
            }
            let args = json!([home]);
            let forget = self.name("gateway.profile_scope_prefetch:_clear_last_prepared");
            forget.make("", args.clone(), json!({})).await?;
            let name = self.name("builtins:str");
            let name: String = name.call("", args, json!({})).await?;
            tracing::warn!(
                "Deferred startup auto-resume skipped for {name}: scope preparation failed"
            );
            failed.push(home);
        }
        let candidates = Live::argument(self.call, "candidates");
        let mut ready = Vec::new();
        for index in 0..candidates.length().await? {
            let entry = candidates.item(index).await?;
            if failed.is_empty() || !self.belongs_to(&json!(entry), &failed).await? {
                ready.push(json!(entry));
            }
        }
        let tasks = self
            .name("builtins:list")
            .make("", json!([]), json!({}))
            .await?;
        if let Some(tasks) = tasks
            && !ready.is_empty()
        {
            let named = json!({"candidates": ready, "started": tasks});
            let start = "_schedule_resume_pending_sessions";
            self.this.make(start, json!([]), named).await?;
            while let Some(scope) = scopes.pop() {
                scope.leave().await?;
            }
            let mut all = Vec::new();
            for index in 0..tasks.length().await? {
                all.push(json!(tasks.item(index).await?));
            }
            let named = json!({"return_exceptions": true});
            self.name("asyncio:gather")
                .make("", all.into(), named)
                .await?;
        }
        Ok(())
    }
}

impl<'a> Gateway<'a> {
    /// Python has the settings and the secrets of the profile as long as the scope is open.
    async fn load(&self, home: &Value) -> Result<Scope<'a>, HermesError> {
        let read = self.name("gateway.profile_scope_prefetch:prepare_profile_scope");
        let read = read.make("", json!([home]), json!({})).await?;
        let nothing = || {
            HermesError::new(
                "builtins:TypeError",
                "cannot unpack non-iterable NoneType object",
            )
        };
        let parts = read.ok_or_else(nothing)?;
        let content = Tuple {
            items: (parts.item(0).await?, parts.item(1).await?),
        };
        let keep = self.name("agent.prepared_scopes:remember_prepared");
        keep.enter("", json!([home, content, parts.item(2).await?]), json!({}))
            .await
    }

    /// Whether the rights of a saved conversation come from one of these homes.
    async fn belongs_to(&self, entry: &Value, homes: &[Value]) -> Result<bool, HermesError> {
        let source = self
            .this
            .make("_restored_source", json!([entry]), json!({}))
            .await?;
        let Some(source) = source else {
            return Ok(false);
        };
        let home = self
            .this
            .call("_authorization_home_for_source", json!([source]), json!({}));
        Ok(homes.contains(&home.await?))
    }
}
