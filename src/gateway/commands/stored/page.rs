//! One page of a stored chat: its messages, and the summaries of older messages between them.

use std::borrow::Borrow;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::step::{Step, each};
use super::{
    cursor::{Key, Order},
    handoffs::{self, Row, has},
};
use crate::gateway::{
    python::{NoValue, json_dumps, parse},
    rules::{
        Rule,
        live::Live,
        values::{Plain, Set, Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_stored_reads:read_page", |call| {
        let store = Live::argument(&call, "store");
        let read = Look {
            target: call.get("target")?,
            parts: call.get("lineage")?,
            home: call.get("profile_home")?,
            has_images: call.get("inline_images")?,
            order: call.get("order")?,
            limit: call.get("limit")?,
            whole: call.get("whole")?,
            store,
        };
        read.page(call.get("after")?).await
    }),
    function!("gateway.session_stored_reads:_window", |call| {
        let part = Part {
            store: Live::argument(&call, "store"),
            target: call.get("target")?,
            is_latest: call.get("latest")?,
            after: call.get("after")?,
            count: call.get("count")?,
        };
        part.window(call.get("lineage")?, call.get("whole")?).await
    }),
    function!(EARLIER, |call| {
        let store = Live::argument(&call, "store");
        let segments = call.get("segments")?;
        let candidates = call.get("candidates")?;
        let shown = earlier(&store, &segments, call.get("before")?, candidates).await;
        shown.map(|shown| json!(shown))
    }),
    function!("gateway.session_stored_reads:_call_context", |call| {
        let store = Live::argument(&call, "store");
        let page: Vec<Row> = call.get("page")?;
        call_context(&store, &page, &call.get("segments")?).await
    }),
];

const EARLIER: &str = "gateway.session_stored_reads:_window.<locals>.<lambda>";

/// The most bytes of one page as JSON. A client takes 8 MiB at once.
const PAGE_BYTES: usize = 2 * 1024 * 1024;

/// The messages that come before a page.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Before {
    /// The rows of these messages in all parts of the chat.
    Rows(Vec<i64>),
    /// The messages before this place in the newest part. `None` is an empty page.
    Place(Option<i64>),
}

/// The summaries among the candidates that a message before the page has already.
async fn earlier(
    store: &Live<'_>,
    segments: &Value,
    before: Before,
    candidates: Vec<Row>,
) -> Step<Set<handoffs::Occurrence>> {
    let rows = match before {
        Before::Rows(ids) => {
            let stored = handoffs::stored(store, &ids, segments).await?;
            stored.into_iter().flat_map(|(_, rows)| rows).collect()
        }
        Before::Place(None) => Vec::new(),
        Before::Place(Some(start)) => {
            let find = "messages.transcript_handoffs_shown_before";
            let segment = segments.get(0);
            let wanted = handoffs::wanted(&candidates);
            let rows = store.part_of(find, (segment, start, wanted)).await?;
            handoffs::wire_rows(&rows).await?
        }
    };
    handoffs::shown(store, rows).await
}

/// The part of the chat that a page looks at.
struct Part<'a> {
    store: Live<'a>,
    target: Value,
    is_latest: bool,
    after: Option<Key>,
    count: usize,
}

