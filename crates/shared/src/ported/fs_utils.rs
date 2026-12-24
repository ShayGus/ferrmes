//! `hermes_cli.fs_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.fs_utils:rmtree_force`
fn rmtree_force(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let onerror = world.closure(
            "hermes_cli.fs_utils:rmtree_force.<locals>._onerror",
            &[],
            rmtree_force_onerror,
            vec![
                Param {
                    name: "func",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "p",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "_exc_info",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        call(
            world,
            "shutil:rmtree",
            Args::new([path.clone()]).with("onerror", onerror.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.fs_utils:rmtree_force.<locals>._onerror`
fn rmtree_force_onerror(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let func = locals.take("func");
        let p = locals.take("p");
        let mut done_1 = block(async {
            call(
                world,
                "os:chmod",
                Args::new([p.clone(), world.look_up("stat:S_IWRITE").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        done_1?;
        world
            .call(&func, "__call__", Args::new([p.clone()]))
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("hermes_cli.fs_utils:rmtree_force", rmtree_force)];
