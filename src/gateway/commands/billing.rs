//! `/topup` and `/billing`: the money at Nous. A payment happens in the browser and never here.

use serde_json::{Value, json};

use super::{
    command::Place,
    step::{Step, except},
};
use crate::gateway::{
    python::strip,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_topup_command",
        topup
    ),
    command!(
        "gateway.slash_commands_status:GatewayStatusCommandsMixin._handle_billing_command",
        billing
    ),
];

/// Shows the money that is left, and the page for more of it.
async fn topup(place: &Place<'_>) -> Step<String> {
    let find = place
        .gateway
        .other("agent.account_usage_nous:build_credits_view");
    let view = match lookup(place, find, json!({"markdown": true})).await? {
        Ok(view) => view,
        Err(answer) => return Ok(answer),
    };
    let mut lines = vec![place.text("gateway.topup.header", json!({})).await?];
    let balance: super::loose::Items<String> = view.field("balance_lines").await?;
    // The first of these is a title, and there is one already.
    let is_line = |line: &String| !line.trim_start().starts_with('📈');
    lines.extend(balance.into_vec().into_iter().filter(is_line));
    let person: Option<String> = view.field("identity_line").await?;
    if let Some(person) = person.filter(|line| !line.is_empty()) {
        lines.extend([String::new(), person]);
    }
    let page: Option<String> = view.field("topup_url").await?;
    if let Some(page) = page.filter(|page| !page.is_empty()) {
        lines.push(String::new());
        let values = json!({"url": page});
        lines.push(place.text("gateway.topup.portal_link", values).await?);
        lines.push(place.text("gateway.topup.hint", json!({})).await?);
    }
    Ok(lines.join("\n"))
}

/// Asks Nous, or gives the answer when that does not work.
async fn lookup<'a>(
    place: &Place<'a>,
    find: Live<'a>,
    named: Value,
) -> Step<Result<Live<'a>, String>> {
    let found = place
        .gateway
        .other("asyncio:to_thread")
        .make_named("", [find], named)
        .await;
    let failed = async |key| Ok(Err(place.text(key, json!({})).await?));
    let unreachable = "gateway.topup.billing_unreachable";
    // An error in the code is no sign that the person has no login.
    let Some(found) = except(found)?.unwrap_or_default() else {
        return failed(unreachable).await;
    };
    if let Some(failure) = found.child("failure").await? {
        let again = "hermes_cli.nous_billing:BillingLookupFailure.RETRYABLE";
        if failure.same(&failure.other(again)).await? {
            return failed(unreachable).await;
        }
    }
    if !is_true(&found.field("logged_in").await?) {
        return failed("gateway.credits.not_logged_in").await;
    }
    Ok(Ok(found))
}

async fn billing(place: &Place<'_>) -> Step<Value> {
    let args: Option<String> = place.event().call("get_command_args", ()).await?;
    let args = args.unwrap_or_default().to_lowercase();
    match strip(&args) {
        "" | "topup" => place.ask("_handle_topup_command", [place.event()]).await,
        "upgrade" => Ok(upgrade(place).await?.into()),
        _ => {
            let usage = place.text("gateway.topup.billing_usage", json!({}));
            Ok(usage.await?.into())
        }
    }
}

/// The page where the person can choose another plan.
async fn upgrade(place: &Place<'_>) -> Step<String> {
    let say = async |key| place.text(key, json!({})).await;
    let find = place
        .gateway
        .other("agent.subscription_view:build_subscription_state");
    let state = match lookup(place, find, json!({})).await? {
        Ok(state) => state,
        Err(answer) => return Ok(answer),
    };
    if state.field::<Value>("context").await? == "team" {
        // The plan of a team is not that of the person.
        let team: Option<String> = state.field("org_name").await?;
        let team = match team.filter(|name| !name.is_empty()) {
            Some(team) => team,
            None => say("cli.subscription.a_team_org").await?,
        };
        let lines = [
            say("cli.subscription.team_header").await?,
            place
                .text("gateway.topup.team_account", json!({"org": team}))
                .await?,
            say("cli.subscription.personal_note").await?,
        ];
        return Ok(lines.join("\n"));
    }
    let page = "agent.subscription_view:subscription_manage_url";
    let page: Value = place.function(page, [state]).await?;
    if !is_true(&page) {
        return say("gateway.credits.not_logged_in").await;
    }
    let values = json!({"url": page});
    place.text("gateway.topup.upgrade_link", values).await
}
