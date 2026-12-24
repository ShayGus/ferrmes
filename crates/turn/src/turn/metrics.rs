//! What Hermes counts of the messages that it sends. The Python program keeps the numbers.

use serde_json::{Value, json};

use super::tools::{all_of, each_of, given, tell};
use crate::rules::{
    Rule,
    live::Live,
    macros::flow,
    values::{Object, is_true},
};

macro_rules! metrics {
    ($name:literal) => {
        concat!("hermes_cli.observability.shared_metrics_gateway:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    // One line for each message, with all its retries.
    flow!(
        metrics!("records_delivery.<locals>.wrapper"),
        |call| async {
            let send = Live::argument(call, "send");
            let args = each_of(&send.given("args")).await?;
            let named = all_of(call, "kwargs").await?;
            let chat = match args.first() {
                Some(first) if !named.has("chat_id") => first.clone(),
                _ => named.value("chat_id"),
            };
            // The turn is over, so the profile of now can be another one. The line goes to the profile of the chat.
            let home = send.other(metrics!("_chat_home"));
            let home: Value = home.call("", (given("self"), &chat)).await?;
            let args: Vec<_> = [given("self")].into_iter().chain(args).collect();
            let result = send.part_of_named("", args, named.into()).await;
            let mut row = vec![
                json!(Object::name(metrics!("_in_home"))),
                home,
                json!(Object::name(metrics!("_record_delivery"))),
                given("self"),
            ];
            let submit = send.other(metrics!("_submit"));
            match &result {
                Ok(result) => {
                    let done: Option<Value> = result.known_field("success").await?;
                    if done.is_some_and(|done| done.is_boolean()) {
                        row.push(json!(result));
                        submit
                            .call_named::<Value>("", row, json!({"chat_id": chat}))
                            .await?;
                    }
                }
                Err(error) => {
                    let named = json!({"exc": error, "chat_id": chat});
                    submit.call_named::<Value>("", row, named).await?;
                }
            }
            result
        }
    ),
    // The first text that a person sees stops the clock of the answer.
    flow!(
        metrics!("stops_reply_clock.<locals>.wrapper"),
        |call| async {
            let send = Live::argument(call, "send_or_edit");
            let args = each_of(&send.given("args")).await?;
            let args: Vec<_> = [given("self")].into_iter().chain(args).collect();
            let named = all_of(call, "kwargs").await?.into();
            let done: Value = send.call_named("", args, named).await?;
            let this = Live::argument(call, "self");
            let text: Option<Value> = this.known_field("_last_sent_text").await?;
            if done == json!(true) && text.is_some_and(|text| is_true(&text)) {
                let adapter = this.child("adapter").await?;
                let chat: Option<Value> = this.known_field("chat_id").await?;
                let stop = this.other(metrics!("stop_reply_clock"));
                tell(&stop, "", (adapter, chat)).await?;
            }
            Ok(done)
        }
    ),
];
