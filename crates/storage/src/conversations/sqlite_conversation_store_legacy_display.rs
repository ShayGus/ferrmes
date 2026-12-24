//! `persistence.sqlite.conversation._store.legacy_display` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.legacy_display:legacy_display_page_with_cursor`
fn legacy_display_page_with_cursor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.shared("session_id");
        let active_clause = locals.shared("active_clause");
        let limit = locals.take("limit");
        let offset = locals.take("offset");
        let latest = locals.take("latest");
        let before_cursor = locals.take("before_cursor");
        let tool_preview_chars = locals.take("tool_preview_chars");
        let extra_whole_tool_names = locals.take("extra_whole_tool_names");
        let display_dedupe_key = world
            .look_up("persistence.sqlite.conversation._store.messages:_display_dedupe_key")
            .await?;
        let display_identity = world
            .look_up("persistence.sqlite.conversation._store.messages:_display_identity")
            .await?;
        let is_model_only_row = world
            .look_up("persistence.sqlite.conversation._store.messages:_is_model_only_row")
            .await?;
        if equal(world, &limit, &Val::Int(0)).await? {
            return Ok(Val::tuple([list(vec![]), Val::Bool(false), Val::None]));
        }
        let representatives = NewDict::default().done();
        let first_seen = NewDict::default().done();
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = Shared::of(entered_3);
world.call(&conn.get(), "execute", Args::new([text("BEGIN")])).await?;
let done_4 = block(async {
let has_session_index = Val::Bool(!world.call(&world.call(&conn.get(), "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = ?"), Val::tuple([text("idx_messages_session_id")])])).await?, "fetchone", Args::default()).await?.is_none());
let index_hint = if world.is_true(&has_session_index).await? { text("INDEXED BY idx_messages_session_id") } else { text("NOT INDEXED") };
let mut copies = if equal(world, &active_clause.get(), &world.look_up("persistence.sqlite.conversation._store.legacy_display:_DISPLAY_ACTIVE_CLAUSE").await?).await? { call(world, "persistence.sqlite.conversation._store.legacy_display:legacy_copy_filter", Args::new([conn.get()])).await? } else { text("") };
let mut extra = text("");
if world.is_true(&copies).await? {
extra = text("message_uid, compacted, _compressed_summary, ");
copies = change(world, Op::Add, &copies, &call(world, "persistence.sqlite.conversation._store.legacy_display:uid_admit_sql", Args::new([conn.get(), text("messages")]).with("indexed", Val::Bool(false))).await?).await?;
}
let rows = world.call(&conn.get(), "execute", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("SELECT id, role, content, timestamp, tool_call_id, tool_calls, tool_name, active, api_content, ");
shown_5 += &shown(world, &extra, ' ', "").await?;
shown_5.push_str("display_kind, display_metadata FROM messages ");
shown_5 += &shown(world, &index_hint, ' ', "").await?;
shown_5.push_str(" WHERE session_id = ?");
shown_5 += &shown(world, &active_clause.get(), ' ', "").await?;
shown_5 += &shown(world, &copies, ' ', "").await?;
shown_5.push_str(" ORDER BY id ASC");
Val::from(shown_5) }, Val::tuple([session_id.get()])])).await?;
let mut each_6 = Each::of(world, &rows).await?;
while let Some(thing_7) = each_6.next(world).await? {
let row = thing_7;
if world.is_true(&world.call(&is_model_only_row, "__call__", Args::new([holder.clone(), row.clone()])).await?).await? {
continue;
}
let identity = world.call(&display_identity, "__call__", Args::new([if world.is_true(&extra).await? && (!(world.is_true(&item(world, &row, &text("message_uid")).await?).await?) || world.is_true(&call(world, "persistence.sqlite.conversation._store.legacy_display:is_occurrence", Args::new([row.clone()])).await?).await?) { Val::tuple([text("slot"), item(world, &row, &text("id")).await?]) } else { world.call(&display_dedupe_key, "__call__", Args::new([holder.clone(), row.clone()])).await? }])).await?;
world.call(&first_seen, "setdefault", Args::new([identity.clone(), call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?])).await?;
let current = world.call(&representatives, "get", Args::new([identity.clone()])).await?;
let candidate = Val::tuple([item(world, &row, &text("active")).await?, call(world, "builtins:int", Args::new([item(world, &row, &text("id")).await?])).await?]);
if current.is_none() || (ordered(world, &candidate, &current, std::cmp::Ordering::is_gt).await?) {
put_item(world, &representatives, &identity, candidate.clone()).await?;
}
}
world.call(&rows, "close", Args::default()).await?;
let ordered_ = list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &representatives).await?;
while let Some(thing_10) = each_9.next(world).await? {
let ident = thing_10;
all_8.push(Val::tuple([item(world, &first_seen, &ident).await?, item(world, &item(world, &representatives, &ident).await?, &Val::Int(1)).await?]));
}
all_8 });
let mut page_entries = Val::None;
let mut has_more = Val::None;
if !before_cursor.is_none() {
let [part_11, part_12] = unpack(world, &before_cursor).await?;
let pos = part_11;
let durable = part_12;
let exact = { let mut found_13 = None;
let mut each_15 = Each::of(world, &call(world, "builtins:enumerate", Args::new([ordered_.clone()])).await?).await?;
'search_14: while let Some(thing_16) = each_15.next(world).await? {
let [part_17, part_18] = unpack(world, &thing_16).await?;
let i = part_17;
let [part_19, part_20] = unpack(world, &part_18).await?;
let fid = part_19;
let rep = part_20;
if !((equal(world, &fid, &durable).await?) || (equal(world, &rep, &durable).await?)) { continue; }
found_13 = Some(i.clone());
break 'search_14;
}
match found_13 { Some(found_13) => found_13, None => Val::None } };
let end = if !exact.is_none() { exact.clone() } else { { let mut found_21 = None;
let mut each_23 = Each::of(world, &call(world, "builtins:enumerate", Args::new([ordered_.clone()])).await?).await?;
'search_22: while let Some(thing_24) = each_23.next(world).await? {
let [part_25, part_26] = unpack(world, &thing_24).await?;
let i = part_25;
let [part_27, part_28] = unpack(world, &part_26).await?;
let fid = part_27;
let _rep = part_28;
if !(ordered(world, &fid, &pos, std::cmp::Ordering::is_ge).await?) { continue; }
found_21 = Some(i.clone());
break 'search_22;
}
match found_21 { Some(found_21) => found_21, None => call(world, "builtins:len", Args::new([ordered_.clone()])).await? } } };
let start = if limit.is_none() { Val::Int(0) } else { call(world, "builtins:max", Args::new([Val::Int(0), op(world, Op::Sub, &end, &limit).await?])).await? };
page_entries = item(world, &ordered_, &slice(world, start.clone(), end.clone(), Val::None).await?).await?;
has_more = Val::Bool(ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
} else if (!limit.is_none() && (ordered(world, &limit, &Val::Int(0), std::cmp::Ordering::is_lt).await?)) || (ordered(world, &offset, &Val::Int(0), std::cmp::Ordering::is_lt).await?) {
page_entries = if world.is_true(&latest).await? { item(world, &item(world, &item(world, &item(world, &ordered_, &slice(world, Val::None, Val::None, Val::Int(-1)).await?).await?, &slice(world, offset.clone(), Val::None, Val::None).await?).await?, &slice(world, Val::None, limit.clone(), Val::None).await?).await?, &slice(world, Val::None, Val::None, Val::Int(-1)).await?).await? } else { item(world, &item(world, &ordered_, &slice(world, offset.clone(), Val::None, Val::None).await?).await?, &slice(world, Val::None, limit.clone(), Val::None).await?).await? };
has_more = Val::Bool(false);
} else if world.is_true(&latest).await? {
let end = call(world, "builtins:max", Args::new([Val::Int(0), op(world, Op::Sub, &call(world, "builtins:len", Args::new([ordered_.clone()])).await?, &offset).await?])).await?;
let start = if limit.is_none() { Val::Int(0) } else { call(world, "builtins:max", Args::new([Val::Int(0), op(world, Op::Sub, &end, &limit).await?])).await? };
page_entries = item(world, &ordered_, &slice(world, start.clone(), end.clone(), Val::None).await?).await?;
has_more = Val::Bool(ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
}
else {
page_entries = if limit.is_none() { item(world, &ordered_, &slice(world, offset.clone(), Val::None, Val::None).await?).await? } else { item(world, &ordered_, &slice(world, offset.clone(), op(world, Op::Add, &offset, &limit).await?, Val::None).await?).await? };
has_more = Val::Bool(!limit.is_none() && (ordered(world, &op(world, Op::Add, &offset, &limit).await?, &call(world, "builtins:len", Args::new([ordered_.clone()])).await?, std::cmp::Ordering::is_lt).await?));
}
let selected_ids = list({ let mut all_29 = Vec::new();
let mut each_30 = Each::of(world, &page_entries).await?;
while let Some(thing_31) = each_30.next(world).await? {
let [part_32, part_33] = unpack(world, &thing_31).await?;
let _fid = part_32;
let rep_id = part_33;
all_29.push(rep_id.clone());
}
all_29 });
let cols_sql = Shared::of(Val::None);
let preview_params = Shared::of(Val::None);
if !tool_preview_chars.is_none() {
let [part_34, part_35] = unpack(world, &call(world, "persistence.sqlite.conversation._store.legacy_display:build_tool_preview_select", Args::new([conn.get(), text("messages")]).with("limit", tool_preview_chars.clone()).with("extra_whole_tool_names", extra_whole_tool_names.clone())).await?).await?;
cols_sql.set(part_34);
preview_params.set(part_35);
}
else {
let [part_36, part_37] = unpack(world, &Val::tuple([text("*"), list(vec![])])).await?;
cols_sql.set(part_36);
preview_params.set(part_37);
}
let fetch = world.closure("persistence.sqlite.conversation._store.legacy_display:legacy_display_page_with_cursor.<locals>.fetch", &[], legacy_display_page_with_cursor_fetch, vec![Param { name: "ids", kind: "", default: None }], &[("active_clause", &active_clause), ("cols_sql", &cols_sql), ("conn", &conn), ("preview_params", &preview_params), ("session_id", &session_id)]);
let selected = world.call(&fetch, "__call__", Args::new([selected_ids.clone()])).await?;
let mut result_rows = list({ let mut all_38 = Vec::new();
let mut each_39 = Each::of(world, &selected_ids).await?;
while let Some(thing_40) = each_39.next(world).await? {
let row_id = thing_40;
if !(contains(world, &selected, &row_id).await?) { continue; }
all_38.push(item(world, &selected, &row_id).await?);
}
all_38 });
if world.is_true(&extra).await? {
result_rows = call(world, "persistence.sqlite.conversation._store.legacy_display:resolve_uid_rows", Args::new([conn.get(), session_id.get(), result_rows.clone(), fetch.clone()]).with("indexed", Val::Bool(false))).await?;
}
let cursor_key = if world.is_true(&latest).await? && world.is_true(&has_more).await? && world.is_true(&page_entries).await? { Val::tuple([item(world, &item(world, &page_entries, &Val::Int(0)).await?, &Val::Int(0)).await?, item(world, &item(world, &page_entries, &Val::Int(0)).await?, &Val::Int(0)).await?]) } else { Val::None };
return Ok(Flow::Return(Val::tuple([result_rows.clone(), has_more.clone(), cursor_key.clone()])));
}).await;
block(async {
if world.is_true(&world.get(&conn.get(), "in_transaction").await?).await? {
world.call(&conn.get(), "execute", Args::new([text("ROLLBACK")])).await?;
}
Ok(Flow::Next)
}).await?;
match done_4? {
flow @ Flow::Return(_) => return Ok(flow),
Flow::Next | Flow::Break | Flow::Continue => {}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.legacy_display:legacy_display_page_with_cursor.<locals>.fetch`
fn legacy_display_page_with_cursor_fetch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let active_clause = locals.shared("active_clause");
        let cols_sql = locals.shared("cols_sql");
        let conn = locals.shared("conn");
        let preview_params = locals.shared("preview_params");
        let session_id = locals.shared("session_id");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.legacy_display:_id_chunks",
                    Args::new([ids.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let chunk = thing_3;
                let mut each_4 = Each::of(world, &world.call(&conn.get(), "execute", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("SELECT ");
shown_6 += &shown(world, &cols_sql.get(), ' ', "").await?;
shown_6.push_str(" FROM messages WHERE session_id = ?");
shown_6 += &shown(world, &active_clause.get(), ' ', "").await?;
shown_6.push_str(" AND id IN (");
shown_6 += &shown(world, &call(world, "persistence.sqlite.conversation._store.legacy_display:_placeholders", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_6.push_str(")");
Val::from(shown_6) }, list({ let mut all_7 = Vec::new();
all_7.extend(world.items(&preview_params.get()).await?);
all_7.push(session_id.get());
all_7.extend(world.items(&chunk).await?);
all_7 })])).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let row = thing_5;
                    new_1.put(item(world, &row, &text("id")).await?, row.clone());
                }
            }
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.legacy_display:legacy_display_page_with_cursor",
        legacy_display_page_with_cursor
    ),
    code!(
        "persistence.sqlite.conversation._store.legacy_display:legacy_display_page_with_cursor.<locals>.fetch",
        legacy_display_page_with_cursor_fetch
    ),
];
