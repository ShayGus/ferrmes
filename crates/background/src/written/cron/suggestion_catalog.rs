//! `cron.suggestion_catalog` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.suggestion_catalog:seed_catalog_suggestions`
fn seed_catalog_suggestions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut add_fn = locals.take("add_fn");
        let keys = locals.take("keys");
        if add_fn.is_none() {
            add_fn = world.look_up("cron.suggestions:add_suggestion").await?;
        }
        let wanted = if world.is_true(&keys).await? {
            call(world, "builtins:set", Args::new([keys.clone()])).await?
        } else {
            Val::None
        };
        let created = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world.look_up("cron.suggestion_catalog:CATALOG").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if !wanted.is_none()
                && (!contains(world, &wanted, &world.get(&entry, "key").await?).await?)
            {
                continue;
            }
            let rec = world
                .call(
                    &add_fn,
                    "__call__",
                    Args::default()
                        .with("title", world.get(&entry, "title").await?)
                        .with("description", world.get(&entry, "description").await?)
                        .with("source", text("catalog"))
                        .with(
                            "job_spec",
                            call(
                                world,
                                "builtins:dict",
                                Args::new([world.get(&entry, "job_spec").await?]),
                            )
                            .await?,
                        )
                        .with("dedup_key", world.get(&entry, "key").await?),
                )
                .await?;
            if !rec.is_none() {
                world
                    .call(&created, "append", Args::new([rec.clone()]))
                    .await?;
            }
        }
        Ok(created.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.suggestion_catalog:seed_catalog_suggestions",
    seed_catalog_suggestions
)];
