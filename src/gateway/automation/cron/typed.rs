//! `/cron` in a chat window. Only the gateway changes the timed jobs, because its own clock starts them.

use serde_json::{Value, json};

use crate::gateway::{
    busy::{made, partial},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::Object,
    },
};

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_cron_commands:cron_read",
        &[],
        |_call, tokens: Vec<String>| what_to_read(&tokens)
    ),
    flow!(
        "gateway.session_cron_commands:run_cron",
        |call, arg: Value| async {
            let owner = Live::argument(call, "authority");
            let lines = Object::name("hermes_cli.cli_cron_lines:cron_command_lines");
            let lines = partial(&owner, (lines, arg), json!({})).await?;
            // A run waits for its job, and the job needs a thread of the usual pool. So this has a thread of the turns.
            let run = made("operator:attrgetter", &["runner"]);
            let run = made("operator:call", &(run, &owner));
            let name = "_run_in_executor_with_context";
            let place = made("builtins:getattr", &(run, name, Value::Null));
            let read = "gateway.session_info_reads:owner_lines";
            owner.function::<Value>(read, (&owner, lines, place)).await
        }
    ),
];

/// What `/cron` shows with these words. `None` for a command that changes a job.
fn what_to_read(words: &[String]) -> Option<&'static str> {
    let Some((first, rest)) = words.split_first() else {
        return Some("overview");
    };
    let is_all = |word: &String| word == "--all" || word == "-a";
    if first.to_lowercase() != "list" || !rest.iter().all(is_all) {
        return None;
    }
    Some(if rest.is_empty() { "list" } else { "list-all" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_look_at_the_jobs_is_not_a_change() {
        let look = |line: &str| {
            let words: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
            what_to_read(&words)
        };
        assert_eq!(look(""), Some("overview"));
        assert_eq!(look("LIST"), Some("list"));
        assert_eq!(look("list -a --all"), Some("list-all"));
        assert_eq!(look("list --x"), None);
        assert_eq!(look("remove 1"), None);
    }
}
