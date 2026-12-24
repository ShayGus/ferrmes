//! `hermes_cli.config_version_stamp` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_version_stamp:newer_stamp_message`
fn newer_stamp_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let latest = {
            let first_1 = call(
                world,
                "hermes_cli.config_version_stamp:_coerce_config_version",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_version_stamp:DEFAULT_CONFIG")
                            .await?,
                        "get",
                        Args::new([text("_config_version"), Val::Int(1)]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(1)
            }
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("config.yaml is at version ");
            shown_2 += &shown(world, &stamp, ' ', "").await?;
            shown_2.push_str(", written by a newer Hermes (this build knows up to ");
            shown_2 += &shown(world, &latest, ' ', "").await?;
            shown_2.push_str("). No migration runs on it, so this build does not rewrite settings the newer one wrote. Update Hermes to migrate it.");
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.config_version_stamp:newer_stamp_message",
    newer_stamp_message
)];
