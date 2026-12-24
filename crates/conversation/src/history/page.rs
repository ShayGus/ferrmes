//! A chat as one HTML file that needs no other file: `hermes_cli.session_export_html`.

use chrono::Local;
use serde_json::{Map, Value, json};

use super::times;
use crate::{
    held::fill,
    loose::{dict, to_text},
    python::is_true,
    rules::live::Live,
    step::Step,
};

/// `HTML_TEMPLATE` of Hermes. The names in brackets are the places for the parts.
const PAGE: &str = include_str!("page.html");

macro_rules! icon {
    ($size:literal, $name:literal, $lines:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width=""#, $size, r#"" height=""#, $size,
            r#"" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" "#,
            r#"stroke-linejoin="round" class=""#, $name, r#"">"#, $lines, "</svg>"
        )
    };
}

const USER: &str = icon!(
    "16",
    "lucide lucide-user",
    r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"#
);
const BOT: &str = icon!(
    "16",
    "lucide lucide-bot",
    r#"<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/>"#
);
const TERMINAL: &str = icon!(
    "16",
    "lucide lucide-terminal",
    r#"<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>"#
);
const WRENCH: &str = icon!(
    "16",
    "lucide lucide-wrench",
    r#"<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>"#
);
const SPARKLES: &str = icon!(
    "16",
    "lucide lucide-sparkles",
    r#"<path d="m12 3-1.912 5.813a2 2 0 0 1-1.275 1.275L3 12l5.813 1.912a2 2 0 0 1 1.275 1.275L12 21l1.912-5.813a2 2 0 0 1 1.275-1.275L21 12l-5.813-1.912a2 2 0 0 1-1.275-1.275L12 3Z"/><path d="M5 3v4"/><path d="M19 17v4"/><path d="M3 5h4"/><path d="M17 19h4"/>"#
);
const CHEVRON: &str = icon!(
    "14",
    "chevron lucide lucide-chevron-right",
    r#"<path d="m9 18 6-6-6-6"/>"#
);
const SHIELD: &str = icon!(
    "16",
    "lucide lucide-shield",
    r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.5 3.8 17 5 19 5a1 1 0 0 1 1 1z"/>"#
);

type Row = Map<String, Value>;

/// Writes a chat for the page. It reads each time through the log, because a damaged row can have any value there.
struct Writer<'w, 'a> {
    near: &'w Live<'a>,
    session: &'w Row,
}

/// The whole page for one chat.
pub async fn page(near: &Live<'_>, session: &Row) -> Step<String> {
    let writer = Writer { near, session };
    let view = writer.view().await?;
    let nonce: String = near
        .function("hermes_cli.session_export_html:secrets.token_urlsafe", [16])
        .await?;
    let title = escape(&or(session.get("title"), "Hermes Session"));
    let made = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    Ok(fill(
        PAGE,
        &[
            ("page_title", &title),
            ("sidebar_html", ""),
            ("sessions_html", &view),
            ("main_margin", "0"),
            ("layout_class", "layout-single"),
            ("generated_at", &made),
            ("script_nonce", &nonce),
        ],
    ))
}

/// The text of a value for a place in the page.
fn escape(value: &Value) -> String {
    let mut text = String::new();
    for letter in to_text(value).chars() {
        match letter {
            '&' => text.push_str("&amp;"),
            '<' => text.push_str("&lt;"),
            '>' => text.push_str("&gt;"),
            '"' => text.push_str("&quot;"),
            '\'' => text.push_str("&#39;"),
            letter => text.push(letter),
        }
    }
    text
}

/// `value or other`.
fn or(value: Option<&Value>, other: &str) -> Value {
    value
        .filter(|value| is_true(value))
        .cloned()
        .unwrap_or_else(|| other.into())
}

/// A part that opens with a click: a call of a tool, a thought or the system prompt.
fn part(kind: &str, class: &str, icon: &str, title: &str, inner: &str, space: usize) -> String {
    let space = " ".repeat(space);
    format!(
        r#"
{space}<div class="{class}">
{space}    <div class="{kind}-header">
{space}        {CHEVRON}
{space}        {icon} {title}
{space}    </div>
{space}    <div class="{kind}-content">
{space}        {inner}
{space}    </div>
{space}</div>
{space}"#
    )
}

/// The text of a message with parts. A picture has only its name.
fn content(message: &Row) -> Value {
    let content = message.get("content").filter(|content| is_true(content));
    let Some(Value::Array(parts)) = content else {
        return content.cloned().unwrap_or_else(|| "".into());
    };
    let parts = parts.iter().filter_map(|part| match dict(part) {
        None => Some(to_text(part)),
        Some(fields) => match fields.get("type").and_then(Value::as_str) {
            Some("text") => Some(fields.get("text").map_or_default(to_text)),
            Some("image_url") => Some("[Image Attachment]".to_owned()),
            _ => None,
        },
    });
    parts.collect::<Vec<_>>().join("\n").into()
}

