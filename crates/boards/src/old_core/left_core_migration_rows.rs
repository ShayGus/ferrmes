//! `hermes_cli.left_core_migration.rows` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.rows:_no_notice`
fn no_notice(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("")) })
}

/// `hermes_cli.left_core_migration.rows:<lambda>:185`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `hermes_cli.left_core_migration.rows:_derive_off_platforms`
fn derive_off_platforms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let moved = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    if !(world.is_true(&world.get(&row, "platform").await?).await?) {
                        continue;
                    }
                    all_1.push(world.get(&row, "platform").await?);
                }
                all_1
            })]),
        )
        .await?;
        call(world, "builtins:tuple", Args::new([list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &rows).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(if world.is_true(&world.get(&row, "own_platform_only").await?).await? { call(world, "hermes_cli.left_core_migration.rows:replace", Args::new([row.clone()]).with("off_platforms", call(world, "hermes_cli.left_core_migration.rows:_core_platforms_except", Args::new([world.get(&row, "platform").await?]).all(&moved, world).await?).await?)).await? } else { row.clone() });
}
all_4 })])).await
    })
}

/// `hermes_cli.left_core_migration.rows:legacy_bundle_toolsets`
fn legacy_bundle_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.left_core_migration.rows:LEFT_CORE")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "platform").await?).await?
                    && world.is_true(&world.get(&f, "toolsets").await?).await?
                    && (equal(
                        world,
                        &{
                            let mut shown_5 = String::new();
                            shown_5.push_str("hermes-");
                            shown_5 +=
                                &shown(world, &world.get(&f, "platform").await?, ' ', "").await?;
                            Val::from(shown_5)
                        },
                        &name,
                    )
                    .await?)
                    && (contains(world, &world.get(&f, "legacy_toolsets").await?, &name).await?))
                {
                    continue;
                }
                found_1 = Some(world.get(&f, "toolsets").await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::tuple([]),
            }
        })
    })
}

/// `hermes_cli.left_core_migration.rows:feature_in_use`
fn feature_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let feature = locals.take("feature");
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        Ok({
            let first_2 = world
                .call(
                    &feature,
                    "in_use",
                    Args::new([home.clone()]).with("process_env", process_env.clone()),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = world.get(&feature, "hosts").await?;
                        if world.is_true(&first_1).await? {
                            call(
                                world,
                                "hermes_cli.left_core_migration.rows:routes_at_hosts",
                                Args::new([home.clone(), world.get(&feature, "hosts").await?]),
                            )
                            .await?
                        } else {
                            first_1
                        }
                    }]),
                )
                .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.left_core_migration.rows:_no_notice", no_notice),
    code!("hermes_cli.left_core_migration.rows:<lambda>:185", lambda),
    code!(
        "hermes_cli.left_core_migration.rows:_derive_off_platforms",
        derive_off_platforms
    ),
    code!(
        "hermes_cli.left_core_migration.rows:legacy_bundle_toolsets",
        legacy_bundle_toolsets
    ),
    code!(
        "hermes_cli.left_core_migration.rows:feature_in_use",
        feature_in_use
    ),
];
