//! `hermes_cli.config_env_refs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_env_refs:one_override_scope_per_read`
fn one_override_scope_per_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read = locals.shared("read");
        let wrapper = world
            .call(
                &call(world, "functools:wraps", Args::new([read.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "hermes_cli.config_env_refs:one_override_scope_per_read.<locals>.wrapper",
                    &[],
                    one_override_scope_per_read_wrapper,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("read", &read)],
                )]),
            )
            .await?;
        call(
            world,
            "hermes_cli.config_env_refs:cast",
            Args::new([
                world.look_up("hermes_cli.config_env_refs:_F").await?,
                wrapper.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.config_env_refs:one_override_scope_per_read.<locals>.wrapper`
fn one_override_scope_per_read_wrapper(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let read = locals.shared("read");
        let ss = call(
            world,
            "sys:modules.get",
            Args::new([text("agent.secret_scope")]),
        )
        .await?;
        let scope_1 = if !ss.is_none() {
            world
                .call(&ss, "override_scope_read", Args::default())
                .await?
        } else {
            call(
                world,
                "hermes_cli.config_env_refs:nullcontext",
                Args::default(),
            )
            .await?
        };
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &read.get(),
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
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
        "hermes_cli.config_env_refs:one_override_scope_per_read",
        one_override_scope_per_read
    ),
    code!(
        "hermes_cli.config_env_refs:one_override_scope_per_read.<locals>.wrapper",
        one_override_scope_per_read_wrapper
    ),
];
