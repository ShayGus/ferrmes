//! `plugins.platforms.whatsapp_cloud.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._entry_matches`
fn whats_app_cloud_adapter_entry_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut entries = locals.take("entries");
        let mut target = locals.take("target");
        entries = call(
            world,
            "builtins:set",
            Args::new([{
                let first_1 = entries.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        target = world
            .call(
                &call(world, "builtins:str", Args::new([target.clone()])).await?,
                "strip",
                Args::default(),
            )
            .await?;
        let normalized = world
            .call(&this, "_normalize_allow_ids", Args::new([entries.clone()]))
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("plugins.platforms.whatsapp_cloud.adapter:_BSUID_RE")
                            .await?,
                        "fullmatch",
                        Args::new([target.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(
                (contains(world, &normalized, &target).await?)
                    || (contains(world, &normalized, &text("*")).await?),
            ));
        }
        Ok({
            let first_2 = Val::Bool(
                contains(
                    world,
                    &normalized,
                    &world
                        .call(&this, "_normalize_allow_id", Args::new([target.clone()]))
                        .await?,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(
                        &call(
                            world,
                            "builtins:super",
                            Args::new([
                                world.class_value(
                                    "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter",
                                ),
                                this.clone(),
                            ]),
                        )
                        .await?,
                        "_entry_matches",
                        Args::new([entries.clone(), target.clone()]),
                    )
                    .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.whatsapp_cloud.adapter:WhatsAppCloudAdapter._entry_matches",
    whats_app_cloud_adapter_entry_matches
)];
