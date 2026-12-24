//! `plugins.platforms.a2a.security` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.a2a.security:A2ASecurityContext.authenticate`
fn a2_asecurity_context_authenticate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let auth_header = locals.take("auth_header");
        let client_ip = locals.take("client_ip");
        if world
            .is_true(&world.call(&this, "localhost_only", Args::default()).await?)
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("ip:");
                shown_1 += &shown(
                    world,
                    &{
                        let first_2 = client_ip.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("local")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            });
        }
        let parts = world
            .call(
                &{
                    let first_3 = auth_header.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                },
                "split",
                Args::new([Val::None, Val::Int(1)]),
            )
            .await?;
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &item(world, &parts, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("bearer"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let presented = world
            .call(
                &item(world, &parts, &Val::Int(1)).await?,
                "strip",
                Args::default(),
            )
            .await?;
        let mut each_4 = Each::of(world, &world.get(&this, "peer_tokens").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let token = part_6;
            let name = part_7;
            if world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.a2a.security:secrets_match",
                        Args::new([presented.clone(), token.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(name.clone());
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.a2a.security:secrets_match",
                    Args::new([presented.clone(), world.get(&this, "bearer_token").await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_8 = String::new();
                shown_8.push_str("ip:");
                shown_8 += &shown(
                    world,
                    &{
                        let first_9 = client_ip.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("unknown")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            });
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.a2a.security:A2ASecurityContext.authenticate",
    a2_asecurity_context_authenticate
)];
