//! `pm.plugins_state` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.plugins_state:dependency_homes`
fn dependency_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_id_re = world.look_up("hermes_constants:PROFILE_ID_RE").await?;
        let named_profile_is_live = world
            .look_up("hermes_constants:named_profile_is_live")
            .await?;
        let dependency_home_root = world
            .look_up("pm.environments:dependency_home_root")
            .await?;
        let homes = list(vec![
            world
                .call(&dependency_home_root, "__call__", Args::default())
                .await?,
        ]);
        let root = call(world, "pm.plugins_state:_profiles_root", Args::default()).await?;
        let mut profiles = Val::None;
        let mut done_1 = block(async {
            profiles = call(
                world,
                "builtins:sorted",
                Args::new([world.call(&root, "iterdir", Args::default()).await?])
                    .with("key", world.name("builtins:str")?),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(homes.clone()));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("could not enumerate profiles: ");
                                shown_3 += &shown(world, &root, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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
                &homes,
                "extend",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(world, &profiles).await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let profile = thing_6;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "pm.plugins_state:_is_directory",
                                    Args::new([profile.clone()]),
                                )
                                .await?,
                            )
                            .await?
                            && (!equal(
                                world,
                                &world.get(&profile, "name").await?,
                                &text("default"),
                            )
                            .await?)
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &profile_id_re,
                                            "match",
                                            Args::new([world.get(&profile, "name").await?]),
                                        )
                                        .await?,
                                )
                                .await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &named_profile_is_live,
                                            "__call__",
                                            Args::new([profile.clone()]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        all_4.push(profile.clone());
                    }
                    all_4
                })]),
            )
            .await?;
        Ok(homes.clone())
    })
}

pub(super) static NAMES: Names = &[code!("pm.plugins_state:dependency_homes", dependency_homes)];
