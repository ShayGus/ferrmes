//! `hermes_cli.kanban_output` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_output:_fmt_ts`
fn fmt_ts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ts = locals.take("ts");
        Ok(if world.is_true(&ts).await? {
            call(
                world,
                "time:strftime",
                Args::new([
                    text("%Y-%m-%d %H:%M"),
                    call(world, "time:localtime", Args::new([ts.clone()])).await?,
                ]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.kanban_output:_print_json`
fn print_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let obj = locals.take("obj");
        let ascii = locals.take("ascii");
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "json:dumps",
                Args::new([obj.clone()])
                    .with("indent", Val::Int(2))
                    .with("ensure_ascii", ascii.clone()),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_output:_json_out`
fn json_out(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let obj = locals.take("obj");
        let ascii = locals.take("ascii");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.kanban_output:_print_json",
            Args::new([obj.clone()]).with("ascii", ascii.clone()),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_output:_fmt_counts`
fn fmt_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let counts = locals.take("counts");
        let empty = locals.take("empty");
        Ok({
            let first_1 = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world.call(&counts, "items", Args::default()).await?]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_4).await?;
                            let k = part_5;
                            let v = part_6;
                            all_2.push({
                                let mut shown_7 = String::new();
                                shown_7 += &shown(world, &k, ' ', "").await?;
                                shown_7.push_str("=");
                                shown_7 += &shown(world, &v, ' ', "").await?;
                                Val::from(shown_7)
                            });
                        }
                        all_2
                    })]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                empty.clone()
            }
        })
    })
}

/// `hermes_cli.kanban_output:_err`
fn err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let rc = locals.take("rc");
        call(
            world,
            "builtins:print",
            Args::new([msg.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(rc.clone())
    })
}

/// `hermes_cli.kanban_output:_bulk_apply`
fn bulk_apply(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ids = locals.take("ids");
        let op_ = locals.take("op");
        let ok_msg = locals.take("ok_msg");
        let fail_msg = locals.take("fail_msg");
        let mut failed = Val::Bool(false);
        let mut each_1 = Each::of(world, &ids).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let tid = thing_2;
            if world
                .is_true(
                    &world
                        .call(&op_, "__call__", Args::new([tid.clone()]))
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([world
                        .call(&ok_msg, "__call__", Args::new([tid.clone()]))
                        .await?]),
                )
                .await?;
            } else {
                failed = Val::Bool(true);
                call(
                    world,
                    "builtins:print",
                    Args::new([world
                        .call(&fail_msg, "__call__", Args::new([tid.clone()]))
                        .await?])
                    .with("file", world.look_up("sys:stderr").await?),
                )
                .await?;
            }
        }
        Ok(if world.is_true(&failed).await? {
            Val::Int(1)
        } else {
            Val::Int(0)
        })
    })
}

/// `hermes_cli.kanban_output:_fmt_task_line`
fn fmt_task_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let icon = world
            .call(
                &world
                    .look_up("hermes_cli.kanban_output:_STATUS_ICONS")
                    .await?,
                "get",
                Args::new([world.get(&t, "status").await?, text("?")]),
            )
            .await?;
        let assignee = {
            let first_1 = world.get(&t, "assignee").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("(unassigned)")
            }
        };
        let tenant = if world.is_true(&world.get(&t, "tenant").await?).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" [");
                shown_2 += &shown(world, &world.get(&t, "tenant").await?, ' ', "").await?;
                shown_2.push_str("]");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &icon, ' ', "").await?;
            shown_3.push_str(" ");
            shown_3 += &shown(world, &world.get(&t, "id").await?, ' ', "").await?;
            shown_3.push_str("  ");
            shown_3 += &shown(world, &world.get(&t, "status").await?, ' ', "8s").await?;
            shown_3.push_str("  ");
            shown_3 += &shown(world, &assignee, ' ', "20s").await?;
            shown_3 += &shown(world, &tenant, ' ', "").await?;
            shown_3.push_str("  ");
            shown_3 += &shown(world, &world.get(&t, "title").await?, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.kanban_output:_obj_dict`
fn obj_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let obj = locals.take("obj");
        let fields = locals.take("fields");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &fields).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let k = thing_3;
                new_1.put(
                    k.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([obj.clone(), k.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_output:_task_to_dict`
fn task_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let d = call(
            world,
            "hermes_cli.kanban_output:_obj_dict",
            Args::new([
                t.clone(),
                world
                    .look_up("hermes_cli.kanban_output:_TASK_DICT_FIELDS")
                    .await?,
            ]),
        )
        .await?;
        put_item(
            world,
            &d,
            &text("skills"),
            if world.is_true(&world.get(&t, "skills").await?).await? {
                call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&t, "skills").await?]),
                )
                .await?
            } else {
                list(vec![])
            },
        )
        .await?;
        Ok(d.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_output:_fmt_ts", fmt_ts),
    code!("hermes_cli.kanban_output:_print_json", print_json),
    code!("hermes_cli.kanban_output:_json_out", json_out),
    code!("hermes_cli.kanban_output:_fmt_counts", fmt_counts),
    code!("hermes_cli.kanban_output:_err", err),
    code!("hermes_cli.kanban_output:_bulk_apply", bulk_apply),
    code!("hermes_cli.kanban_output:_fmt_task_line", fmt_task_line),
    code!("hermes_cli.kanban_output:_obj_dict", obj_dict),
    code!("hermes_cli.kanban_output:_task_to_dict", task_to_dict),
];
