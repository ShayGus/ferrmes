//! `agent.turn_author` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.turn_author:local_origin`
fn local_origin(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut host = Val::None;
        let mut done_1 = block(async {
            host = call(world, "socket:gethostname", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &{
                    let first_3 = call(
                        world,
                        "agent.turn_author:_clean_text",
                        Args::new([host.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                },
                "replace",
                Args::new([text("/"), text("")]),
            )
            .await
    })
}

/// `agent.turn_author:turn_author_from_env`
fn turn_author_from_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        call(
            world,
            "agent.turn_author:parse_turn_author",
            Args::new([world
                .call(
                    &environ,
                    "get",
                    Args::new([world.look_up("agent.turn_author:TURN_AUTHOR_ENV").await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.turn_author:take_turn_author_from_env`
fn take_turn_author_from_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        call(
            world,
            "agent.turn_author:parse_turn_author",
            Args::new([world
                .call(
                    &environ,
                    "pop",
                    Args::new([
                        world.look_up("agent.turn_author:TURN_AUTHOR_ENV").await?,
                        Val::None,
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.turn_author:turn_author_env`
fn turn_author_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let author = locals.take("author");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                world.look_up("agent.turn_author:TURN_AUTHOR_ENV").await?,
                call(
                    world,
                    "json:dumps",
                    Args::new([author.clone()])
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `agent.turn_author:a2a_key`
fn a2a_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let author = locals.take("author");
        if !(world
            .is_instance(&author, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&author, "get", Args::new([text("is_bot")]))
                        .await?,
                )
                .await?)
            || !(world
                .is_true(&world.call(&author, "get", Args::new([text("id")])).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("a2a:");
            shown_1 += &shown(world, &item(world, &author, &text("id")).await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.turn_author:local_origin", local_origin),
    code!(
        "agent.turn_author:turn_author_from_env",
        turn_author_from_env
    ),
    code!(
        "agent.turn_author:take_turn_author_from_env",
        take_turn_author_from_env
    ),
    code!("agent.turn_author:turn_author_env", turn_author_env),
    code!("agent.turn_author:a2a_key", a2a_key),
];
