//! `persistence.sqlite` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite:__getattr__`
fn getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !contains(
            world,
            &world.look_up("persistence.sqlite:__all__").await?,
            &name,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AttributeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("module ");
                        shown_1 += &shown(world, &text("persistence.sqlite"), 'r', "").await?;
                        shown_1.push_str(" has no attribute ");
                        shown_1 += &shown(world, &name, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(
                        &world.look_up("persistence.sqlite:_PACKAGE_DIR").await?,
                        "rglob",
                        Args::new([text("*.py")]),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let module = thing_3;
            let parts = world
                .get(
                    &world
                        .call(
                            &world
                                .call(
                                    &module,
                                    "relative_to",
                                    Args::new([world
                                        .look_up("persistence.sqlite:_PACKAGE_DIR")
                                        .await?]),
                                )
                                .await?,
                            "with_suffix",
                            Args::new([text("")]),
                        )
                        .await?,
                    "parts",
                )
                .await?;
            if !({
                let mut found_5 = false;
                let mut each_7 = Each::of(world, &parts).await?;
                'search_6: while let Some(thing_8) = each_7.next(world).await? {
                    let part = thing_8;
                    if world
                        .is_true(
                            &world
                                .call(&part, "startswith", Args::new([text("_")]))
                                .await?,
                        )
                        .await?
                    {
                        found_5 = true;
                        break 'search_6;
                    }
                }
                found_5
            }) {
                call(
                    world,
                    "importlib:import_module",
                    Args::new([world
                        .call(
                            &text("."),
                            "join",
                            Args::new([Val::tuple({
                                let mut all_4 = Vec::new();
                                all_4.push(text("persistence.sqlite"));
                                all_4.extend(world.items(&parts).await?);
                                all_4
                            })]),
                        )
                        .await?]),
                )
                .await?;
            }
        }
        let backend = world.look_up("persistence.sqlite._backend").await?;
        let mut each_9 =
            Each::of(world, &world.look_up("persistence.sqlite:__all__").await?).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let public = thing_10;
            let new_11 = call(
                world,
                "builtins:getattr",
                Args::new([backend.clone(), public.clone()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .get(&world.name("persistence.sqlite")?, "__dict__")
                    .await?,
                &public,
                new_11,
            )
            .await?;
        }
        item(
            world,
            &world
                .get(&world.name("persistence.sqlite")?, "__dict__")
                .await?,
            &name,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!("persistence.sqlite:__getattr__", getattr)];
