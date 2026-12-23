//! `/rollback` and `/diff`: what the agent changed in the files, and how to get an old state back.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    command::Place,
    loose::{split_lines, text},
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::words,
    rules::{Rule, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_rollback_command",
        rollback
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_diff_command",
        diff
    ),
];

/// Lists the saved states of the files, or brings one back.
async fn rollback(place: &Place<'_>) -> Step<String> {
    /// The files that stay as they are, and the text about them.
    const KEPT: [(&str, &str); 3] = [
        ("skipped_user_edits", "gateway.rollback.kept_user_edits"),
        ("skipped_oversize", "gateway.rollback.kept_oversize"),
        ("failed_deletes", "gateway.rollback.failed_deletes"),
    ];
    const SHOWN: usize = 5;
    let gateway = &place.gateway;
    let states = gateway.make("_checkpoint_manager", [&place.source]).await?;
    let Some(states) = states else {
        return place.text("gateway.rollback.not_enabled", json!({})).await;
    };
    let folder: Value = place.ask("_terminal_cwd", ()).await?;
    let args = place.args().await?;
    // Also the files that the user changed.
    let is_all = |word: &&str| ["--all", "--force"].contains(&word.to_lowercase().as_str());
    let has_all = words(&args).any(|word| is_all(&word));
    let wanted: Vec<_> = words(&args).filter(|word| !is_all(word)).collect();
    let wanted = wanted.join(" ");
    // The files of a chat in a container are not those of this computer.
    let reason: Option<String> = states.call("unsupported_backend_reason", ()).await?;
    let reason = reason.filter(|reason| !reason.is_empty());
    if let Some(reason) = reason.clone().filter(|_| !wanted.is_empty()) {
        return Ok(reason);
    }
    let list = states.part_of("list_checkpoints", [&folder]).await?;
    if wanted.is_empty() {
        let show = "agent.checkpoints.manager:format_checkpoint_list";
        let list: String = place.function(show, (&list, &folder)).await?;
        return Ok(match reason {
            Some(reason) => reason + "\n" + &list,
            None => list,
        });
    }
    let count = list.length().await?;
    if count == 0 {
        let values = json!({"cwd": folder});
        return place.text("gateway.rollback.none_found", values).await;
    }
    let find = "agent.checkpoints.refs:resolve_checkpoint_ref";
    let found = place.function::<Value>(find, (&list, &wanted)).await;
    let found = match except(found)? {
        Ok(found) => found,
        Err(error) if is_a(gateway, &error, &["builtins:ValueError"]).await? => {
            let values = json!({"max": count});
            return place.text("gateway.rollback.invalid_number", values).await;
        }
        Err(error) => return Err(error),
    };
    let done: Map<String, Value> = states
        .call_named("restore", (&folder, found), json!({"safe": !has_all}))
        .await?;
    let field = |name| done.get(name).cloned().unwrap_or_default();
    if !is_true(&field("success")) {
        let values = json!({"error": field("error")});
        return place.text("gateway.rollback.restore_failed", values).await;
    }
    let values = json!({"hash": field("restored_to"), "reason": field("reason")});
    let mut answer = place.text("gateway.rollback.restored", values).await?;
    for (field, key) in KEPT {
        let files = done.get(field).and_then(Value::as_array);
        let Some(files) = files.filter(|files| !files.is_empty()) else {
            continue;
        };
        let mut names = files.iter().take(SHOWN).map(text).collect::<Vec<_>>();
        let names = match files.len().checked_sub(SHOWN) {
            Some(more @ 1..) => format!("{} (+{more})", names.join(", ")),
            _ => std::mem::take(&mut names).join(", "),
        };
        let line = place.text(key, json!({"files": names})).await?;
        answer = answer + "\n" + &line;
    }
    Ok(answer)
}