impl Part<'_> {
    /// `(messages, places, whether more follow, the last place, the parts of the chat, the summaries before)`.
    async fn window(&self, parts: Value, whole: Option<bool>) -> Step<Value> {
        let whole = if let Some(whole) = whole {
            whole
        } else {
            let whole = "gateway.session_stored_reads:_whole_lineage";
            let args = (&self.store, &self.target, &parts);
            self.store.function(whole, args).await?
        };
        let ((rows, keys, has_more, edge, before), segments) = if whole {
            (self.of_all(&parts).await?, parts)
        } else {
            (self.of_newest().await?, json!([self.target]))
        };
        let known = json!({"store": self.store, "segments": segments, "before": before});
        let earlier = self.store.callback(EARLIER, known, &["candidates"]);
        let items = (rows, keys, has_more, edge, segments, earlier.await?);
        Ok(json!(Tuple { items }))
    }

    /// From all parts of the chat. A message counts once, also when a later part has it again.
    async fn of_all(&self, parts: &Value) -> Step<Window<'_>> {
        let read = "messages.display_generations";
        let all = self.store.part_of(read, (&self.target, parts)).await?;
        let field = async |name: &str| {
            let field = self.store.other("operator:attrgetter");
            field.part_of("", [name]).await
        };
        let ids = each(&field("durable_id").await?, &all).await?;
        let durable: Vec<i64> = ids.field("").await?;
        let place = |is_at: &dyn Fn(i64) -> bool| durable.iter().position(|id| is_at(*id));
        let exact = self.after.and_then(|key| place(&|id| id == key.durable));
        let includes = self.after.is_some_and(|key| key.sent.is_some());
        let (start, end) = match (self.after, self.is_latest) {
            (None, false) => (0, self.count),
            (None, true) => (durable.len().saturating_sub(self.count), durable.len()),
            (Some(key), false) => {
                let next = place(&|id| id > key.durable).unwrap_or(durable.len());
                let start = exact.map_or(next, |exact| exact + usize::from(!includes));
                (start, start + self.count)
            }
            (Some(key), true) => {
                let next = place(&|id| id >= key.durable).unwrap_or(durable.len());
                let end = exact.map_or(next, |exact| exact + usize::from(includes));
                (end.saturating_sub(self.count), end)
            }
        };
        let has_more = if self.is_latest {
            start > 0
        } else {
            end < durable.len()
        };
        let end = end.min(durable.len());
        let keys = durable.get(start..end).unwrap_or_default().iter();
        let keys: Vec<_> = keys.map(|id| Tuple { items: [*id; 2] }).collect();
        let edge = if self.is_latest {
            keys.first()
        } else {
            keys.last()
        };
        let slice = async |start: usize, end: usize| {
            let slice = self.store.made_by("builtins:slice", (start, end));
            all.part_of("__getitem__", [slice.await?]).await
        };
        let rows: Vec<Value> = each(&field("message.row_id").await?, slice(0, start).await?)
            .await?
            .field("")
            .await?;
        let before = rows.iter().filter_map(Value::as_i64).filter(|id| *id != 0);
        Ok((
            messages(&slice(start, end).await?).await?,
            json!(keys),
            has_more,
            json!(edge),
            Before::Rows(before.collect()),
        ))
    }

    /// From the newest part of the chat. The database reads only the rows of the page.
    async fn of_newest(&self) -> Step<Window<'_>> {
        let after = self.after.map(|key| Tuple {
            items: [key.position, key.durable],
        });
        let named = json!({
            "latest": self.is_latest, "after": after, "count": self.count,
            "inclusive": self.after.is_some_and(|key| key.sent.is_some()),
        });
        let read = "messages.transcript_segment_page";
        let page = self
            .store
            .part_of_named(read, [&self.target], named)
            .await?;
        let all = page.part("messages").await?;
        let place = page.other("operator:attrgetter");
        let place = place.part_of("", ["position", "durable_id"]).await?;
        Ok((
            messages(&all).await?,
            json!(each(&place, &all).await?),
            page.field("full").await?,
            page.field("edge").await?,
            Before::Place(page.field("start").await?),
        ))
    }
}

/// `(messages, places, whether more follow, the last place, what is before)`. The messages stay in Python.
type Window<'a> = (Live<'a>, Value, bool, Value, Before);

async fn messages<'a>(paged: &Live<'a>) -> Step<Live<'a>> {
    let message = paged.other("operator:attrgetter");
    let message = message.part_of("", ["message"]).await?;
    let as_message = paged.other("operator:methodcaller");
    let as_message = as_message.part_of("", ["as_openai_message"]).await?;
    each(&as_message, each(&message, paged).await?).await
}

/// A line of a page, in the order of the chat: a summary before the message (`slot` is its number), or the message
/// itself, which has the last slot.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    row: usize,
    slot: usize,
}

/// What a page can show.
struct Table {
    rows: Vec<Row>,
    keys: Vec<Key>,
    summaries: Vec<Vec<Row>>,
    segments: Value,
    /// In the order in which the client reads.
    items: Vec<Item>,
}

