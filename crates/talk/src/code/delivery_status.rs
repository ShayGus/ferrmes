//! `bots.delivery_status` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.delivery_status:_failure_reason`
fn failure_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let admission_status = locals.take("admission_status");
        if (equal(
            world,
            &world
                .call(&record, "get", Args::new([text("status")]))
                .await?,
            &text("ambiguous"),
        )
        .await?)
            || (equal(world, &admission_status, &text("unknown")).await?)
        {
            return Ok(text("unknown_outcome"));
        }
        if equal(
            world,
            &world
                .call(&record, "get", Args::new([text("status")]))
                .await?,
            &text("cancelled"),
        )
        .await?
        {
            return call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world
                        .call(&record, "get", Args::new([text("reason")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("cancelled")
                    }
                }]),
            )
            .await;
        }
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_2 = world
                    .call(&record, "get", Args::new([text("reason")]))
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("unknown")
                }
            }]),
        )
        .await
    })
}

/// `bots.delivery_status:_receipts`
fn receipts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let root = op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("runtime")).await?,
            &text("bot_live_delivery"),
        )
        .await?;
        if !(world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let seen = world
            .call(
                &world.look_up("bots.delivery_status:_RECEIPT_CACHE").await?,
                "get",
                Args::new([root.clone(), NewDict::default().done()]),
            )
            .await?;
        let fresh = NewDict::default().done();
        let out = list(vec![]);
        let mut st = Val::None;
        let mut record = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&root, "glob", Args::new([text("*.json")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                st = world.call(&path, "stat", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let identity = Val::tuple([
                world.get(&st, "st_ino").await?,
                world.get(&st, "st_mtime_ns").await?,
                world.get(&st, "st_size").await?,
            ]);
            let hit = world
                .call(&seen, "get", Args::new([world.get(&path, "name").await?]))
                .await?;
            if !hit.is_none()
                && (equal(world, &item(world, &hit, &Val::Int(0)).await?, &identity).await?)
            {
                record = item(world, &hit, &Val::Int(1)).await?;
            } else {
                record = call(
                    world,
                    "bots.delivery_status:_read_receipt",
                    Args::new([path.clone()]),
                )
                .await?;
                if record.is_none() {
                    continue;
                }
                if !contains(
                    world,
                    &op(
                        world,
                        Op::Or,
                        &world
                            .look_up("bots.delivery_status:_PENDING_RECEIPTS")
                            .await?,
                        &world
                            .look_up("bots.delivery_status:_FAILED_RECEIPTS")
                            .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&record, "get", Args::new([text("status")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .await?
                {
                    record = {
                        let new_5 = NewDict::default();
                        new_5.put(
                            text("status"),
                            world
                                .call(&record, "get", Args::new([text("status")]))
                                .await?,
                        );
                        new_5.done()
                    };
                }
            }
            let new_7 = Val::tuple([identity.clone(), record.clone()]);
            put_item(world, &fresh, &world.get(&path, "name").await?, new_7).await?;
            world
                .call(
                    &out,
                    "append",
                    Args::new([Val::tuple([
                        path.clone(),
                        record.clone(),
                        world.get(&st, "st_mtime").await?,
                    ])]),
                )
                .await?;
        }
        let new_8 = fresh.clone();
        put_item(
            world,
            &world.look_up("bots.delivery_status:_RECEIPT_CACHE").await?,
            &root,
            new_8,
        )
        .await?;
        Ok(out.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("bots.delivery_status:_failure_reason", failure_reason),
    code!("bots.delivery_status:_receipts", receipts),
];
