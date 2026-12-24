//! `cron.suggestions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.suggestions:_current_suggestions_file`
fn current_suggestions_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world.look_up("cron.suggestions:SUGGESTIONS_FILE").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &call(world, "cron.suggestions:get_hermes_home", Args::default())
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &text("cron"),
                    )
                    .await?,
                    &text("suggestions.json"),
                )
                .await?
            }
        })
    })
}

/// `cron.suggestions:_ensure_dir`
fn ensure_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ensure_cron_dir = world.look_up("cron.jobs:_ensure_cron_dir").await?;
        world
            .call(
                &ensure_cron_dir,
                "__call__",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "cron.suggestions:_current_suggestions_file",
                            Args::default(),
                        )
                        .await?,
                        "parent",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.suggestions:_load_raw`
fn load_raw(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions_file = call(
            world,
            "cron.suggestions:_current_suggestions_file",
            Args::default(),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&suggestions_file, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("suggestions"), list(vec![]));
                new_1.done()
            });
        }
        let mut data = Val::None;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([suggestions_file.clone(), text("r")])
                    .with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                data = call(world, "json:load", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_6.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.suggestions:logger").await?,
                            "warning",
                            Args::new([
                                text("suggestions.json unreadable (%s); starting empty"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return({
                        let new_7 = NewDict::default();
                        new_7.put(text("suggestions"), list(vec![]));
                        new_7.done()
                    }));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world
                        .call(&data, "get", Args::new([text("suggestions")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?
        {
            return Ok(data.clone());
        }
        if world
            .is_instance(&data, &world.name("builtins:list")?)
            .await?
        {
            return Ok({
                let new_8 = NewDict::default();
                new_8.put(text("suggestions"), data.clone());
                new_8.done()
            });
        }
        world
            .call(
                &world.look_up("cron.suggestions:logger").await?,
                "warning",
                Args::new([text("suggestions.json malformed; starting empty")]),
            )
            .await?;
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("suggestions"), list(vec![]));
            new_9.done()
        })
    })
}

/// `cron.suggestions:_save_raw`
fn save_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions = locals.take("suggestions");
        call(world, "cron.suggestions:_ensure_dir", Args::default()).await?;
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("suggestions"), suggestions.clone());
            new_1.put(
                text("updated_at"),
                world
                    .call(
                        &call(world, "cron.suggestions:_hermes_now", Args::default()).await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        call(
            world,
            "cron.suggestions:atomic_json_write",
            Args::new([
                call(
                    world,
                    "cron.suggestions:_current_suggestions_file",
                    Args::default(),
                )
                .await?,
                payload.clone(),
            ])
            .with("mode", Val::Int(384)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.suggestions:_pending`
fn pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions = locals.take("suggestions");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &suggestions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !(equal(
                    world,
                    &world.call(&s, "get", Args::new([text("status")])).await?,
                    &world.look_up("cron.suggestions:_STATUS_PENDING").await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(s.clone());
            }
            all_1
        }))
    })
}

/// `cron.suggestions:_set_status`
fn set_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestion_id = locals.take("suggestion_id");
        let status = locals.take("status");
        let scope_1 = world.look_up("cron.suggestions:_suggestions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let suggestions = world
                .call(
                    &call(world, "cron.suggestions:_load_raw", Args::default()).await?,
                    "get",
                    Args::new([text("suggestions"), list(vec![])]),
                )
                .await?;
            let mut each_3 = Each::of(world, &suggestions).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if equal(
                    world,
                    &world.call(&s, "get", Args::new([text("id")])).await?,
                    &suggestion_id,
                )
                .await?
                {
                    put_item(world, &s, &text("status"), status.clone()).await?;
                    put_item(
                        world,
                        &s,
                        &text("resolved_at"),
                        world
                            .call(
                                &call(world, "cron.suggestions:_hermes_now", Args::default())
                                    .await?,
                                "isoformat",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    call(
                        world,
                        "cron.suggestions:_save_raw",
                        Args::new([suggestions.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            return Ok(Flow::Return(Val::Bool(false)));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.suggestions:_current_suggestions_file",
        current_suggestions_file
    ),
    code!("cron.suggestions:_ensure_dir", ensure_dir),
    code!("cron.suggestions:_load_raw", load_raw),
    code!("cron.suggestions:_save_raw", save_raw),
    code!("cron.suggestions:_pending", pending),
    code!("cron.suggestions:_set_status", set_status),
];
