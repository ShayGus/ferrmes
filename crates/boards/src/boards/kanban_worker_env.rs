//! `hermes_cli.kanban_worker_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_worker_env:worker_client_env`
fn worker_client_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let assignee_home = locals.take("assignee_home");
        let deployment_env_names = world
            .look_up("hermes_cli.config_backend:deployment_env_names")
            .await?;
        let strip_launch_profile_env = world
            .look_up("terminal_backends.local:strip_launch_profile_env")
            .await?;
        let host = world
            .call(
                &strip_launch_profile_env,
                "__call__",
                Args::new([
                    call(world, "builtins:dict", Args::new([env.clone()])).await?,
                    assignee_home.clone(),
                ]),
            )
            .await?;
        let names = op(
            world,
            Op::Or,
            &world
                .look_up("hermes_cli.kanban_worker_env:_HOST_NAMES")
                .await?,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&deployment_env_names, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let name = thing_3;
                    all_1.push(world.call(&name, "upper", Args::default()).await?);
                }
                all_1
            })
            .await?,
        )
        .await?;
        Ok({
            let new_4 = NewDict::default();
            let mut each_5 =
                Each::of(world, &world.call(&host, "items", Args::default()).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let k = part_7;
                let v = part_8;
                if !((contains(
                    world,
                    &names,
                    &world.call(&k, "upper", Args::default()).await?,
                )
                .await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&k, "upper", Args::default()).await?,
                                    "startswith",
                                    Args::new([world
                                        .look_up("hermes_cli.kanban_worker_env:_HOST_PREFIXES")
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_4.put(k.clone(), v.clone());
            }
            new_4.done()
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.kanban_worker_env:worker_client_env",
    worker_client_env
)];