impl Table {
    /// Puts the lines in the order in which the client reads. The lines of a message that the client has already are
    /// not there.
    fn sort(&mut self, order: Order, after: Option<Key>) {
        let is_latest = order == Order::Latest;
        let mut groups: Vec<Vec<Item>> = Vec::with_capacity(self.rows.len());
        for (row, summaries) in self.summaries.iter().enumerate() {
            let items = (0..=summaries.len()).map(|slot| Item { row, slot });
            groups.push(if is_latest {
                items.rev().collect()
            } else {
                items.collect()
            });
        }
        if is_latest {
            groups.reverse();
        }
        if let Some(Key {
            durable,
            sent: Some(sent),
            ..
        }) = after
            && let Some(group) = groups.first_mut()
            && self.keys[group[0].row].durable == durable
        {
            let sent = usize::try_from(sent).unwrap_or(usize::MAX);
            let had = if is_latest {
                group.len().saturating_sub(sent)
            } else {
                sent.min(group.len())
            };
            group.drain(..had);
        }
        self.items = groups.into_iter().flatten().collect();
    }

    fn summary(&self, item: Item) -> Option<&Row> {
        self.summaries[item.row].get(item.slot)
    }

    /// Whether the line is the result of a tool. It must stay on the page of the call.
    fn is_result(&self, index: usize) -> bool {
        let item = self.items[index];
        let role = self.rows[item.row].get("role");
        self.summary(item).is_none() && role.is_some_and(|role| role == "tool")
    }

    /// The number of lines for this page: not more than the limit, and the results of the last call too.
    fn take(&self, order: Order, limit: usize) -> usize {
        let mut taken = limit.min(self.items.len());
        while taken < self.items.len() && self.is_result(edge(order, taken)) {
            taken += 1;
        }
        taken
    }

    /// Half of a page that is too large. A call and its results stay together, if that is possible.
    fn half(&self, order: Order, taken: usize) -> usize {
        let mut kept = (taken / 2).max(1);
        while kept > 1 && self.is_result(edge(order, kept)) {
            kept -= 1;
        }
        kept
    }

    /// The place after this line. From the newest message back, it has the number of the older lines that remain. An
    /// older line keeps that number when the chat gets another summary.
    fn place(&self, order: Order, item: Item) -> Key {
        let last = self.summaries[item.row].len();
        let sent = match order {
            Order::Latest => (item.slot > 0).then_some(item.slot),
            Order::Oldest => (item.slot < last).then_some(item.slot + 1),
        };
        Key {
            sent: sent.and_then(|sent| i64::try_from(sent).ok()),
            ..self.keys[item.row]
        }
    }
}

/// The line next to the far end of a page with this number of lines. It decides whether the page can end there.
fn edge(order: Order, taken: usize) -> usize {
    match order {
        Order::Latest => taken - 1,
        Order::Oldest => taken,
    }
}

/// What a page needs.
struct Look<'a> {
    store: Live<'a>,
    target: Value,
    parts: Value,
    home: Value,
    has_images: Value,
    order: Order,
    limit: usize,
    whole: Option<bool>,
}

