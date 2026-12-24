//! `agent.redact_headers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.redact_headers:_redact_cookie_assignment`
fn redact_cookie_assignment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let mask = locals.take("mask");
        let joined = {
            let first_1 = Val::Bool(
                world
                    .call(&m, "group", Args::new([text("q")]))
                    .await?
                    .is_none(),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.call(&m, "group", Args::new([text("tail")])).await?
            }
        };
        let value = if world.is_true(&joined).await? {
            item(
                world,
                &world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                &slice(
                    world,
                    call(
                        world,
                        "builtins:len",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?
        } else {
            world.call(&m, "group", Args::new([text("quoted")])).await?
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.redact_headers:cookie_value_is_credential",
                    Args::new([value.clone()]).with(
                        "qualified",
                        Val::Bool(
                            contains(
                                world,
                                &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                &text("_"),
                            )
                            .await?,
                        ),
                    ),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&m, "group", Args::new([Val::Int(0)])).await;
        }
        let q = if world.is_true(&joined).await? {
            text("")
        } else {
            world.call(&m, "group", Args::new([text("q")])).await?
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &q, ' ', "").await?;
            shown_2 += &shown(
                world,
                &world
                    .call(&mask, "__call__", Args::new([value.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2 += &shown(world, &q, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.redact_headers:_redact_cookie_assignment",
    redact_cookie_assignment
)];
