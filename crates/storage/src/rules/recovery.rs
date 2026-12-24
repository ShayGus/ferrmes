//! `session_rules.recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.recovery:partial_batch_results`
fn partial_batch_results(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let calls = locals.take("calls");
        let answered = locals.take("answered");
        let db_persisted_marker = world
            .look_up("session_rules.turns:_DB_PERSISTED_MARKER")
            .await?;
        let tc_field = world.look_up("session_rules.turns:_tc_field").await?;
        let coalesce_tool_call_id = world
            .look_up("session_rules.turns:coalesce_tool_call_id")
            .await?;
        let tool_call_id_variants = world
            .look_up("session_rules.turns:tool_call_id_variants")
            .await?;
        let owners = call(
            world,
            "session_rules.recovery:Counter",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &calls).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let call_2 = thing_3;
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .call(
                                &tool_call_id_variants,
                                "__call__",
                                Args::new([call_2.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let key_2 = thing_5;
                        all_1.push(key_2.clone());
                    }
                }
                all_1
            })]),
        )
        .await?;
        let mut each_6 = Each::of(world, &calls).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let call_ = thing_7;
            let key = world
                .call(
                    &coalesce_tool_call_id,
                    "__call__",
                    Args::new([call_.clone()]),
                )
                .await?;
            let variants = world
                .call(
                    &tool_call_id_variants,
                    "__call__",
                    Args::new([call_.clone()]),
                )
                .await?;
            if !world.is_true(&key).await?
                || world
                    .is_true(&op(world, Op::And, &variants, &answered).await?)
                    .await?
                || {
                    let mut found_8 = false;
                    let mut each_10 = Each::of(world, &variants).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let v = thing_11;
                        if !equal(world, &item(world, &owners, &v).await?, &Val::Int(1)).await? {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                }
            {
                continue;
            }
            let name = world
                .call(
                    &tc_field,
                    "__call__",
                    Args::new([
                        world
                            .call(
                                &tc_field,
                                "__call__",
                                Args::new([call_.clone(), text("function")]),
                            )
                            .await?,
                        text("name"),
                    ]),
                )
                .await?;
            if world
                .is_instance(&name, &world.name("builtins:str")?)
                .await?
                && world.is_true(&name).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "session_rules.recovery:tool_may_have_side_effect",
                            Args::new([name.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                locals
                    .give({
                        let new_12 = NewDict::default();
                        new_12.put(text("role"), text("tool"));
                        new_12.put(text("tool_call_id"), key.clone());
                        new_12.put(
                            text("content"),
                            item(
                                world,
                                &world
                                    .look_up("session_rules.recovery:DANGLING_NOTICES")
                                    .await?,
                                &Val::Int(0),
                            )
                            .await?,
                        );
                        new_12.put(text("effect_disposition"), text("unknown"));
                        new_12.put(db_persisted_marker.clone(), Val::Bool(true));
                        new_12.put(text("_projected_orphan"), Val::Bool(true));
                        new_12.done()
                    })
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "session_rules.recovery:partial_batch_results",
    partial_batch_results
)];
