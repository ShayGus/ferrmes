//! `agent.pet.constants` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.pet.constants:clamp_scale`
fn clamp_scale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scale = locals.take("scale");
        call(
            world,
            "builtins:max",
            Args::new([
                world.look_up("agent.pet.constants:MIN_SCALE").await?,
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        world.look_up("agent.pet.constants:MAX_SCALE").await?,
                        scale.clone(),
                    ]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.pet.constants:cols_for_scale`
fn cols_for_scale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scale = locals.take("scale");
        call(
            world,
            "builtins:max",
            Args::new([
                world
                    .look_up("agent.pet.constants:UNICODE_MIN_COLS")
                    .await?,
                call(
                    world,
                    "builtins:round",
                    Args::new([op(
                        world,
                        Op::Mul,
                        &world
                            .look_up("agent.pet.constants:BASE_UNICODE_COLS")
                            .await?,
                        &{
                            let first_1 = scale.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                world.look_up("agent.pet.constants:DEFAULT_SCALE").await?
                            }
                        },
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `agent.pet.constants:resolve_cols`
fn resolve_cols(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scale = locals.take("scale");
        let unicode_cols = locals.take("unicode_cols");
        Ok(
            if world.is_true(&unicode_cols).await?
                && (ordered(
                    world,
                    &call(world, "builtins:int", Args::new([unicode_cols.clone()])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                call(world, "builtins:int", Args::new([unicode_cols.clone()])).await?
            } else {
                call(
                    world,
                    "agent.pet.constants:cols_for_scale",
                    Args::new([scale.clone()]),
                )
                .await?
            },
        )
    })
}

/// `agent.pet.constants:state_aliases_for`
fn state_aliases_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let value = if world
            .is_instance(
                &state,
                &world.look_up("agent.pet.constants:PetState").await?,
            )
            .await?
        {
            world.get(&state, "value").await?
        } else {
            call(world, "builtins:str", Args::new([state.clone()])).await?
        };
        Ok({
            let first_1 = world
                .call(
                    &world.look_up("agent.pet.constants:STATE_ALIASES").await?,
                    "get",
                    Args::new([value.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::tuple([value.clone()])
            }
        })
    })
}

/// `agent.pet.constants:state_rows_for_grid`
fn state_rows_for_grid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row_count = locals.take("row_count");
        let mut rows = Val::None;
        let mut done_1 = block(async {
            rows = call(
                world,
                "builtins:int",
                Args::new([{
                    let first_2 = row_count.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    rows = Val::Int(0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(
                world,
                &rows,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("agent.pet.constants:CODEX_STATE_ROWS")
                        .await?]),
                )
                .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .look_up("agent.pet.constants:CODEX_STATE_ROWS")
                    .await?
            } else {
                world
                    .look_up("agent.pet.constants:LEGACY_STATE_ROWS")
                    .await?
            },
        )
    })
}

/// `agent.pet.constants:state_row_index`
fn state_row_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let row_count = locals.take("row_count");
        let rows = call(
            world,
            "agent.pet.constants:state_rows_for_grid",
            Args::new([row_count.clone()]),
        )
        .await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "agent.pet.constants:state_aliases_for",
                    Args::new([state.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if !(contains(world, &rows, &name).await?) {
                    continue;
                }
                found_1 = Some(
                    world
                        .call(&rows, "index", Args::new([name.clone()]))
                        .await?,
                );
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::Int(0),
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.pet.constants:clamp_scale", clamp_scale),
    code!("agent.pet.constants:cols_for_scale", cols_for_scale),
    code!("agent.pet.constants:resolve_cols", resolve_cols),
    code!("agent.pet.constants:state_aliases_for", state_aliases_for),
    code!(
        "agent.pet.constants:state_rows_for_grid",
        state_rows_for_grid
    ),
    code!("agent.pet.constants:state_row_index", state_row_index),
];
