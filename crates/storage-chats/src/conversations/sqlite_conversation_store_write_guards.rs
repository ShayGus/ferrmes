//! `persistence.sqlite.conversation._store.write_guards` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.write_guards:_guarded_ids`
fn guarded_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let ids = locals.take("ids");
        set(world, { let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &ids).await?;
while let Some(thing_3) = each_2.next(world).await? {
let sid = thing_3;
if !(world.is_true(&call(world, "persistence.sqlite.conversation._store.write_guards:_write_guards_reject", Args::new([holder.clone(), conn.clone(), sid.clone()]).with("allow_closed_compression_parent", Val::Bool(true))).await?).await?) { continue; }
all_1.push(sid.clone());
}
all_1 }).await
    })
}

/// `persistence.sqlite.conversation._store.write_guards:_write_guards_reject`
fn write_guards_reject(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let sid = locals.take("sid");
        let kwargs = locals.take("kwargs");
        let sessioncompressioninprogresserror = world
            .look_up("persistence.sqlite._state.errors:SessionCompressionInProgressError")
            .await?;
        let sessionturnleaselosterror = world
            .look_up("persistence.sqlite._state.errors:SessionTurnLeaseLostError")
            .await?;
        let mut done_1 = block(async {
call(world, "persistence.sqlite.conversation._store.write_guards:_check_transcript_write_guards", Args::new([holder.clone(), conn.clone(), sid.clone()]).with("compression_lock_holder", Val::None).with("turn_lease_holder", Val::None).with("reject_active_turn_lease", Val::Bool(true)).with("reject_active_compression_lock", Val::Bool(true)).all_named(&kwargs, world).await?).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    sessioncompressioninprogresserror.clone(),
                    sessionturnleaselosterror.clone(),
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.write_guards:_guarded_ids",
        guarded_ids
    ),
    code!(
        "persistence.sqlite.conversation._store.write_guards:_write_guards_reject",
        write_guards_reject
    ),
];
