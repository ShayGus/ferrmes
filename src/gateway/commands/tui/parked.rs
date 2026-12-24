//! Notices that wait until their chat is open again, such as the end of a program in the background.

use serde_json::{Value, json};

use super::super::{
    loose::{Float, text, to_text},
    step::{Step, each, new},
};
use crate::gateway::{
    python::repr,
    rules::{Call, Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.notification_park:_expire_locked", |call| {
        let now: Float = call.get("now")?;
        let old = Parked::of(&call).take_old(now.0).await;
        old.map(|old| old.map_or_else(|| json!([]), |old| json!(old)))
    }),
    function!("tui_gateway.notification_park:_release", |call| {
        let any = Live::argument(&call, "events");
        let events: Vec<Value> = call.get("events")?;
        let parked = Parked { any };
        parked.drop_all(&parked.any, events.len()).await
    }),
    Rule::plain("tui_gateway.notification_park:_key", &[], |call| {
        let notice: Value = call.get("evt")?;
        Some(notice.get("session_key").map_or_default(text).into())
    }),
    function!("tui_gateway.notification_park:claim", |call| {
        let owns = Live::argument(&call, "owns");
        Parked::of(&call).claim(&owns).await
    }),
    function!("tui_gateway.notification_park:unhold", |call| {
        let events: Vec<Value> = call.get("events")?;
        let any = Live::argument(&call, "events");
        let_go(&any, events.len()).await.map(|()| Value::Null)
    }),
    function!("tui_gateway.notification_park:parked", |call| {
        let parked = Parked::of(&call);
        let lock = parked.own("_lock");
        lock.hold("", parked.notices()).await.map(|all| json!(all))
    }),
    function!("tui_gateway.notification_park:clear", |call| {
        Parked::of(&call).clear().await
    }),
];

/// The list `_parked` of Hermes. Each part is the time when the notice goes, and the notice.
struct Parked<'a> {
    any: Live<'a>,
}

impl<'a> Parked<'a> {
    fn of(call: &'a Call) -> Self {
        let any = Live::name(call, "tui_gateway.notification_park:_parked");
        Self { any }
    }

    fn own(&self, name: &str) -> Live<'a> {
        self.any
            .other(&format!("tui_gateway.notification_park:{name}"))
    }

    fn all(&self) -> Live<'a> {
        self.own("_parked")
    }

    /// The notices without their times.
    async fn notices(&self) -> Step<Live<'a>> {
        each(&self.part(1).await?, self.all()).await
    }

    /// `operator.itemgetter(index)`.
    async fn part(&self, index: usize) -> Step<Live<'a>> {
        let get = self.any.other("operator:itemgetter");
        get.part_of("", [index]).await
    }

    /// Keeps only these ones: `_parked[:] = ...`.
    async fn keep(&self, are_kept: &[bool]) -> Step<()> {
        let kept = new("itertools:compress", (self.all(), are_kept), json!({}));
        let kept = new("builtins:list", [kept], json!({}));
        let whole = new("builtins:slice", [Value::Null], json!({}));
        self.all().put("", whole, kept).await
    }

    /// Takes out the notices that waited too long. The caller has the lock.
    async fn take_old(&self, now: f64) -> Step<Option<Live<'a>>> {
        let times: Vec<f64> = each(&self.part(0).await?, self.all())
            .await?
            .field("")
            .await?;
        let are_old: Vec<_> = times.iter().map(|time| *time <= now).collect();
        if !are_old.contains(&true) {
            return Ok(None);
        }
        let old = new("itertools:compress", (self.all(), &are_old), json!({}));
        let old = each(&self.part(1).await?, old).await?;
        let are_kept: Vec<_> = are_old.iter().map(|is_old| !is_old).collect();
        self.keep(&are_kept).await?;
        Ok(Some(old))
    }

    /// The result of a helper is not lost: another look at the database finds it again.
    async fn drop_all(&self, notices: &Live<'a>, count: usize) -> Step<Value> {
        for index in 0..count {
            let Some(notice) = notices.item(index).await? else {
                continue;
            };
            let field = async |name: &str| notice.call::<Value>("get", [name]).await;
            let (kind, key) = (field("type").await?, field("session_key").await?);
            let is_helper = kind == "async_delegation";
            if is_helper {
                let give_back = "agent.subagents.background:return_completion_offer";
                self.any.function::<Value>(give_back, [&notice]).await?;
            }
            self.own("unhold").call::<Value>("", [[&notice]]).await?;
            let kind = if kind.is_null() {
                "completion".to_owned()
            } else {
                to_text(&kind)
            };
            let key = repr(&text(&key).into());
            if is_helper {
                tracing::warn!(
                    "Dropping parked {kind} notification past its retention window (key={key})"
                );
            } else {
                tracing::debug!(
                    "Dropping parked {kind} notification past its retention window (key={key})"
                );
            }
        }
        Ok(Value::Null)
    }

    /// The notices of a chat that is open now.
    async fn claim(&self, owns: &Live<'a>) -> Step<Value> {
        if self.all().length().await? == 0 {
            return Ok(json!([]));
        }
        let lock = self.own("_lock");
        let find = async {
            let time: Float = self.own("time.monotonic").call("", ()).await?;
            Ok((self.take_old(time.0).await?, self.notices().await?))
        };
        let (old, notices) = lock.hold("", find).await?;
        if let Some(old) = old {
            let count = old.length().await?;
            self.drop_all(&old, count).await?;
        }
        let number = self.any.other("builtins:id");
        let numbers: Vec<Value> = each(&number, &notices).await?.field("").await?;
        let are_own: Vec<Value> = each(owns, &notices).await?.field("").await?;
        let own = numbers.iter().zip(&are_own);
        let own: Vec<_> = own
            .filter(|(_, is_own)| is_true(is_own))
            .map(|(number, _)| number)
            .collect();
        if own.is_empty() {
            return Ok(json!([]));
        }
        // Another thread can change the list between the two looks.
        let take = async {
            let now = self.notices().await?;
            let numbers: Vec<Value> = each(&number, &now).await?.field("").await?;
            let are_own: Vec<_> = numbers.iter().map(|number| own.contains(&number)).collect();
            let taken = new("itertools:compress", (&now, &are_own), json!({}));
            let taken = self.any.other("builtins:list").part_of("", [taken]).await?;
            let are_kept: Vec<_> = are_own.iter().map(|is_own| !is_own).collect();
            self.keep(&are_kept).await?;
            Ok(json!(taken))
        };
        lock.hold("", take).await
    }

    async fn clear(&self) -> Step<Value> {
        let take = async {
            let all = self.notices().await?;
            self.all().call::<Value>("clear", ()).await?;
            Ok(all)
        };
        let lock = self.own("_lock");
        let all = lock.hold("", take).await?;
        self.own("unhold").call("", [all]).await
    }
}

/// The notices do not hold their results any more.
async fn let_go(notices: &Live<'_>, count: usize) -> Step<()> {
    for index in 0..count {
        let notice = notices.item(index).await?;
        let id = new(
            "agent.subagents.background:completion_copy_id",
            [notice],
            json!({}),
        );
        let let_go = "agent.subagents.background:unmark_copy_held";
        notices.function::<Value>(let_go, [id]).await?;
    }
    Ok(())
}
