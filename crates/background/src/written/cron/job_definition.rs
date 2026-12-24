//! `cron.job_definition` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.job_definition:_retired_draft`
fn retired_draft(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let draft_id = locals.take("draft_id");
        let key = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world.call(&draft_id, "encode", Args::default()).await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        op(
            world,
            Op::Div,
            &world
                .get(
                    &call(
                        world,
                        "cron.job_definition:_current_cron_store",
                        Args::default(),
                    )
                    .await?,
                    "cron_dir",
                )
                .await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str(".retired-draft-");
                shown_1 += &shown(world, &key, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!("cron.job_definition:_retired_draft", retired_draft)];