impl Writer<'_, '_> {
    async fn time(&self, value: Option<&Value>) -> Step<String> {
        let value = value.filter(|value| is_true(value));
        let time = match value {
            Some(value) => times::known(self.near, value, None, "timestamp").await?,
            None => None,
        };
        let time = time.filter(|time| *time != 0.0).map(times::moment);
        let time = time.map(|time| {
            time.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        });
        Ok(time.unwrap_or_else(|| "N/A".to_owned()))
    }

    async fn view(&self) -> Step<String> {
        let session = self.session;
        let id = escape(session.get("id").unwrap_or(&json!("N/A")));
        let title = escape(&or(session.get("title"), "Hermes Session"));
        let model = escape(&or(session.get("model"), "Unknown"));
        let started = self.time(session.get("started_at")).await?;
        let prompt = session
            .get("system_prompt")
            .filter(|prompt| is_true(prompt));
        let prompt = prompt.map_or_default(|prompt| {
            let inner = format!(r#"<div class="content">{}</div>"#, escape(prompt));
            let class = "system-prompt-section active";
            part(
                "system-prompt",
                class,
                SHIELD,
                "System Prompt (Persona)",
                &inner,
                12,
            )
        });
        let messages = self.messages().await?;
        Ok(format!(
            r#"
        <div class="session-view active" id="view-{id}">
            <header class="fade-in">
                <h1>{title}</h1>
                <div class="meta">
                    <div class="meta-item"><strong>ID:</strong> {id}</div>
                    <div class="meta-item"><strong>Model:</strong> {model}</div>
                    <div class="meta-item"><strong>Started:</strong> {started}</div>
                </div>
                {prompt}
            </header>
            <main>
                {messages}
            </main>
        </div>
        "#
        ))
    }

    async fn messages(&self) -> Step<String> {
        let mut all = Vec::new();
        let messages = self.session.get("messages").and_then(Value::as_array);
        for (index, message) in messages.into_iter().flatten().enumerate() {
            let Some(message) = dict(message) else {
                continue;
            };
            if let Some(text) = self.message(index, message).await? {
                all.push(text);
            }
        }
        Ok(all.join("\n"))
    }

    async fn message(&self, index: usize, message: &Row) -> Step<Option<String>> {
        let unknown = json!("unknown");
        let role = message.get("role").unwrap_or(&unknown);
        // Notes of Hermes about the chat itself.
        if role == "session_meta" {
            return Ok(None);
        }
        // A tool of another program can choose the role. In the class only these letters are safe.
        let class: String = to_text(role)
            .to_lowercase()
            .chars()
            .map(|letter| {
                if letter.is_alphanumeric() || matches!(letter, '-' | '_') {
                    letter
                } else {
                    '-'
                }
            })
            .collect();
        // The first messages come one after the other.
        let delay = if index < 10 {
            let delay = crate::python::float_text(
                f64::from(u32::try_from(index).unwrap_or_default()) * 0.05,
            );
            format!(r#" style="animation-delay: {delay}s""#)
        } else {
            String::new()
        };
        let icon = match role.as_str() {
            Some("user") => USER,
            Some("assistant") => BOT,
            Some("system") => SHIELD,
            _ => TERMINAL,
        };
        let time = self.time(message.get("timestamp")).await?;
        let mut html = format!(
            concat!(
                r#"<div class="message message-{} active"{}>  <div class="message-header">    "#,
                r#"<div class="role-badge">{} {} {}</div>    <div class="timestamp">{}</div>  </div>"#,
                r#"  <div class="message-body">"#
            ),
            class,
            delay,
            CHEVRON,
            icon,
            escape(role),
            time
        );
        let calls = message.get("tool_calls").and_then(Value::as_array);
        for call in calls.into_iter().flatten() {
            let function = &call["function"];
            let name = escape(function.get("name").unwrap_or(&unknown));
            let args = escape(function.get("arguments").unwrap_or(&json!("{}")));
            let inner = format!("<pre><code>{args}</code></pre>");
            html += &part(
                "tool-call",
                "tool-call",
                WRENCH,
                &format!("Tool Call: {name}"),
                &inner,
                16,
            );
        }
        let content = content(message);
        if is_true(&content) {
            let mut text = escape(&content);
            if role == "tool" {
                text = format!("<pre><code>{text}</code></pre>");
            }
            html += &format!(r#"  <div class="content">{text}</div>"#);
        }
        let thought = ["reasoning", "reasoning_content"].map(|name| message.get(name));
        if let Some(thought) = thought
            .into_iter()
            .flatten()
            .find(|thought| is_true(thought))
        {
            let inner = format!(r#"<div class="content">{}</div>"#, escape(thought));
            html += &part("reasoning", "reasoning", SPARKLES, "Reasoning", &inner, 12);
        }
        Ok(Some(html + "  </div></div>"))
    }
}
