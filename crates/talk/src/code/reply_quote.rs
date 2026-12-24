//! `agent.reply_quote` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.reply_quote:_neutralize_markers`
fn neutralize_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut text_ = locals.take("text");
        let mut each_1 =
            Each::of(world, &world.look_up("agent.reply_quote:_MARKERS").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let marker = thing_2;
            text_ = world
                .call(
                    &text_,
                    "replace",
                    Args::new([
                        marker.clone(),
                        world
                            .call(
                                &world
                                    .call(&marker, "replace", Args::new([text("["), text("(")]))
                                    .await?,
                                "replace",
                                Args::new([text("]"), text(")")]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok(text_.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.reply_quote:_neutralize_markers",
    neutralize_markers
)];
