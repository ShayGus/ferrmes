//! The questions of the gateway: a command that needs a yes, a choice, or a slash command that needs a second look. An
//! app with buttons draws its own card and takes the texts and the choices from here. The others get a text.

use serde_json::{Map, Value, json};

use super::{Result, are_same, caught, is_true, not_supported, shown};
use crate::gateway::{
    delivery::{
        approval::{Card, deadline, own_text},
        objects::translated,
        python_text::{after_letters, len},
    },
    python::first_letters,
    rules::{
        Call, Rule,
        live::Live,
        values::{Dict, Object, Tuple},
    },
};

const LABELS: &str = "_EA_ACTION_LABELS";
const STYLES: &str = "_EA_ACTION_STYLES";

pub(super) const RULES: &[Rule] = &[
    // The texts of the card.
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._EA_HEADER",
        &[],
        |call| async {
            let text = own_text(call, "header", json!({})).await?;
            Ok(format!("⚠️ {text}\n\n"))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._EA_REASON_LABEL",
        &[],
        |call| async { Ok(own_text(call, "reason_label", json!({})).await? + ": ") }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._EA_SMART_DENY_LINE",
        &[],
        |call| async {
            let text = own_text(call, "smart_deny_line", json!({})).await?;
            Ok(format!("\n\n{text}"))
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._EA_ACTION_LABELS",
        &[],
        |call| async {
            let labels = Live::name(call, "gateway.platforms.base:ea_action_labels");
            labels.make("", ()).await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._truncate_preview",
        &[],
        |_call, text: Value, budget: usize, suffix: String| {
            let text = if is_true(&text) {
                shown(&text)
            } else {
                String::new()
            };
            let start = first_letters(&text, budget);
            if start.len() < text.len() {
                format!("{start}{suffix}")
            } else {
                text
            }
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._ea_escape",
        &[],
        |_call| Object::argument("text")
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._ea_fit",
        &[],
        |call, text: Value, budget: i64, suffix: String| async {
            let text = if is_true(&text) {
                shown(&text)
            } else {
                String::new()
            };
            let this = Live::argument(call, "self");
            let size = Size {
                escape: match Live::optional(call, "escape") {
                    Some(escape) => escape,
                    None => this.part("_ea_escape").await?,
                },
                count: this.part("message_len_fn").await?,
            };
            let start = size.start(&text, budget).await?;
            Ok(if start.len() < text.len() {
                format!("{start}{suffix}")
            } else {
                text
            })
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._exec_approval_cmd_budget",
        &[],
        |call, description: String, smart_denied: Value| async {
            let card = Card::of(call, "self").await?;
            card.room(&description, is_true(&smart_denied)).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._ea_deadline_line",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let seconds = "gateway.platforms.base:approval_timeout_seconds";
            let seconds = this.function(seconds, ()).await?;
            let line = deadline(call, seconds).await?;
            let line: String = this.call("_ea_escape", [line]).await?;
            let start: String = this.field("_EA_DEADLINE_PREFIX").await?;
            Ok(start + &line)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._format_exec_approval",
        &[],
        |call,
         command: Value,
         description: Value,
         smart_denied: Value,
         full_command_shown: Value| async {
            let question = Question::of(call, &command, &description, &smart_denied).await?;
            let (text, _) = question.text(is_true(&full_command_shown)).await?;
            Ok(text)
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._exec_approval_actions",
        &[LABELS, STYLES],
        |call, allow_permanent: Value, allow_session: Value, smart_denied: Value| {
            let labels: Dict = call.need(LABELS)?;
            let styles: Dict = call.need(STYLES)?;
            let is_session = !is_true(&smart_denied) && is_true(&allow_session);
            // The answer for a risky command is only for this one time.
            let choices = [
                ("once", true),
                ("session", is_session),
                ("always", is_session && is_true(&allow_permanent)),
                ("deny", true),
            ];
            let choices = choices.into_iter().filter(|(_, is_possible)| *is_possible);
            let rows = choices.map(|(choice, _)| {
                let style = styles.0.get(choice).cloned();
                let label = labels.0.get(choice)?.clone();
                Some(Tuple {
                    items: (label, choice, style.unwrap_or_else(|| "".into())),
                })
            });
            rows.collect::<Option<Vec<_>>>()?
        }
    ),
    plain!(
        "gateway.platforms.base:ExecApprovalPrompt.choices",
        &["actions"],
        |call| {
            let rows: Vec<Tuple<(Value, Value, Value)>> = call.need("actions")?;
            let choices = rows.into_iter().map(|row| row.items.1);
            choices.collect::<Vec<_>>()
        }
    ),
    // The card.
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.supports_exec_approval_buttons",
        &[],
        |call| async {
            const DRAW: &str = "_send_exec_approval_prompt";
            let class = Live::argument(call, "cls");
            let base = class.other("gateway.platforms.base:BasePlatformAdapter");
            let (own, base) = (class.child(DRAW).await?, base.child(DRAW).await?);
            Ok(!are_same(own.as_ref(), base.as_ref()).await?)
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_exec_approval",
        &[],
        |call, command: Value, description: Value, smart_denied: Value| async {
            let question = Question::of(call, &command, &description, &smart_denied).await?;
            question.send().await
        }
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter._send_exec_approval_prompt",
        &[],
        |_call| not_supported()
    ),
    plain!(
        "gateway.platforms.base:BasePlatformAdapter.send_slash_confirm",
        &[],
        |_call| not_supported()
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter._format_choice_page",
        &[],
        |call, options: Vec<Value>, page: i64, per_page: i64| async {
            choice_page(&Live::argument(call, "options"), &options, page, per_page).await
        }
    ),
    flow!(
        "gateway.platforms.base:BasePlatformAdapter.send_clarify",
        &[],
        |call, question: Value, choices: Option<Vec<Value>>, clarify_id: Value| async {
            let this = Live::argument(call, "self");
            let mut text = translated(
                &this,
                "gateway.clarify.question",
                json!({"question": question}),
            )
            .await?;
            if let Some(choices) = choices.filter(|choices| !choices.is_empty()) {
                text += &choice_lines(&this, &choices, &clarify_id).await?;
                // The next message of the person is the answer.
                let wait = "approval.clarify_gateway:mark_awaiting_text";
                this.other(wait).run("", [clarify_id]).await?;
            }
            let message = json!({
                "chat_id": this.given("chat_id"), "content": text, "metadata": this.given("metadata"),
            });
            this.make_named("send", (), message).await
        }
    ),
];

/// How the app counts a text on a card. The marks of the app can make the text longer.
struct Size<'a> {
    escape: Live<'a>,
    count: Live<'a>,
}

impl Size<'_> {
    async fn of(&self, text: &str) -> Result<i64> {
        let text: Value = self.escape.call("", [text]).await?;
        self.count.call("", [text]).await
    }

    /// The longest start of the text that is not larger than `most`.
    async fn start<'t>(&self, text: &'t str, most: i64) -> Result<&'t str> {
        if self.of(text).await? <= most {
            return Ok(text);
        }
        let (mut low, mut high) = (0, len(text));
        while low < high {
            let middle = (low + high).div_ceil(2);
            if self.of(&text[..after_letters(text, middle)]).await? <= most {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        Ok(&text[..after_letters(text, low)])
    }
}

/// The question "may I run this command?".
struct Question<'a> {
    call: &'a Call,
    this: Live<'a>,
    card: Card<'a>,
    command: String,
    reason: String,
    is_risky: bool,
}

impl<'a> Question<'a> {
    async fn of(call: &'a Call, command: &Value, reason: &Value, is_risky: &Value) -> Result<Self> {
        Ok(Self {
            call,
            this: Live::argument(call, "self"),
            card: Card::of(call, "self").await?,
            command: if is_true(command) {
                shown(command)
            } else {
                String::new()
            },
            reason: match reason {
                Value::Null => own_text(call, "default_reason", json!({})).await?,
                Value::String(reason) => reason.clone(),
                reason if is_true(reason) => shown(reason),
                _ => String::new(),
            },
            is_risky: is_true(is_risky),
        })
    }

    /// The text of the card, and whether it cuts the command.
    async fn text(&self, is_shown: bool) -> Result<(String, bool)> {
        let reason = self.reason.clone();
        self.card
            .write(&self.command, reason, self.is_risky, is_shown)
            .await
    }

    async fn send(&self) -> Result<Option<Live<'a>>> {
        const NAMES: [&str; 5] = [
            "chat_id",
            "session_key",
            "metadata",
            "smart_denied",
            "request_id",
        ];
        let (call, this) = (self.call, &self.this);
        let given = |name: &str| call.get::<Value>(name).unwrap_or_default();
        let choices = json!({
            "allow_permanent": given("allow_permanent"), "allow_session": given("allow_session"),
            "smart_denied": given("smart_denied"),
        });
        let mut actions: Vec<Value> = this
            .call_named("_exec_approval_actions", (), choices)
            .await?;
        let (mut text, is_cut) = self.text(true).await?;
        let request = json!([given("session_key"), given("request_id")]);
        let metadata: Option<Dict> = call.get("metadata");
        let metadata = metadata.unwrap_or_default().0;
        let chat = given("chat_id");
        let is_readable = self
            .card
            .shows_all(&chat, &request, &self.command, metadata, is_cut);
        if !is_readable.await? {
            (text, _) = self.text(false).await?;
            // Nobody says yes to a command that they cannot read.
            actions.retain(|action| action["$tuple"][1] == "deny");
        }
        let mut prompt = Map::from_iter([
            ("command".to_owned(), self.command.as_str().into()),
            ("description".to_owned(), self.reason.as_str().into()),
            ("text".to_owned(), text.into()),
            ("actions".to_owned(), actions.into()),
        ]);
        for name in NAMES {
            prompt.insert(name.to_owned(), json!(Object::argument(name)));
        }
        let class = this.other("gateway.platforms.base:ExecApprovalPrompt");
        let prompt = class.make_named("", (), prompt.into()).await?;
        this.make("_send_exec_approval_prompt", [prompt]).await
    }
}

/// One page of a long list, and what the app shows under it.
async fn choice_page(
    any: &Live<'_>,
    options: &[Value],
    page: i64,
    per_page: i64,
) -> Result<Tuple<(Vec<Value>, Value)>> {
    let total = i64::try_from(options.len()).unwrap_or(i64::MAX);
    let pages = (total + per_page - 1).div_euclid(per_page).max(1);
    let page = page.clamp(0, pages - 1);
    let start = page * per_page;
    let end = (start + per_page).min(total);
    let about = if pages > 1 {
        let numbers = json!({"start": start + 1, "end": end, "total": total});
        translated(any, "gateway.picker.page_info", numbers).await?
    } else {
        String::new()
    };
    let place = |number: i64| usize::try_from(number).unwrap_or_default();
    let shown = options.get(place(start)..place(end)).unwrap_or_default();
    let meta = json!({
        "page": page, "total_pages": pages, "start": start, "end": end, "total": total, "page_info": about,
    });
    Ok(Tuple {
        items: (shown.to_vec(), meta),
    })
}

/// The lines under a question: the choices with their numbers, and how to answer.
async fn choice_lines(any: &Live<'_>, choices: &[Value], question: &Value) -> Result<String> {
    let waiting = "approval.clarify_gateway:get_pending";
    let work = async {
        match any.made_by(waiting, [question]).await? {
            Some(waiting) => waiting.is_on("multi_select").await,
            None => Ok(false),
        }
    };
    let hint = if caught(work.await)?.unwrap_or_default() {
        "gateway.clarify.hint_multi"
    } else {
        "gateway.clarify.hint_single"
    };
    let hint = translated(any, hint, json!({})).await?;
    let mut lines = "\n".to_owned();
    for (index, choice) in choices.iter().enumerate() {
        let line = json!({"index": index + 1, "choice": choice});
        lines.push('\n');
        lines += &translated(any, "gateway.clarify.option_line", line).await?;
    }
    Ok(format!("{lines}\n\n{hint}"))
}
