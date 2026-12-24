//! `hermes_cli.worktree_sweep` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.worktree_sweep:pinned_now`
fn pinned_now(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let ops = world.look_up("hermes_cli.worktree_ops").await?;
        let pin_reason = world
            .look_up("agent.subagents.resumable:pin_reason")
            .await?;
        world
            .call(
                &pin_reason,
                "__call__",
                Args::new([
                    path.clone(),
                    world.call(&ops, "resumable_pins", Args::default()).await?,
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!("hermes_cli.worktree_sweep:pinned_now", pinned_now)];