impl Look<'_> {
    /// `(lines, the place of the next page, the newest row of the page)`. An empty page is the end of the chat, so
    /// it goes on when no message of a part is for the eyes of a person.
    async fn page(mut self, mut after: Option<Key>) -> Step<Value> {
        let more = self.store.other("gateway.session_stored_reads:_TOOL_RUN");
        let count = self.limit + more.field::<usize>("").await?;
        if !is_true(&self.parts) {
            let find = "lineage.resume_lineage_ids";
            self.parts = self.store.call(find, [&self.target]).await?;
        }
        let is_latest = self.order == Order::Latest;
        let mut through = 0;
        loop {
            let window = "gateway.session_stored_reads:_window";
            let args = (
                &self.store,
                &self.target,
                is_latest,
                after,
                count,
                &self.parts,
                self.whole,
            );
            let window = self.store.other(window).part_of("", args).await?;
            let earlier = window.part_of("__getitem__", [5]).await?;
            let has_more: bool = window.value(2).await?;
            let last: Option<Key> = window.value(3).await?;
            let mut table = Table {
                rows: window.value(0).await?,
                keys: window.value(1).await?,
                summaries: Vec::new(),
                segments: window.value(4).await?,
                items: Vec::new(),
            };
            let (rows, segments) = (&table.rows, &table.segments);
            table.summaries = handoffs::of_page(&self.store, rows, segments, &earlier).await?;
            table.sort(self.order, after);
            let (lines, taken) = self.fit(&table).await?;
            for item in &table.items[..taken] {
                let id = table.rows[item.row].get("_row_id").and_then(Value::as_i64);
                through = through.max(id.unwrap_or_default());
            }
            let (next, has_more) = match table.items.get(taken) {
                Some(_) => {
                    let item = table.items[taken - 1];
                    (Some(table.place(self.order, item)), true)
                }
                None if is_latest => (last.filter(|_| has_more), has_more),
                None => (last.or(after), has_more),
            };
            if !lines.is_empty() || !has_more {
                let items = (lines, next, through);
                return Ok(json!(Tuple { items }));
            }
            after = next;
        }
    }

    /// The lines for the client and their number on the table. A page that is too large gets shorter. One line that is
    /// too large loses a part of its text.
    async fn fit(&self, table: &Table) -> Step<(Vec<Row>, usize)> {
        let mut taken = table.take(self.order, self.limit);
        loop {
            let lines = self.lines(table, taken).await?;
            if size(&lines) <= PAGE_BYTES {
                return Ok((lines, taken));
            }
            if taken <= 1 {
                let most = PAGE_BYTES / lines.len().max(1) - 2;
                let lines = lines.iter().map(|line| shorter(line, most));
                return Ok((lines.collect(), taken));
            }
            taken = table.half(self.order, taken);
        }
    }

    /// The first lines of the table in the form for a person, in the order of the chat.
    async fn lines(&self, table: &Table, taken: usize) -> Step<Vec<Row>> {
        let mut items = table.items[..taken].to_vec();
        items.sort_unstable();
        let mut summaries = Vec::new();
        let mut shown = Vec::new();
        let mut rows = Vec::with_capacity(items.len());
        for item in items {
            if let Some(summary) = table.summary(item) {
                rows.push(handoffs::mark(summaries.len()));
                summaries.push(summary);
            } else {
                let row = &table.rows[item.row];
                rows.push(json!(row));
                shown.push(row);
            }
        }
        let mut all = call_context(&self.store, &shown, &table.segments).await?;
        all.append(&mut rows);
        let project = "gateway.session_controls:display_projection";
        let project = self.store.other(project);
        let named = json!({"image_urls": self.has_images});
        let lines: Vec<Row> = project.call_named("", (all, &self.home), named).await?;
        let line = |mut line: Row| {
            let summary = handoffs::marked(&line).and_then(|index| summaries.get(index));
            if let Some(summary) = summary {
                return Row::clone(summary);
            }
            line.insert("row_kind".to_owned(), "message".into());
            line
        };
        Ok(lines.into_iter().map(line).collect())
    }
}

/// The length as JSON.
fn size(value: &impl Serialize) -> usize {
    json_dumps(value).map_or(0, |text| text.len())
}

/// The line with only its first part of the text.
fn shorter(line: &Row, most: usize) -> Row {
    const KEPT: [&str; 8] = [
        "row_kind",
        "role",
        "timestamp",
        "row_id",
        "display_kind",
        "name",
        "tool_call_id",
        "compacted_messages",
    ];
    let get = |name: &&str| line.get(*name).filter(|value| !value.is_null());
    let text = |name: &&str| get(name).and_then(Value::as_str);
    let text = ["text", "content"].iter().find_map(text);
    let text = text.unwrap_or_default();
    let kept = KEPT.iter();
    let kept = kept.filter_map(|name| Some(((*name).to_owned(), get(name)?.clone())));
    let mut short: Row = kept.collect();
    short.insert("truncated".to_owned(), true.into());
    let mut letters = text.chars().count();
    loop {
        let text: String = text.chars().take(letters).collect();
        short.insert("text".to_owned(), text.into());
        if letters == 0 || size(&short) <= most {
            return short;
        }
        letters /= 2;
    }
}

