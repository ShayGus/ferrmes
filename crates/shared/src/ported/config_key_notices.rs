//! `hermes_cli.config_key_notices` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_key_notices:unknown_subkey_refusal`
fn unknown_subkey_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let suggestion = locals.take("suggestion");
        let lines = list(vec![
            call(
                world,
                "hermes_cli.config_key_notices:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("✗ '");
                        shown_1 += &shown(world, &key, ' ', "").await?;
                        shown_1.push_str("' is not a recognized config key — nothing was written.");
                        Val::from(shown_1)
                    },
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.config_key_notices:Colors")
                                .await?,
                            "RED",
                        )
                        .await?,
                ]),
            )
            .await?,
        ]);
        if world.is_true(&suggestion).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.config_key_notices:color",
                        Args::new([
                            {
                                let mut shown_2 = String::new();
                                shown_2.push_str("  Did you mean: ");
                                shown_2 += &shown(world, &suggestion, ' ', "").await?;
                                Val::from(shown_2)
                            },
                            world
                                .get(
                                    &world
                                        .look_up("hermes_cli.config_key_notices:Colors")
                                        .await?,
                                    "YELLOW",
                                )
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([call(world, "hermes_cli.config_key_notices:color", Args::new([text("  (Custom top-level keys are supported; use --force to write this path anyway.)"), world.get(&world.look_up("hermes_cli.config_key_notices:Colors").await?, "DIM").await?])).await?])).await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.config_key_notices:unknown_subkey_refusal",
    unknown_subkey_refusal
)];
