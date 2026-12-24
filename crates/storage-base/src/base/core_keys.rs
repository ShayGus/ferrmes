//! `persistence.core.keys` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{
    code,
    code::{Args, BoxFuture, Locals, Names, Result, Val, call, equal, item, ordered, text},
};

/// `persistence.core.keys:profile_from_session_key_namespace`
fn profile_from_session_key_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let namespace = locals.take("namespace");
        if equal(world, &namespace, &text("main")).await? {
            return Ok(text("default"));
        }
        Ok(if equal(world, &namespace, &text("main~")).await? {
            text("main")
        } else {
            namespace.clone()
        })
    })
}

/// `persistence.core.keys:session_key_profile`
fn session_key_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        if !(world
            .is_instance(&session_key, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let parts = world
            .call(&session_key, "split", Args::new([text(":")]))
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("agent"),
            )
            .await?)
            || !(world
                .is_true(&item(world, &parts, &Val::Int(1)).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.core.keys:profile_from_session_key_namespace",
            Args::new([item(world, &parts, &Val::Int(1)).await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.core.keys:profile_from_session_key_namespace",
        profile_from_session_key_namespace
    ),
    code!(
        "persistence.core.keys:session_key_profile",
        session_key_profile
    ),
];
