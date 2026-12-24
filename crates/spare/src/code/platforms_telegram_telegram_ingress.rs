//! `plugins.platforms.telegram.telegram_ingress` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_ingress:venue_lines`
fn venue_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let venue = locals.take("venue");
        let lines = list(vec![]);
        if !world.is_true(&venue).await? {
            return Ok(lines.clone());
        }
        let mut title = Val::None;
        if world
            .is_true(&{
                title = call(
                    world,
                    "builtins:getattr",
                    Args::new([venue.clone(), text("title"), Val::None]),
                )
                .await?;
                title.clone()
            })
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.telegram_ingress:inert_references",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("Venue: ");
                            shown_1 += &shown(world, &title, ' ', "").await?;
                            Val::from(shown_1)
                        }]),
                    )
                    .await?]),
                )
                .await?;
        }
        let mut address = Val::None;
        if world
            .is_true(&{
                address = call(
                    world,
                    "builtins:getattr",
                    Args::new([venue.clone(), text("address"), Val::None]),
                )
                .await?;
                address.clone()
            })
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.telegram_ingress:inert_references",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("Address: ");
                            shown_2 += &shown(world, &address, ' ', "").await?;
                            Val::from(shown_2)
                        }]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_ingress:venue_lines",
    venue_lines
)];
