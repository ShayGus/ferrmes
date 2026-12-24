//! `persistence.sqlite.authority._runtime_retirement` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority._runtime_retirement:retired_session`
fn retired_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let retired_in = world
            .look_up("persistence.sqlite.conversation._store.retirement:retired_in")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            return Ok(Flow::Return(
                world
                    .call(
                        &retired_in,
                        "__call__",
                        Args::new([conn.clone(), session_id.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_retirement:first_generation`
fn first_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let derive = locals.take("derive");
        let pinned = locals.take("pinned");
        let start = locals.take("start");
        let retired_in = world
            .look_up("persistence.sqlite.conversation._store.retirement:retired_in")
            .await?;
        let mut generation = start.clone();
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
loop {
let sid = world.call(&derive, "__call__", Args::new([generation.clone()])).await?;
if world.is_true(&world.call(&retired_in, "__call__", Args::new([conn.clone(), sid.clone()])).await?).await? {
if !pinned.is_none() && (!world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM state_meta WHERE key=?"), Val::tuple([call(world, "persistence.sqlite.authority._runtime_retirement:identity_key", Args::new([item(world, &pinned, &Val::Int(0)).await?, sid.clone(), item(world, &pinned, &Val::Int(1)).await?])).await?])])).await?, "fetchone", Args::default()).await?.is_none()) {
return Ok(Flow::Return(Val::tuple([generation.clone(), sid.clone(), Val::None])));
}
}
else {
return Ok(Flow::Return(Val::tuple([generation.clone(), sid.clone(), world.call(&world.call(&conn, "execute", Args::new([text("SELECT title, source, archived FROM sessions WHERE id=?"), Val::tuple([sid.clone()])])).await?, "fetchone", Args::default()).await?])));
}
generation = change(world, Op::Add, &generation, &Val::Int(1)).await?;
}
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_retirement:keep_passed_fences`
fn keep_passed_fences(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let derive = locals.take("derive");
        let session_id = locals.take("session_id");
        let retired_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
            .await?;
        let mut generation = Val::Int(0);
        let mut sid = Val::None;
        while !equal(
            world,
            &{
                sid = world
                    .call(&derive, "__call__", Args::new([generation.clone()]))
                    .await?;
                sid.clone()
            },
            &session_id,
        )
        .await?
        {
            if !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM state_meta WHERE key=?"),
                                        Val::tuple([
                                            op(world, Op::Add, &retired_prefix, &sid).await?
                                        ]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Val::Bool(false));
            }
            world.call(&conn, "execute", Args::new([text("UPDATE state_meta SET value=json_remove(value, '$.expires') WHERE key=? AND json_valid(value)"), Val::tuple([op(world, Op::Add, &retired_prefix, &sid).await?])])).await?;
            generation = change(world, Op::Add, &generation, &Val::Int(1)).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `persistence.sqlite.authority._runtime_retirement:has_mutation_receipt`
fn has_mutation_receipt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([principal_id.clone(), session_id.clone(), request_id.clone()]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.sqlite.authority._runtime_retirement:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "persistence.sqlite.authority._runtime_retirement:mutation_receipt_key",
                Args::new([principal_id.clone(), session_id.clone(), request_id.clone()])
                    .with("operation", text("model"))
                    .with("payload", NewDict::default().done())
                    .with("expected_revision", Val::Int(0)),
            )
            .await?,
        )
        .await?;
        let key = part_3;
        let _digest = part_4;
        let scope_5 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let conn = entered_7;
            return Ok(Flow::Return(Val::Bool(
                !world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    text("SELECT 1 FROM state_meta WHERE key=?"),
                                    Val::tuple([key.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?
                    .is_none(),
            )));
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority._runtime_retirement:delete_in_transaction`
fn delete_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let payload = locals.take("payload");
        let media_root = locals.take("media_root");
        let owner = locals.take("owner");
        let require_idle = world
            .look_up("persistence.sqlite.authority._runtime_guards:require_idle")
            .await?;
        let delete_targets = world
            .look_up("persistence.sqlite.authority._runtime_guards:delete_targets")
            .await?;
        let delete_unreferenced_system_prompts = world
            .look_up(
                "persistence.sqlite.conversation._store.core:_delete_unreferenced_system_prompts",
            )
            .await?;
        let bump_conversation_generation = world
            .look_up(
                "persistence.sqlite.conversation._store.messages:_bump_conversation_generation",
            )
            .await?;
        let retire_sessions = world
            .look_up("persistence.sqlite.conversation._store.retirement:retire_sessions")
            .await?;
        let targets = world
            .call(
                &delete_targets,
                "__call__",
                Args::new([conn.clone(), session_id.clone(), owner.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&payload, "get", Args::new([text("keep_pinned")]))
                    .await?,
            )
            .await?
        {
            if !world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sessions WHERE COALESCE(pinned, 0) = 1 AND id IN (SELECT value FROM json_each(?))"), Val::tuple([call(world, "json:dumps", Args::new([targets.clone()])).await?])])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.authority._runtime_retirement:AuthorityRefusal", Args::new([text("session_pinned")]).with("field", text("session_id")).with("detail", text("the delete would remove a pinned chat"))).await?).await);
}
        }
        world
            .call(
                &require_idle,
                "__call__",
                Args::new([holder.clone(), conn.clone(), targets.clone()]),
            )
            .await?;
        world
            .call(
                &retire_sessions,
                "__call__",
                Args::new([conn.clone(), targets.clone()]).with("media_root", media_root.clone()),
            )
            .await?;
        let mut each_1 = Each::of(world, &targets).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let sid = thing_2;
            world
                .call(
                    &bump_conversation_generation,
                    "__call__",
                    Args::new([
                        holder.clone(),
                        conn.clone(),
                        sid.clone(),
                        text("session_reset"),
                    ]),
                )
                .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE sessions SET parent_session_id=NULL, runtime_revision=runtime_revision+1 WHERE parent_session_id=?"), Val::tuple([sid.clone()])])).await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM messages WHERE session_id=?"),
                        Val::tuple([sid.clone()]),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &conn,
                "executemany",
                Args::new([
                    text("DELETE FROM sessions WHERE id=?"),
                    list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &targets).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let sid_2 = thing_5;
                            all_3.push(Val::tuple([sid_2.clone()]));
                        }
                        all_3
                    }),
                ]),
            )
            .await?;
        world
            .call(
                &delete_unreferenced_system_prompts,
                "__call__",
                Args::new([conn.clone()]),
            )
            .await?;
        Ok(Val::tuple([
            call(world, "builtins:set", Args::default()).await?,
            {
                let new_6 = NewDict::default();
                new_6.put(text("deleted_ids"), targets.clone());
                new_6.done()
            },
        ]))
    })
}

/// `persistence.sqlite.authority._runtime_retirement:expiring_retirements`
fn expiring_retirements(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_ids = locals.take("session_ids");
        let retired_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
            .await?;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
return Ok(Flow::Return(set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&conn, "execute", Args::new([text("SELECT key FROM state_meta WHERE key IN (SELECT ? || value FROM json_each(?)) AND json_valid(value) AND json_extract(value, '$.expires')"), Val::tuple([retired_prefix.clone(), call(world, "json:dumps", Args::new([call(world, "builtins:list", Args::new([session_ids.clone()])).await?])).await?])])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7] = unpack(world, &thing_6).await?;
let key = part_7;
all_4.push(item(world, &key, &slice(world, call(world, "builtins:len", Args::new([retired_prefix.clone()])).await?, Val::None, Val::None).await?).await?);
}
all_4 }).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority._runtime_retirement:retired_session",
        retired_session
    ),
    code!(
        "persistence.sqlite.authority._runtime_retirement:first_generation",
        first_generation
    ),
    code!(
        "persistence.sqlite.authority._runtime_retirement:keep_passed_fences",
        keep_passed_fences
    ),
    code!(
        "persistence.sqlite.authority._runtime_retirement:has_mutation_receipt",
        has_mutation_receipt
    ),
    code!(
        "persistence.sqlite.authority._runtime_retirement:delete_in_transaction",
        delete_in_transaction
    ),
    code!(
        "persistence.sqlite.authority._runtime_retirement:expiring_retirements",
        expiring_retirements
    ),
];
