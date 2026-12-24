//! `agent.shell_hooks.spec` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.shell_hooks.spec:_ToolMatcherMixin.__post_init__`
fn tool_matcher_mixin_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "matcher").await?,
                &world.name("builtins:str")?,
            )
            .await?
        {
            world
                .set(&this, "matcher", {
                    let first_1 = world
                        .call(
                            &world.get(&this, "matcher").await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                })
                .await?;
        }
        if world.is_true(&world.get(&this, "matcher").await?).await? {
            let mut done_2 = block(async {
                world
                    .set(
                        &this,
                        "compiled_matcher",
                        call(
                            world,
                            "re:compile",
                            Args::new([world.get(&this, "matcher").await?]),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.look_up("re:error").await?).await? {
                    let exc = Val::from(error_3.clone());
                    done_2 = block(async {
world.call(&world.look_up("agent.shell_hooks.spec:logger").await?, "warning", Args::new([text("%s matcher %r is invalid (%s) — treating as literal equality"), world.get(&this, "_MATCHER_KIND").await?, world.get(&this, "matcher").await?, exc.clone()])).await?;
world.set(&this, "compiled_matcher", Val::None).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `agent.shell_hooks.spec:_ToolMatcherMixin.matches_tool`
fn tool_matcher_mixin_matches_tool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let tool_name = locals.take("tool_name");
        if !(world.is_true(&world.get(&this, "matcher").await?).await?) {
            return Ok(Val::Bool(true));
        }
        if tool_name.is_none() {
            return Ok(Val::Bool(false));
        }
        if world.get(&this, "compiled_matcher").await?.is_none() {
            return Ok(Val::Bool(
                equal(world, &tool_name, &world.get(&this, "matcher").await?).await?,
            ));
        }
        Ok(Val::Bool(
            !world
                .call(
                    &world.get(&this, "compiled_matcher").await?,
                    "fullmatch",
                    Args::new([tool_name.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.shell_hooks.spec:_ToolMatcherMixin.__post_init__",
        tool_matcher_mixin_post_init
    ),
    code!(
        "agent.shell_hooks.spec:_ToolMatcherMixin.matches_tool",
        tool_matcher_mixin_matches_tool
    ),
];
