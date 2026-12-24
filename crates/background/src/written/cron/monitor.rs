//! `cron.monitor` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.monitor:_snapshot_path`
fn snapshot_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let job_output_dir = world.look_up("cron.jobs:_job_output_dir").await?;
        op(
            world,
            Op::Div,
            &world
                .call(&job_output_dir, "__call__", Args::new([job_id.clone()]))
                .await?,
            &world.look_up("cron.monitor:_SNAPSHOT_FILENAME").await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!("cron.monitor:_snapshot_path", snapshot_path)];
