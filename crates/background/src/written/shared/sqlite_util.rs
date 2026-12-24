//! `hermes_cli.sqlite_util` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.sqlite_util:transaction`
fn transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let immediate = locals.take("immediate");
        let done_1 = block(async {
            if world.is_true(&immediate).await? {
                world
                    .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
                    .await?;
            }
            let scope_2 = conn.clone();
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                locals.give(conn.clone()).await?;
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
        let end_4 = block(async {
            world.call(&conn, "close", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.sqlite_util:write_txn`
fn write_txn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world
            .call(&conn, "execute", Args::new([text("BEGIN IMMEDIATE")]))
            .await?;
        let mut done_1 = block(async {
            locals.give(conn.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    let mut done_3 = block(async {
                        world
                            .call(&conn, "execute", Args::new([text("ROLLBACK")]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_4) = &done_3 {
                        let error_4 = error_4.clone();
                        if takes(
                            world,
                            &error_4,
                            &world.look_up("sqlite3:OperationalError").await?,
                        )
                        .await?
                        {
                            done_3 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_3? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                world
                    .call(&conn, "execute", Args::new([text("COMMIT")]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.sqlite_util:transaction", transaction),
    code!("hermes_cli.sqlite_util:write_txn", write_txn),
];
