//! The lines of the log without secrets.

use serde_json::Value;

use super::{
    Ways, hide, in_log_urls,
    patterns::{EXC_UNSAFE_CHARS, LOG_LINE_STAMP, LOG_UNSAFE_CHARS},
    redact, urls,
};
use crate::{
    pattern::Pattern,
    rules::{HermesError, Rule, live::Live, macros::flow},
};

fn spaces(pattern: &Pattern, text: &str) -> String {
    pattern.replace(text, |_| " ".to_owned())
}

pub(super) const RULES: &[Rule] = &[
    flow!(redact!("RedactingFormatter.format"), |call| async {
        let (me, record) = (Live::argument(call, "self"), Live::argument(call, "record"));
        // Other handlers get the record as it was.
        let safe = me.other("copy:copy").part_of("", [&record]).await?;
        let text: String = record.call("getMessage", ()).await?;
        let text = hide(&me, text, Ways::default()).await?;
        safe.set("msg", spaces(&LOG_UNSAFE_CHARS, &text)).await?;
        safe.set("args", Value::Null).await?;
        let above = me.other("logging:Formatter.format");
        let line: String = above.call("", (&me, &safe)).await?;
        let mut line = in_log_urls(&me, hide(&me, line, Ways::default()).await?).await?;
        if record.field::<String>("name").await? == "aiohttp.access" {
            line = urls::hide_strictly(&line);
        }
        let line = spaces(&EXC_UNSAFE_CHARS, &line);
        let Some((first, rest)) = line.split_once('\n') else {
            return Ok(line);
        };
        // A line of an error that begins like a line of the log would look like a new one.
        let rest = rest.split('\n');
        let rest = rest.map(|line| LOG_LINE_STAMP.replace(line, |_| "_".to_owned()));
        let rest: Vec<String> = rest.collect();
        Ok::<_, HermesError>(format!("{first}\n{}", rest.join("\n")))
    })
    .alone(),
    flow!(redact!("RedactingFormatter.formatMessage"), |call| async {
        let (me, record) = (Live::argument(call, "self"), Live::argument(call, "record"));
        let shown = me.other("hermes_logging:display_record");
        let shown = shown.part_of("", [record]).await?;
        let above = me.other("logging:Formatter.formatMessage");
        above.call::<String>("", (&me, shown)).await
    }),
];
