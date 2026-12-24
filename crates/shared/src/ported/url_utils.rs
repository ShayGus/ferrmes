//! `hermes_cli.url_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.url_utils:format_url_host`
fn format_url_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut host = locals.take("host");
        host = world.call(&host, "strip", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&host, "startswith", Args::new([text("[")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&host, "endswith", Args::new([text("]")]))
                        .await?,
                )
                .await?
        {
            let inner_host = item(
                world,
                &host,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await?;
            if contains(world, &inner_host, &text(":")).await? {
                return Ok({
                    let mut shown_1 = String::new();
                    shown_1.push_str("[");
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&inner_host, "replace", Args::new([text("%"), text("%25")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("]");
                    Val::from(shown_1)
                });
            }
            return Ok(host.clone());
        }
        if contains(world, &host, &text(":")).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("[");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&host, "replace", Args::new([text("%"), text("%25")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("]");
                Val::from(shown_2)
            });
        }
        Ok(host.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.url_utils:format_url_host",
    format_url_host
)];
