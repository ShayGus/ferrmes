//! `hermes_cli` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli:__getattr__`
fn getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !equal(world, &name, &text("__version__")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AttributeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("module ");
                        shown_1 += &shown(world, &text("hermes_cli"), 'r', "").await?;
                        shown_1.push_str(" has no attribute ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let read_install_stamp = world
            .look_up("hermes_cli.steward:read_install_stamp")
            .await?;
        let mut repo_root = Val::None;
        let mut done_2 = block(async {
            repo_root = world.look_up("pm.paths:repo_root").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.name("builtins:ModuleNotFoundError")?,
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
if (!equal(world, &world.get(&exc, "name").await?, &text("pm.paths")).await?) && !(world.is_true(&world.call(&text("pm.paths"), "startswith", Args::new([{ let mut shown_4 = String::new();
shown_4 += &shown(world, &world.get(&exc, "name").await?, ' ', "").await?;
shown_4.push_str(".");
Val::from(shown_4) }])).await?).await?) {
return Err(error_3.clone());
}
let json = world.look_up("json").await?;
let path = world.look_up("pathlib:Path").await?;
let mut done_5 = block(async {
let stamp = world.call(&json, "loads", Args::new([world.call(&op(world, Op::Div, &item(world, &world.get(&world.call(&world.call(&path, "__call__", Args::new([world.look_up("hermes_cli:__file__").await?])).await?, "resolve", Args::default()).await?, "parents").await?, &Val::Int(1)).await?, &text("install-stamp.json")).await?, "read_text", Args::default().with("encoding", text("utf-8-sig"))).await?])).await?;
return Ok(Flow::Return(call(world, "builtins:str", Args::new([{ let first_6 = world.call(&stamp, "get", Args::new([text("baseVersion")])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("0.0.0") } }])).await?));
}).await;
if let Err(error_7) = &done_5 {
let error_7 = error_7.clone();
if takes(world, &error_7, &Val::tuple([world.name("builtins:OSError")?, world.name("builtins:ValueError")?, world.name("builtins:AttributeError")?])).await? {
done_5 = block(async {
return Ok(Flow::Return(text("0.0.0")));
}).await;
}
}
match done_5? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_8 = world
                    .call(
                        &world
                            .call(
                                &read_install_stamp,
                                "__call__",
                                Args::new([world
                                    .call(&repo_root, "__call__", Args::default())
                                    .await?]),
                            )
                            .await?,
                        "get",
                        Args::new([text("baseVersion")]),
                    )
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    text("0.0.0")
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli:_ensure_utf8`
fn ensure_utf8(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut repaired = Val::Bool(false);
        let mut reconfigure = Val::None;
        let mut new_stream = Val::None;
        let mut each_1 = Each::of(world, &Val::tuple([text("stdout"), text("stderr")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let stream_name = thing_2;
            let stream = call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("sys").await?, stream_name.clone(), Val::None]),
            )
            .await?;
            if stream.is_none() {
                continue;
            }
            let mut done_3 = block(async {
                if equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_4 = call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([stream.clone(), text("encoding"), text("")]),
                                        )
                                        .await?;
                                        if world.is_true(&first_4).await? {
                                            first_4
                                        } else {
                                            text("")
                                        }
                                    },
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            "replace",
                            Args::new([text("-"), text("")]),
                        )
                        .await?,
                    &text("utf8"),
                )
                .await?
                {
                    return Ok(Flow::Continue);
                }
                reconfigure = call(
                    world,
                    "builtins:getattr",
                    Args::new([stream.clone(), text("reconfigure"), Val::None]),
                )
                .await?;
                if world
                    .is_true(
                        &call(world, "builtins:callable", Args::new([reconfigure.clone()])).await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &reconfigure,
                            "__call__",
                            Args::default()
                                .with("encoding", text("utf-8"))
                                .with("errors", text("replace")),
                        )
                        .await?;
                } else {
                    new_stream = call(
                        world,
                        "builtins:open",
                        Args::new([
                            world.call(&stream, "fileno", Args::default()).await?,
                            text("w"),
                        ])
                        .with("encoding", text("utf-8"))
                        .with("errors", text("replace"))
                        .with("buffering", Val::Int(1))
                        .with("closefd", Val::Bool(false)),
                    )
                    .await?;
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            world.look_up("sys").await?,
                            stream_name.clone(),
                            new_stream.clone(),
                        ]),
                    )
                    .await?;
                }
                repaired = Val::Bool(true);
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(repaired.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli:__getattr__", getattr),
    code!("hermes_cli:_ensure_utf8", ensure_utf8),
];