/// A result of a tool whose call is on an earlier page.
struct Lost {
    id: Value,
    row: i64,
    call_id: Value,
    /// The names that the call can have.
    names: Vec<Value>,
}

/// The calls of the results whose call is on an earlier page, in one empty message. With it, a result shows the name
/// of its tool.
async fn call_context(
    store: &Live<'_>,
    page: &[impl Borrow<Row>],
    segments: &Value,
) -> Step<Vec<Value>> {
    let mut seen: Vec<&Value> = Vec::new();
    let mut lost: Vec<Lost> = Vec::new();
    for row in page {
        let row = row.borrow();
        let role = row.get("role").and_then(Value::as_str);
        if role == Some("assistant") {
            let calls = row.get("tool_calls").and_then(members);
            seen.extend(
                calls
                    .into_iter()
                    .flatten()
                    .filter_map(|call| call.get("id")),
            );
        } else if role == Some("tool") && has(row, "tool_call_id") {
            let id = &row["tool_call_id"];
            if seen.contains(&id) || lost.iter().any(|lost| lost.id == *id) {
                continue;
            }
            let names = "session_rules.turns:tool_result_id_variants";
            let names: Value = store.function(names, [id]).await?;
            lost.push(Lost {
                id: id.clone(),
                row: row.get("_row_id").and_then(Value::as_i64).unwrap_or(0),
                call_id: row.get("_tool_call_uid").cloned().unwrap_or_default(),
                names: members(&names).cloned().unwrap_or_default(),
            });
        }
    }
    let Some(before) = lost.iter().map(|lost| lost.row).max() else {
        return Ok(Vec::new());
    };
    let find = "messages.transcript_tool_calls_before";
    let found: Value = store.call(find, (segments, before)).await?;
    let mut calls: Vec<Option<Value>> = vec![None; lost.len()];
    // The nearest message comes first.
    for stored in members(&found).into_iter().flatten() {
        let Some([listed, ids]) = members(stored).and_then(|parts| parts.first_chunk()) else {
            continue;
        };
        let Some((listed, ids)) = load_calls(store, listed, ids).await? else {
            continue;
        };
        let of = "session_rules.turns:ordered_tool_call_uids";
        let ids: Vec<Value> = store.function(of, (&listed, ids)).await?;
        let names = store.other("session_rules.turns:tool_call_id_variants");
        let names: Vec<Value> = each(&names, &listed).await?.field("").await?;
        for (lost, call) in lost
            .iter()
            .zip(&mut calls)
            .filter(|(_, call)| call.is_none())
        {
            let is_same = |names: &Value| {
                let names = members(names).into_iter().flatten();
                names.into_iter().any(|name| lost.names.contains(name))
            };
            let mut matches = (0..listed.len()).filter(|index| is_same(&names[*index]));
            let index = if is_true(&lost.call_id) {
                matches.find(|index| ids[*index] == lost.call_id)
            } else {
                matches.next_back()
            };
            *call = index.map(|index| listed[index].clone());
        }
    }
    let calls: Vec<Value> = calls.into_iter().flatten().collect();
    if calls.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![
        json!({"role": "assistant", "content": "", "tool_calls": calls}),
    ])
}

/// The calls of a message as the database has them, and their ids. `None` means that they are broken.
async fn load_calls(
    any: &Live<'_>,
    calls: &Value,
    ids: &Value,
) -> Step<Option<(Vec<Value>, Value)>> {
    let load = async |text: &Value| {
        let Some(text) = text.as_str() else {
            return Ok(None);
        };
        match parse(text) {
            Ok(value) => Ok(Some(Plain(value).into())),
            Err(NoValue::Broken) => Ok(None),
            Err(NoValue::OnlyPython) => any.function("json:loads", [text]).await.map(Some),
        }
    };
    let Some(calls) = load(calls).await? else {
        return Ok(None);
    };
    let ids = if is_true(ids) {
        load(ids).await?
    } else {
        Some(json!({}))
    };
    let mut calls = match calls {
        Value::Array(calls) => calls,
        _ => Vec::new(),
    };
    calls.retain(Value::is_object);
    Ok(ids.map(|ids| (calls, ids)))
}
