//! What a terminal shows and changes of the account at Nous: the balance, the plan, a payment. The program of the
//! person asks the website for all of it. An error is an answer too, because the terminal shows a text for each kind.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a, new, read, read_each},
    Request,
};
use crate::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Items, Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.billing_view:_serialize_billing_error",
        |call| {
            let error: HermesError = call.get("exc")?;
            refused(&Live::argument(&call, "exc"), &error).await
        }
    ),
    function!(
        "tui_gateway.billing_view:_serialize_billing_state",
        |call| {
            let state = Live::argument(&call, "state");
            account(&state, call.get("free_tier_account")?).await
        }
    ),
    function!("tui_gateway.billing_view:_plan_usage_payload", |call| {
        windows(&Live::argument(&call, "state")).await
    }),
    function!("tui_gateway.billing_view:_usage_payload", |call| {
        usage(&Live::argument(&call, "state")).await
    }),
    function!("tui_gateway.billing_view:_serialize_usage_model", |call| {
        let any = Live::name(&call, "agent.billing_usage:_fmt_usd");
        bars(&any, Live::optional(&call, "model")).await
    }),
    function!(
        "tui_gateway.billing_view:_serialize_subscription_state",
        |call| { plan(&Live::argument(&call, "state")).await }
    ),
    function!(
        "tui_gateway.billing_view:_serialize_subscription_preview",
        |call| { preview(&Live::argument(&call, "p")).await }
    ),
    function!("tui_gateway.methods_session:_.billing.state", |call| {
        show_account(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.usage.bars", |call| {
        show_bars(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.subscription.state", |call| {
        show_plan(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_session:_.subscription.preview",
        |call| { try_plan(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session:_.subscription.change",
        |call| { change_plan(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session:_.subscription.resume",
        |call| { keep_plan(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session:_.subscription.upgrade",
        |call| { raise_plan(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_session:_.billing.charge", |call| {
        pay(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_session:_.billing.charge_status",
        |call| { payment(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session:_.billing.auto_reload",
        |call| { fill(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session:_.billing.keep_going_on_credits",
        |call| { go_on(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_session:_.billing.step_up", |call| {
        allow(&Request::of(&call)?).await
    }),
    function!(SHOW_PAGE, |call| {
        let (address, code): (Value, Value) = (call.get("url")?, call.get("code")?);
        let chat: Value = call.get("sid")?;
        let show = Live::name(&call, "tui_gateway.server:_emit");
        show_page(
            &show,
            chat,
            json!({"verification_url": address, "user_code": code}),
        )
        .await
    }),
];

const SHOW_PAGE: &str =
    "tui_gateway.methods_session:_.billing.step_up.<locals>.call.<locals>.<lambda>";

/// The answer for an error of the website, with all that the terminal needs for its text.
async fn refused(any: &Live<'_>, error: &HermesError) -> Step<Value> {
    const KINDS: [(&str, &str); 3] = [
        (
            "hermes_cli.nous_billing:BillingRemoteSpendingRevoked",
            "remote_spending_revoked",
        ),
        (
            "hermes_cli.nous_billing:BillingSessionRevoked",
            "session_revoked",
        ),
        (
            "hermes_cli.nous_billing:BillingScopeRequired",
            "insufficient_scope",
        ),
    ];

    let mut kind = Value::Null;
    for (class, name) in KINDS {
        if is_a(any, error, &[class]).await? {
            kind = name.into();
            break;
        }
    }
    if kind.is_null() {
        kind = if is_true(error.field("error")) {
            python::str_of(error.field("error")).into()
        } else if is_a(any, error, &["hermes_cli.nous_billing:BillingTransient"]).await? {
            "rate_limited".into()
        } else {
            "error".into()
        };
    }
    let more = Some(error.field("payload")).filter(|more| is_true(more));
    Ok(json!({
        "ok": false, "error": kind, "message": error.text(), "portal_url": error.field("portal_url"),
        "retry_after": error.field("retry_after"), "payload": more.cloned().unwrap_or_else(|| json!({})),
        "actor": error.field("actor"), "code": error.field("code"), "recovery": error.field("recovery"),
    }))
}

/// What a function gives for each of the values.
async fn map(function: &Live<'_>, values: &[Value]) -> Step<Vec<Value>> {
    let all = new("builtins:map", (function, values), json!({}));
    function.function("builtins:list", [all]).await
}

/// Sums of money: each with all its digits, or null, and as a person reads it. The first is
/// `tui_gateway.billing_view:_wire_str` of Hermes.
async fn sums(any: &Live<'_>, values: &[Value]) -> Step<Vec<(Value, Value)>> {
    let exact = map(&any.other("builtins:str"), values).await?;
    let shown = map(&any.other("agent.billing_view:format_money"), values).await?;
    let exact = exact.into_iter().zip(values);
    let exact = exact.map(|(text, value)| if value.is_null() { Value::Null } else { text });
    Ok(exact.zip(shown).collect())
}

/// The fields of a part that can be missing.
async fn part<T: DeserializeOwned>(of: &Live<'_>, name: &str, fields: &[&str]) -> Step<Option<T>> {
    match of.child(name).await? {
        Some(part) => read(&part, fields).await.map(Some),
        None => Ok(None),
    }
}

/// It is `tui_gateway.billing_view:_serialize_payment_method` of Hermes. A kind has only its own fields, because a
/// terminal takes a thing with a `brand` for a card.
async fn way_to_pay(state: &Live<'_>) -> Step<Value> {
    type Fields = Tuple<(Value, Value, Value, Value, Value, Value, Value)>;
    let fields = [
        "kind",
        "brand",
        "last4",
        "wallet",
        "email",
        "resolved_via",
        "raw_kind",
    ];
    let Some(Tuple { items }) = part::<Fields>(state, "payment_method", &fields).await? else {
        return Ok(Value::Null);
    };
    let (kind, brand, end, wallet, mail, way, name) = items;
    Ok(match kind.as_str() {
        Some("card") => json!({
            "kind": "card", "brand": brand, "last4": end, "wallet": wallet, "resolved_via": way,
        }),
        Some("link") => json!({"kind": "link", "email": mail, "resolved_via": way}),
        _ => json!({"kind": "unknown", "raw_kind": name, "resolved_via": way}),
    })
}

/// It is `tui_gateway.billing_view:_serialize_auto_reload` of Hermes: the account buys more when little is left.
async fn refill(state: &Live<'_>) -> Step<Value> {
    let Some(refill) = state.child("auto_reload").await? else {
        return Ok(Value::Null);
    };
    let names = ["enabled", "threshold_usd", "reload_to_usd"];
    let Tuple { items }: Tuple<(Value, Value, Value)> = read(&refill, &names).await?;
    let (is_on, least, wish) = items;
    let names = ["kind", "payment_method_id", "brand", "last4"];
    let card: Option<Tuple<(Value, Value, Value, Value)>> = part(&refill, "card", &names).await?;
    let card = card.map(
        |Tuple {
             items: (kind, id, brand, end),
         }| {
            if kind == "distinct" {
                json!({"kind": kind, "payment_method_id": id, "brand": brand, "last4": end})
            } else {
                json!({"kind": kind})
            }
        },
    );
    let sums = sums(state, &[least, wish]).await?;
    let [(least, least_text), (wish, wish_text)] = sums.as_slice() else {
        return Err(HermesError::new(
            "builtins:ValueError",
            "two sums have no two texts",
        ));
    };
    Ok(json!({
        "enabled": is_on, "threshold_usd": least, "threshold_display": least_text, "reload_to_usd": wish,
        "reload_to_display": wish_text, "card": card,
    }))
}

/// The account for the terminal. The free tier of Nous has no account, and `is_free` tells the terminal so.
async fn account(state: &Live<'_>, is_free: Value) -> Step<Value> {
    type Card = Tuple<(Value, Value, Value, Value, Value)>;

    let is_free = is_true(&is_free);
    let free_model = if is_free {
        state
            .other("hermes_cli.anon_auth:GUEST_MODEL")
            .field("")
            .await?
    } else {
        Value::Null
    };
    let names = ["brand", "last4", "masked", "display", "resolved_via"];
    let card: Option<Card> = part(state, "card", &names).await?;
    let card = card.map(|Tuple { items: (brand, end, masked, shown, way) }| {
        json!({"brand": brand, "last4": end, "masked": masked, "display": shown, "resolved_via": way})
    });
    let names = ["limit_usd", "spent_this_month_usd", "is_default_ceiling"];
    let cap: Option<Tuple<(Value, Value, Value)>> = part(state, "monthly_cap", &names).await?;
    let is_capped = cap.is_some();
    let (most, spent, is_normal) = cap.map_or_default(|cap| cap.items);
    let names = ["balance_usd", "min_usd", "max_usd", "charge_presets"];
    let Tuple { items }: Tuple<(Value, Value, Value, Items<Value>)> = read(state, &names).await?;
    let (balance, low, high, Items(steps)) = items;
    let mut values = vec![balance, low, high, most, spent];
    values.extend(steps);
    let mut sums = sums(state, &values).await?;
    let steps = sums.split_off(5);
    let sum = |place: usize| sums.get(place).cloned().unwrap_or_default();
    let ((balance, balance_text), (most, most_text), (spent, spent_text)) =
        (sum(0), sum(3), sum(4));
    let cap = is_capped.then(|| {
        json!({
            "limit_usd": most, "limit_display": most_text, "spent_this_month_usd": spent,
            "spent_display": spent_text, "is_default_ceiling": is_normal,
        })
    });
    let names = [
        "logged_in",
        "org_name",
        "org_slug",
        "role",
        "is_admin",
        "can_change_plan",
        "can_charge",
        "cli_billing_enabled",
        "keep_going_on_credits",
        "portal_url",
        "error",
    ];
    let mut answer = Map::new();
    let Items(fields): Items<Value> = read(state, &names).await?;
    answer.insert("ok".to_owned(), true.into());
    answer.extend(names.map(str::to_owned).into_iter().zip(fields));
    let (steps, step_texts): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
    let more = json!({
        "free_tier_account": is_free, "free_tier_model": free_model, "balance_usd": balance,
        "balance_display": balance_text, "charge_presets": steps, "charge_presets_display": step_texts,
        "min_usd": sum(1).0, "max_usd": sum(2).0, "card": card, "payment_method": way_to_pay(state).await?,
        "monthly_cap": cap, "auto_reload": refill(state).await?,
        "usage": both(state, "_usage_payload").await?, "plan_usage": both(state, "_plan_usage_payload").await?,
    });
    answer.extend(more.as_object().cloned().unwrap_or_default());
    Ok(answer.into())
}

/// The same for the bill and for the plan.
async fn both(state: &Live<'_>, name: &str) -> Step<Value> {
    state
        .function(&format!("tui_gateway.server:{name}"), [state])
        .await
}

async fn is_known(state: &Live<'_>) -> Step<bool> {
    let get = (state, "logged_in", false);
    let is_known: Value = state.function("builtins:getattr", get).await?;
    Ok(is_true(&is_known))
}

/// How much of the day, the week and the month is used, for a plan that counts so.
async fn windows(state: &Live<'_>) -> Step<Value> {
    if !is_known(state).await? {
        return Ok(Value::Null);
    }
    let work = async {
        let account = state.other("hermes_cli.nous_account:cached_nous_portal_account_info");
        let Some(account) = account.make_named("", (), json!({"any_age": true})).await? else {
            return Ok(Value::Null);
        };
        let window = new("builtins:getattr", (account, "usage_window", ()), json!({}));
        let is_window = "agent.credits_tracker:_window_seed_fields";
        if state.other(is_window).make("", [window]).await?.is_none() {
            return Ok(Value::Null);
        }
        let usage = state.other("hermes_cli.model_picker_usage:nous_picker_usage");
        match usage.make_named("", (), json!({"warm": true})).await? {
            Some(usage) => usage.call("to_payload", ()).await,
            None => Ok(Value::Null),
        }
    };
    Ok(except(work.await)?.unwrap_or_else(|error| {
        tracing::debug!("Plan usage payload unavailable: {}", error.text());
        Value::Null
    }))
}

/// The two bars for the money of the plan and for the money that the person added.
async fn usage(state: &Live<'_>) -> Step<Value> {
    let none = json!({"available": false});
    if !is_known(state).await? {
        return Ok(none);
    }
    let work = async {
        let model = state
            .other("agent.billing_usage:build_usage_model")
            .make("", ())
            .await?;
        bars(state, model).await
    };
    Ok(except(work.await)?.unwrap_or(none))
}

async fn bars(any: &Live<'_>, model: Option<Live<'_>>) -> Step<Value> {
    let none = json!({"ok": true, "available": false});
    let Some(model) = model else {
        return Ok(none);
    };
    let is_there: Value = any
        .function("builtins:getattr", (&model, "available", false))
        .await?;
    if !is_true(&is_there) {
        return Ok(none);
    }
    let sums = [
        "subscription_remaining_usd",
        "topup_remaining_usd",
        "total_spendable_usd",
    ];
    let sums: Tuple<(Value, Value, Value)> = read(&model, &sums).await?;
    let sums: [Value; 3] = sums.items.into();
    let texts = map(&any.other("agent.billing_usage:_fmt_usd"), &sums).await?;
    let texts = texts.into_iter().zip(&sums);
    let texts = texts.map(|(text, sum)| if sum.is_null() { Value::Null } else { text });
    let [plan, added, all] = <[Value; 3]>::try_from(texts.collect::<Vec<_>>()).unwrap_or_default();
    let names = [
        "status",
        "plan_name",
        "renews_at",
        "renews_display",
        "has_topup",
    ];
    let fields: Tuple<(Value, Value, Value, Value, Value)> = read(&model, &names).await?;
    let (status, name, renews, renews_text, has_added) = fields.items;
    let renews_text = if is_true(&renews_text) {
        renews_text
    } else {
        day(any, &renews).await?
    };
    Ok(json!({
        "ok": true, "available": true, "status": status, "plan_name": name, "renews_at": renews,
        "renews_display": renews_text, "subscription_remaining_display": plan, "topup_remaining_display": added,
        "total_spendable_display": all, "has_topup": has_added, "plan_bar": bar(&model, "plan_bar").await?,
        "topup_bar": bar(&model, "topup_bar").await?,
    }))
}

/// A day as a person reads it.
async fn day(any: &Live<'_>, day: &Value) -> Step<Value> {
    any.function("agent.billing_usage:format_renews", [day])
        .await
}

/// It is `tui_gateway.billing_view:_serialize_usage_bar` of Hermes.
async fn bar(model: &Live<'_>, name: &str) -> Step<Value> {
    type Bar = Tuple<(Value, Value, Value, Value, Value, Value)>;
    let names = [
        "kind",
        "remaining_usd",
        "total_usd",
        "spent_usd",
        "pct_used",
        "fill_fraction",
    ];
    let Some(Tuple { items }) = part::<Bar>(model, name, &names).await? else {
        return Ok(Value::Null);
    };
    let (kind, rest, all, spent, percent, part) = items;
    let texts = map(
        &model.other("agent.billing_usage:_fmt_usd"),
        &[rest, all, spent],
    )
    .await?;
    let [rest, all, spent] = <[Value; 3]>::try_from(texts).unwrap_or_default();
    Ok(json!({
        "kind": kind, "remaining_display": rest, "total_display": all, "spent_display": spent, "pct_used": percent,
        "fill_fraction": part,
    }))
}

/// The plan of the person, and the plans that the person can take.
async fn plan(state: &Live<'_>) -> Step<Value> {
    type Tier = Tuple<(Value, Value, Value, Value, Value, Value, Value)>;

    let mut now = Value::Null;
    if let Some(current) = state.child("current").await? {
        let names = [
            "tier_id",
            "tier_name",
            "monthly_credits",
            "credits_remaining",
            "cycle_ends_at",
            "pending_downgrade_tier_name",
            "pending_downgrade_at",
            "cancel_at_period_end",
            "cancellation_effective_at",
        ];
        let Items(fields): Items<Value> = read(&current, &names).await?;
        now = names
            .map(str::to_owned)
            .into_iter()
            .zip(fields)
            .collect::<Map<_, _>>()
            .into();
        for name in ["monthly_credits", "credits_remaining"] {
            if !now[name].is_null() {
                now[name] = state.function("builtins:str", [&now[name]]).await?;
            }
        }
        now["pending_downgrade_display"] = day(state, &now["pending_downgrade_at"]).await?;
        now["cancellation_effective_display"] =
            day(state, &now["cancellation_effective_at"]).await?;
    }
    let names = [
        "tier_id",
        "name",
        "tier_order",
        "dollars_per_month",
        "monthly_credits",
        "is_current",
        "is_enabled",
    ];
    let tiers: Vec<Tier> = read_each(&state.part("tiers").await?, &names).await?;
    let values = tiers
        .iter()
        .flat_map(|Tuple { items }| [items.3.clone(), items.4.clone()]);
    let sums = sums(state, &values.collect::<Vec<_>>()).await?;
    let tiers = tiers.into_iter().zip(sums.chunks(2)).map(|(Tuple { items }, sums)| {
        let (id, name, order, _, _, is_current, is_enabled) = items;
        let (price, credit) = (sums.first().map(|sum| &sum.1), sums.get(1).map(|sum| &sum.0));
        json!({
            "tier_id": id, "name": name, "tier_order": order, "dollars_per_month_display": price,
            "monthly_credits": credit, "is_current": is_current, "is_enabled": is_enabled,
        })
    });
    let tiers: Vec<_> = tiers.collect();
    let names = [
        "logged_in",
        "is_admin",
        "can_change_plan",
        "org_name",
        "org_id",
        "paid_plan",
        "role",
        "context",
        "portal_url",
        "error",
    ];
    let mut answer = Map::new();
    let Items(fields): Items<Value> = read(state, &names).await?;
    answer.insert("ok".to_owned(), true.into());
    answer.extend(names.map(str::to_owned).into_iter().zip(fields));
    answer.insert("current".to_owned(), now);
    answer.insert("tiers".to_owned(), tiers.into());
    answer.insert("usage".to_owned(), both(state, "_usage_payload").await?);
    answer.insert(
        "plan_usage".to_owned(),
        both(state, "_plan_usage_payload").await?,
    );
    Ok(answer.into())
}

/// What a change of the plan does, and its price.
async fn preview(change: &Live<'_>) -> Step<Value> {
    let names = [
        "effect",
        "reason",
        "current_tier_id",
        "current_tier_name",
        "target_tier_id",
        "target_tier_name",
        "monthly_credits_delta",
        "amount_due_now_cents",
        "effective_at",
    ];
    let Items(fields): Items<Value> = read(change, &names).await?;
    let mut answer = Map::new();
    answer.insert("ok".to_owned(), true.into());
    answer.extend(names.map(str::to_owned).into_iter().zip(fields));
    if let Some(credit) = answer
        .get_mut("monthly_credits_delta")
        .filter(|credit| !credit.is_null())
    {
        *credit = change.function("builtins:str", [&*credit]).await?;
    }
    Ok(answer.into())
}

async fn show_account(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let work = async {
        let is_free: Value = any
            .function("hermes_cli.anon_auth:has_free_tier_account", ())
            .await?;
        let is_free = is_true(&is_free);
        // The free tier has nothing to pay, so a question to the website can only fail.
        let state = if is_free {
            let state = any.other("agent.billing_view:BillingState");
            state
                .part_of_named("", (), json!({"logged_in": false}))
                .await?
        } else {
            any.other("agent.billing_view:build_billing_state")
                .part_of("", ())
                .await?
        };
        account(&state, is_free.into()).await
    };
    let error = "could not load billing state";
    let none = json!({"ok": true, "logged_in": false, "free_tier_account": false, "error": error});
    Ok(request.ok(except(work.await)?.unwrap_or(none)))
}

/// The view of the money, and `show_plan` the one of the plan. Both together are
/// `tui_gateway.methods_session:_billing_view` of Hermes.
async fn show_bars(request: &Request<'_>) -> Step<Value> {
    let work = async {
        let model = request
            .any
            .other("agent.billing_usage:build_usage_model")
            .make("", ())
            .await?;
        bars(&request.any, model).await
    };
    let none = json!({"ok": true, "available": false});
    Ok(request.ok(except(work.await)?.unwrap_or(none)))
}

async fn show_plan(request: &Request<'_>) -> Step<Value> {
    let work = async {
        let state = request
            .any
            .other("agent.subscription_view:build_subscription_state");
        plan(&state.part_of("", ()).await?).await
    };
    let none =
        json!({"ok": true, "logged_in": false, "error": "could not load subscription state"});
    Ok(request.ok(except(work.await)?.unwrap_or(none)))
}

/// It is `tui_gateway.methods_session:_billing_call` of Hermes. `more` goes with the answer for an error.
async fn answer(
    request: &Request<'_>,
    result: Step<Value>,
    more: Map<String, Value>,
) -> Step<Value> {
    let error = match except(result)? {
        Ok(answer) => return Ok(request.ok(answer)),
        Err(error) => error,
    };
    let mut answer = if is_a(
        &request.any,
        &error,
        &["hermes_cli.nous_billing:BillingError"],
    )
    .await?
    {
        refused(&request.any, &error).await?
    } else {
        json!({"ok": false, "error": "error", "message": error.text()})
    };
    if let Value::Object(answer) = &mut answer {
        answer.extend(more);
    }
    Ok(request.ok(answer))
}

/// It is `tui_gateway.methods_session:_billing_invalid` of Hermes.
fn invalid(request: &Request<'_>, text: &str) -> Value {
    request.ok(json!({"ok": false, "error": "invalid_request", "message": text}))
}

/// It is `tui_gateway.methods_session:_billing_route` of Hermes: asks the website. Who calls it takes the fields for the
/// client out of the answer, as `tui_gateway.billing_view:_billing_pick` of Hermes does.
async fn ask(request: &Request<'_>, what: &str, args: impl Serialize, named: Value) -> Step<Value> {
    let ask = request
        .any
        .other(&format!("hermes_cli.nous_billing:{what}"));
    let Plain(answer) = ask.call_named("", args, named).await?;
    Ok(answer)
}

fn param(request: &Request<'_>, name: &str) -> Plain {
    Plain(request.get(name).clone())
}

/// A payment has a key. A terminal that tries again sends the same key, and the person pays only once.
async fn key(request: &Request<'_>) -> Step<Value> {
    if request.is_set("idempotency_key") {
        return Ok(json!(param(request, "idempotency_key")));
    }
    request
        .any
        .function("agent.billing_view:new_idempotency_key", ())
        .await
}

fn with_key(key: Value) -> Map<String, Value> {
    Map::from_iter([("idempotency_key".to_owned(), key)])
}

/// It is `tui_gateway.methods_session:_billing_pending_change` of Hermes.
fn changed(result: Value) -> Value {
    json!({"ok": true, "message": result["message"], "payload": Plain(result)})
}

async fn try_plan(request: &Request<'_>) -> Step<Value> {
    if !request.is_set("subscription_type_id") {
        return Ok(invalid(request, "subscription_type_id is required"));
    }
    let named = json!({"subscription_type_id": param(request, "subscription_type_id")});
    let work = async {
        let ask = request
            .any
            .other("hermes_cli.nous_billing:post_subscription_preview");
        let change = ask.part_of_named("", (), named).await?;
        let read = "agent.subscription_view:subscription_change_preview_from_payload";
        preview(&request.any.other(read).part_of("", [change]).await?).await
    };
    answer(request, work.await, Map::new()).await
}

async fn change_plan(request: &Request<'_>) -> Step<Value> {
    if !request.is_set("cancel") && !request.is_set("subscription_type_id") {
        return Ok(invalid(
            request,
            "subscription_type_id or cancel is required",
        ));
    }
    let named = json!({
        "subscription_type_id": param(request, "subscription_type_id"), "cancel": request.is_set("cancel"),
    });
    let result = ask(request, "put_subscription_pending_change", (), named).await;
    answer(request, result.map(changed), Map::new()).await
}

async fn keep_plan(request: &Request<'_>) -> Step<Value> {
    let result = ask(request, "delete_subscription_pending_change", (), json!({})).await;
    answer(request, result.map(changed), Map::new()).await
}

async fn raise_plan(request: &Request<'_>) -> Step<Value> {
    if !request.is_set("subscription_type_id") {
        return Ok(invalid(request, "subscription_type_id is required"));
    }
    let key = key(request).await?;
    let named = json!({
        "subscription_type_id": param(request, "subscription_type_id"), "idempotency_key": key,
    });
    let result = ask(request, "post_subscription_upgrade", (), named).await.map(|result| {
        json!({
            "ok": true, "status": result["status"], "target_tier_name": result["targetTierName"],
            "recovery_url": result["recoveryUrl"], "reason": result["reason"], "idempotency_key": key,
        })
    });
    answer(request, result, with_key(key)).await
}

async fn pay(request: &Request<'_>) -> Step<Value> {
    if request.get("amount_usd").is_null() {
        return Ok(invalid(request, "amount_usd is required"));
    }
    let key = key(request).await?;
    let named = json!({"amount_usd": param(request, "amount_usd"), "idempotency_key": key});
    let result = ask(request, "post_charge", (), named).await;
    let result = result
        .map(|result| json!({"ok": true, "charge_id": result["chargeId"], "idempotency_key": key}));
    answer(request, result, with_key(key)).await
}

async fn payment(request: &Request<'_>) -> Step<Value> {
    if !request.is_set("charge_id") {
        let error =
            json!({"ok": false, "error": "invalid_charge_id", "message": "charge_id is required"});
        return Ok(request.ok(error));
    }
    let args = [param(request, "charge_id")];
    let result = ask(request, "get_charge_status", args, json!({}))
        .await
        .map(|result| {
            json!({
                "ok": true, "status": result["status"], "amount_usd": result["amountUsd"],
                "settled_at": result["settledAt"], "reason": result["reason"],
            })
        });
    answer(request, result, Map::new()).await
}

/// It is `tui_gateway.methods_session:_auto_reload` of Hermes.
async fn fill(request: &Request<'_>) -> Step<Value> {
    if request.get("threshold").is_null() || request.get("top_up_amount").is_null() {
        return Ok(invalid(request, "threshold and top_up_amount are required"));
    }
    let named = json!({
        "enabled": request.is_set("enabled"), "threshold": param(request, "threshold"),
        "top_up_amount": param(request, "top_up_amount"),
    });
    let ask = request
        .any
        .other("hermes_cli.nous_billing:patch_auto_top_up");
    let result = ask.make_named("", (), named).await;
    answer(request, result.map(|_| json!({"ok": true})), Map::new()).await
}

async fn go_on(request: &Request<'_>) -> Step<Value> {
    let Some(is_on) = request.get("enabled").as_bool() else {
        return Ok(invalid(request, "enabled (bool) is required"));
    };
    let ask = request
        .any
        .other("hermes_cli.nous_billing:patch_keep_going_on_credits");
    let result = ask.make_named("", (), json!({"enabled": is_on})).await;
    answer(request, result.map(|_| json!({"ok": true})), Map::new()).await
}

/// The person allows on a page of the website that this program pays.
async fn allow(request: &Request<'_>) -> Step<Value> {
    let chat = request.given("session_id").filter(is_true);
    let chat = chat.unwrap_or_else(|| "".into());
    let work = async {
        let show = request
            .any
            .callback(SHOW_PAGE, json!({"sid": chat}), &["url", "code"])
            .await?;
        let named = json!({"open_browser": false, "on_verification": show});
        let allow = request
            .any
            .other("hermes_cli.auth:step_up_nous_billing_scope");
        let is_allowed: Value = allow.call_named("", (), named).await?;
        Ok(json!({"ok": true, "granted": is_true(&is_allowed)}))
    };
    let more = Map::from_iter([("granted".to_owned(), false.into())]);
    answer(request, work.await, more).await
}

async fn show_page(show: &Live<'_>, chat: Value, page: Value) -> Step<Value> {
    show.call("", ("billing.step_up.verification", chat, page))
        .await
}
