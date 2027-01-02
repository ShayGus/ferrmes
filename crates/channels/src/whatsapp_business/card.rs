//! The cards with buttons, in the form of the Graph API.

use std::borrow::Cow;

use serde_json::{Value, json};

use crate::{
    ApprovalAnswer, CommandApproval, Notices, Question, SlashConfirm,
    python::strip,
    telegram::control::{deadline, tr},
    text::first_characters,
};

/// The longest text of a card, in characters.
const LONGEST_BODY: usize = 1024;
const LONGEST_BUTTON: usize = 20;
const LONGEST_ROW: usize = 24;
const LONGEST_DESCRIPTION: usize = 72;
/// What a card shows of a command at least. A longer reason gives way.
const SHORTEST_COMMAND: usize = 120;
/// The choices of one question that a card can show.
const MOST_CHOICES: usize = 10;
/// More choices than this are a list.
const MOST_BUTTONS: usize = 3;

fn length(text: &str) -> usize {
    text.chars().count()
}

/// `_truncate_button_label`.
fn label(text: &str, limit: usize) -> String {
    let text = strip(text);
    if length(text) <= limit {
        text.to_owned()
    } else {
        format!("{}…", first_characters(text, limit - 1))
    }
}

/// `_truncate_body`.
fn body(text: &str) -> Cow<'_, str> {
    if length(text) <= LONGEST_BODY {
        text.into()
    } else {
        format!("{}...", first_characters(text, LONGEST_BODY - 3)).into()
    }
}

fn buttons(text: &str, buttons: &[(String, &str)]) -> Value {
    let button = |(id, title): &(String, &str)| json!({"type": "reply", "reply": {"id": id, "title": label(title, LONGEST_BUTTON)}});
    json!({
        "type": "button",
        "body": {"text": body(text)},
        "action": {"buttons": buttons.iter().map(button).collect::<Vec<_>>()},
    })
}

/// A question with its choices. The text has each choice in full, because a button has room for a number only.
pub(super) fn question(question: &Question, notices: &Notices) -> Value {
    let id = &question.id;
    let choices: Vec<_> = question
        .choices
        .iter()
        .take(MOST_CHOICES)
        .map(|choice| strip(choice))
        .filter(|choice| !choice.is_empty())
        .collect();
    let numbers: Vec<_> = (1..=choices.len())
        .map(|number| number.to_string())
        .collect();
    let lines: Vec<_> = numbers
        .iter()
        .zip(&choices)
        .map(|(number, choice)| format!("{number}. {choice}"))
        .collect();
    let text = format!("❓ {}\n\n{}", strip(&question.text), lines.join("\n"));
    if choices.len() <= MOST_BUTTONS {
        let taps: Vec<_> = numbers
            .iter()
            .enumerate()
            .map(|(index, number)| (format!("cl:{id}:{index}"), number.as_str()))
            .collect();
        return buttons(&text, &taps);
    }
    let words = &notices.whatsapp;
    let row = |tap: &str, title: &str, description: &str| {
        json!({
            "id": format!("cl:{id}:{tap}"),
            "title": label(title, LONGEST_ROW),
            "description": label(description, LONGEST_DESCRIPTION),
        })
    };
    let mut rows: Vec<_> = numbers
        .iter()
        .zip(&choices)
        .enumerate()
        .map(|(index, (number, choice))| row(&index.to_string(), number, choice))
        .collect();
    rows.push(row("other", &words.other_title, &words.other_description));
    json!({
        "type": "list",
        "body": {"text": body(&text)},
        "action": {
            "button": label(&words.list_button, LONGEST_BUTTON),
            "sections": [{"title": words.list_section, "rows": rows}],
        },
    })
}

pub(super) fn slash_confirm(request: &SlashConfirm, notices: &Notices) -> Value {
    let words = &notices.whatsapp;
    let id = &request.id;
    buttons(
        &format!("*{}*\n\n{}", request.title, request.text),
        &[
            (format!("sc:once:{id}"), &words.confirm_once),
            (format!("sc:always:{id}"), &words.confirm_always),
            (format!("sc:cancel:{id}"), &words.confirm_cancel),
        ],
    )
}

/// The question about a command. Meta allows three buttons, so the answers for a session and for always are not there.
pub(super) fn approval(id: &str, text: &str, can_approve: bool, notices: &Notices) -> Value {
    let words = &notices.whatsapp;
    let approve = (format!("appr:{id}:approve"), words.approve.as_str());
    let deny = (format!("appr:{id}:deny"), words.deny.as_str());
    if can_approve {
        buttons(text, &[approve, deny])
    } else {
        buttons(text, &[deny])
    }
}

/// The text of the question about a command, and whether the command is cut. `is_shown` says that the person has the
/// whole command already (`render_exec_approval` in `gateway/platforms/base_exec_approval.py`).
pub(super) fn approval_text(
    request: &CommandApproval,
    language: &str,
    is_shown: bool,
) -> (String, bool) {
    let header = format!("⚠️ *{}*\n\n", tr(language, "header"));
    let label = format!("{}: ", tr(language, "reason_label"));
    let end = format!("\n\n{}", deadline(language, request));
    let notice = if is_shown {
        "truncated_full_above"
    } else {
        "truncated_deny_only"
    };
    let total = length(&request.command).to_string();
    let notice = format!("\n\n{}", tr(language, notice).replace("{total}", &total));
    let room = |reason: &str| {
        let others = [&header, "```\n", "\n```\n\n", &label, reason, "...", &end];
        LONGEST_BODY.saturating_sub(others.into_iter().map(length).sum())
    };
    let reason = match request.reason.as_str() {
        "" => tr(language, "default_reason"),
        reason => reason,
    };
    // The reason gives way first, because the notice and the end must stay.
    let longest_reason =
        room("").saturating_sub(length(&notice) + SHORTEST_COMMAND + length("..."));
    let reason = cut(reason, longest_reason);
    let room = room(&reason);
    // A fence in the command would close the one around it, so that one gets longer and takes room.
    let shown = |fence: usize| {
        let room = room.checked_sub(2 * (fence - SHORTEST_FENCE));
        match room {
            Some(room) if length(&request.command) <= room => Cow::from(&request.command),
            room => cut(
                &request.command,
                room.unwrap_or_default().saturating_sub(length(&notice)),
            ),
        }
    };
    let (mut low, mut high) = (SHORTEST_FENCE, fence_for(&request.command));
    while low < high {
        let middle = usize::midpoint(low, high);
        if fence_for(&shown(middle)) <= middle {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    let shown = shown(low);
    let fence = "`".repeat(fence_for(&shown));
    let is_cut = shown != request.command;
    let notice = if is_cut { notice.as_str() } else { "" };
    let text = format!("{header}{fence}\n{shown}\n{fence}\n\n{label}{reason}{notice}{end}");
    (text, is_cut)
}

const SHORTEST_FENCE: usize = 3;

/// The length of a fence that no row of backticks in the text can close (`code_fence`).
fn fence_for(text: &str) -> usize {
    let longest = text.split(|c| c != '`').map(str::len).max();
    (longest.unwrap_or_default() + 1).max(SHORTEST_FENCE)
}

/// `_ea_fit`.
fn cut(text: &str, limit: usize) -> Cow<'_, str> {
    if length(text) <= limit {
        text.into()
    } else {
        format!("{}...", first_characters(text, limit)).into()
    }
}

/// Whether the buttons may let the command run.
pub(super) fn can_approve(request: &CommandApproval) -> bool {
    request.answers.contains(&ApprovalAnswer::Once)
}