/// Shows what changed in the folder: since the last commit, or since the chat began.
async fn diff(place: &Place<'_>) -> Step<String> {
    let args = place.args().await?.to_lowercase();
    let is_short = words(&args).any(|word| word == "--stat" || word == "stat");
    let mode = words(&args).fold("working", |mode, word| match word {
        "staged" | "--staged" | "cached" | "--cached" => "staged",
        "all" | "--all" | "head" => "all",
        "session" => "session",
        _ => mode,
    });
    let folder: Value = place.ask("_terminal_cwd", ()).await?;
    let changes: Changes = if mode == "session" {
        let states = place
            .gateway
            .make("_checkpoint_manager", [&place.source])
            .await?;
        let Some(states) = states else {
            return place.text("gateway.diff.not_enabled", json!({})).await;
        };
        let reason: Option<String> = states.call("unsupported_backend_reason", ()).await?;
        if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
            return Ok(reason);
        }
        let find = states.child("session_diff").await?;
        place.off_loop((find, folder)).await?
    } else {
        let find = "hermes_cli.working_diff:collect_working_diff";
        let find = place.gateway.other(find);
        place.off_loop((find, folder, mode)).await?
    };
    if is_true(&changes.success) {
        return changes.show(place, is_short).await;
    }
    let error = if is_true(&changes.error) {
        changes.error
    } else {
        let key = "gateway.diff.err_default";
        place.text(key, json!({})).await?.into()
    };
    let values = json!({"error": error});
    place.text("gateway.diff.failed", values).await
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Changes {
    success: Value,
    error: Value,
    empty: Value,
    stat: String,
    diff: String,
    untracked: Vec<Value>,
}

impl Changes {
    async fn show(&self, place: &Place<'_>, is_short: bool) -> Step<String> {
        const SHOWN: usize = 15;
        let Self {
            stat,
            diff,
            untracked,
            ..
        } = self;
        if is_true(&self.empty) || (stat.is_empty() && diff.is_empty() && untracked.is_empty()) {
            return place.text("gateway.diff.no_changes", json!({})).await;
        }
        let mut parts = Vec::new();
        if !stat.is_empty() {
            parts.push(format!("```\n{stat}\n```"));
        }
        if !untracked.is_empty() {
            let files = untracked.iter().take(SHOWN);
            let files: Vec<_> = files.map(|file| format!("+ {}", text(file))).collect();
            let more = match untracked.len().checked_sub(SHOWN) {
                Some(more @ 1..) => {
                    let values = json!({"count": more});
                    place.text("gateway.diff.more_untracked", values).await?
                }
                _ => String::new(),
            };
            let label = place.text("gateway.diff.untracked_label", json!({}));
            let (label, files) = (label.await?, files.join("\n"));
            parts.push(format!("{label}\n```\n{files}{more}\n```"));
        }
        if !is_short && !diff.is_empty() {
            let (shown, cut_at) = cut(diff);
            let note = match cut_at {
                Some(lines) => {
                    let values = json!({"lines": lines});
                    place.text("gateway.diff.truncated_note", values).await?
                }
                None => String::new(),
            };
            parts.push(format!("```diff\n{shown}{note}\n```"));
        }
        Ok(parts.join("\n\n"))
    }
}

/// The part of the changes that a chat can show, and the number of all lines when that is not everything.
fn cut(diff: &str) -> (String, Option<usize>) {
    const LINES: usize = 60;
    const LETTERS: usize = 3000;
    let lines = split_lines(diff);
    let mut is_cut = lines.len() > LINES;
    let mut shown = if is_cut {
        lines[..LINES].join("\n")
    } else {
        diff.to_owned()
    };
    if let Some((end, _)) = shown.char_indices().nth(LETTERS) {
        shown.truncate(end);
        is_cut = true;
    }
    (shown, is_cut.then_some(lines.len()))
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_long_diff_is_cut() {
        assert_eq!(cut("a\nb\n"), ("a\nb\n".to_owned(), None));
        let (shown, lines) = cut(&"x\n".repeat(61));
        assert_eq!((shown.len(), lines), (119, Some(61)));
        let (shown, lines) = cut(&"é".repeat(3001));
        assert_eq!((shown.chars().count(), lines), (3000, Some(1)));
    }
}
