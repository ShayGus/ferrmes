//! `pm.network` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.network:edge_block`
fn edge_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if !(world
            .is_instance(&exc, &world.look_up("urllib.error:HTTPError").await?)
            .await?)
            || (!contains(
                world,
                &Val::tuple([Val::Int(403), Val::Int(429)]),
                &world.get(&exc, "code").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let headers = {
            let first_1 = world.get(&exc, "headers").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let host = {
            let first_2 = world
                .get(
                    &call(
                        world,
                        "urllib.parse:urlsplit",
                        Args::new([{
                            let first_3 = world.get(&exc, "filename").await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "hostname",
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        let mut cdn = Val::None;
        if world
            .is_true(
                &world
                    .call(&headers, "get", Args::new([text("x-vercel-mitigated")]))
                    .await?,
            )
            .await?
        {
            cdn = text("Vercel");
        } else if world
            .is_true(
                &world
                    .call(&headers, "get", Args::new([text("cf-mitigated")]))
                    .await?,
            )
            .await?
            || ((contains(world, &world.look_up("pm.network:_R2_HOSTS").await?, &host).await?)
                && (equal(
                    world,
                    &world
                        .call(
                            &{
                                let first_4 = world
                                    .call(&headers, "get", Args::new([text("server")]))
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
                    &text("cloudflare"),
                )
                .await?)
                && !(world
                    .is_true(
                        &world
                            .call(&headers, "get", Args::new([text("cf-cache-status")]))
                            .await?,
                    )
                    .await?))
        {
            cdn = text("Cloudflare");
        } else {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5 += &shown(
                world,
                &{
                    let first_6 = host.clone();
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("the server")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("'s CDN firewall (");
            shown_5 += &shown(world, &cdn, ' ', "").await?;
            shown_5.push_str(
                ") refused this network. Your install is fine; retry from another network",
            );
            Val::from(shown_5)
        })
    })
}

pub(super) static NAMES: Names = &[code!("pm.network:edge_block", edge_block)];
