//! `hermes_cli.loops` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.loops:<lambda>:676`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        Ok(world.call(&mgr, "status_line", Args::default()).await?)
    })
}

/// `hermes_cli.loops:<lambda>:680`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        Ok(
            if world
                .is_true(&world.call(&mgr, "clear", Args::default()).await?)
                .await?
            {
                text("✓ Loop stopped.")
            } else {
                text("No active loop.")
            },
        )
    })
}

/// `hermes_cli.loops:<lambda>:681`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(world.look_up("hermes_cli.loops:LOOP_HELP").await?)
    })
}

/// `hermes_cli.loops:<lambda>:688`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hb = locals.take("hb");
        let mut state = Val::None;
        Ok(
            if world
                .is_true(&{
                    state = world.call(&hb, "pause", Args::default()).await?;
                    state.clone()
                })
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("⏸ Loop paused: ");
                    shown_1 += &shown(world, &world.get(&state, "prompt").await?, ' ', "").await?;
                    shown_1.push_str("\nUse /loop resume to continue.");
                    Val::from(shown_1)
                }
            } else {
                text("No loop set.")
            },
        )
    })
}

/// `hermes_cli.loops:<lambda>:690`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hb = locals.take("hb");
        let mut state = Val::None;
        Ok(
            if world
                .is_true(&{
                    state = world.call(&hb, "resume", Args::default()).await?;
                    state.clone()
                })
                .await?
            {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("▶ Loop resumed (every ");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.loops:format_interval",
                            Args::new([world.get(&state, "interval_seconds").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("): ");
                    shown_1 += &shown(world, &world.get(&state, "prompt").await?, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                text("No loop to resume.")
            },
        )
    })
}

/// `hermes_cli.loops:<lambda>:693`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hb = locals.take("hb");
        Ok(
            if world
                .is_true(&world.call(&hb, "clear", Args::default()).await?)
                .await?
            {
                text("✓ Loop stopped.")
            } else {
                text("No active loop.")
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.loops:<lambda>:676", lambda),
    code!("hermes_cli.loops:<lambda>:680", lambda_2),
    code!("hermes_cli.loops:<lambda>:681", lambda_3),
    code!("hermes_cli.loops:<lambda>:688", lambda_4),
    code!("hermes_cli.loops:<lambda>:690", lambda_5),
    code!("hermes_cli.loops:<lambda>:693", lambda_6),
];
