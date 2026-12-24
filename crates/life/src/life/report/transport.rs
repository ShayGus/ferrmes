//! Sends one report. The answer of the host becomes one of five words.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use crate::{
    access::settings::float,
    commands::step::{Step, is_a},
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

const MODULE: &str = "gateway.status_report.transport";
/// Some servers refuse the usual name of Python.
const PROGRAM: &str = "hermes-gateway-status-report/1";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.status_report.transport:post_report",
        |call| async { post(&Live::argument(call, "target")).await }
    ),
    plain!(
        "gateway.status_report.transport:_seconds",
        &[],
        |call, value: Option<String>| seconds(value.as_deref())
    ),
];

/// A time in seconds. A date and 0 count as no time. A very long number becomes infinite, and the sender has a limit.
fn seconds(text: Option<&str>) -> Option<Value> {
    let text = strip(text?);
    let is_number = !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
    let seconds: f64 = text.parse().ok().filter(|_| is_number)?;
    (seconds > 0.0).then(|| float(seconds))
}

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MODULE}:{name}"))
}

/// Never writes the address, the password or the text of an error into the log, because the text can have both.
async fn post<'a>(target: &Live<'a>) -> Step<Live<'a>> {
    let password: String = target.field("credential").await?;
    let about = json!({
        "data": target.given("body"),
        "method": "POST",
        "headers": {
            "Authorization": format!("Bearer {password}"),
            "Content-Type": "application/json",
            "User-Agent": PROGRAM,
        },
    });
    let address: String = target.field("url").await?;
    let request = own(target, "urllib.request.Request");
    let request = request.part_of_named("", [address], about).await?;
    let opener = target.given("opener");
    let opener = if opener.is_true().await? {
        opener
    } else {
        // An answer that names another address gets no password.
        let opener = own(target, "urllib.request.build_opener");
        let opener = opener
            .part_of("", [own(target, "NoRedirectHandler")])
            .await?;
        opener.part("open").await?
    };
    let outcome = own(target, "Outcome");
    let (status, head) = match ask(&opener, &request).await {
        Ok(answer) => answer,
        Err(error) if is_a(target, &error, &["urllib.error:HTTPError"]).await? => {
            let answer = target.other("typing:cast").part_of("", ((), error)).await?;
            let status: i64 = answer.field("code").await?;
            let head = answer.child("headers").await?;
            answer.call::<IgnoredAny>("close", ()).await?;
            (status, head)
        }
        Err(error) => {
            let classes = [
                "http.client:HTTPException",
                "builtins:OSError",
                "builtins:ValueError",
            ];
            if !is_a(target, &error, &classes).await? {
                return Err(error);
            }
            tracing::debug!("status report: no reply ({})", error.class_name());
            return outcome.part_of("", ["failed"]).await;
        }
    };
    let time = async |name: &str| {
        let text: Option<String> = match &head {
            Some(head) => head.call("get", [name]).await?,
            None => None,
        };
        Ok::<_, HermesError>(seconds(text.as_deref()))
    };
    match status {
        200..300 => {
            let next = json!({"report_interval_s": time("Report-Interval").await?});
            outcome.part_of_named("", ("stored", status), next).await
        }
        429 | 503 => {
            let wait = time("Retry-After").await?;
            outcome.part_of("", ("throttled", status, wait)).await
        }
        401 | 403 => outcome.part_of("", ("rejected", status)).await,
        500.. => outcome.part_of("", ("failed", status)).await,
        _ => outcome.part_of("", ("refused", status)).await,
    }
}

/// The number and the head of the answer. Nobody reads its text.
async fn ask<'a>(opener: &Live<'a>, request: &Live<'a>) -> Step<(i64, Option<Live<'a>>)> {
    let most = json!({"timeout": opener.given("timeout")});
    let scope = opener.open("", [request], most).await?;
    let answer = scope.object()?;
    let read = async {
        let status: Value = answer.field("status").await?;
        let status: i64 = answer.function("builtins:int", [status]).await?;
        Ok((status, answer.child("headers").await?))
    };
    scope.leave(read.await).await
}
