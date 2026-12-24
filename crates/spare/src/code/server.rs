//! `tui_gateway.server` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.server:_read_spawn_tree_index`
fn read_spawn_tree_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_dir = locals.take("session_dir");
        let out = list(vec![]);
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &session_dir,
                        &world
                            .look_up("tui_gateway.server:_SPAWN_TREE_INDEX")
                            .await?,
                    )
                    .await?,
                    "open",
                    Args::new([text("r")]).with("encoding", text("utf-8-sig")),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                let mut each_5 = Each::of(world, &f).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let mut line = thing_6;
                    if world
                        .is_true(&{
                            line = world.call(&line, "strip", Args::default()).await?;
                            line.clone()
                        })
                        .await?
                    {
                        let scope_7 = call(
                            world,
                            "contextlib:suppress",
                            Args::new([world.look_up("json:JSONDecodeError").await?]),
                        )
                        .await?;
                        enter(world, &scope_7).await?;
                        let done_8 = block(async {
                            world
                                .call(
                                    &out,
                                    "append",
                                    Args::new([call(
                                        world,
                                        "json:loads",
                                        Args::new([line.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        match leave(world, &scope_7, done_8).await? {
                            Flow::Next => {}
                            flow @ Flow::Return(_) => return Ok(flow),
                            Flow::Break => break,
                            Flow::Continue => continue,
                        }
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_1 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(out.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "tui_gateway.server:_read_spawn_tree_index",
    read_spawn_tree_index
)];
