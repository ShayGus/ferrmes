//! `tui_gateway.methods_prompt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `tui_gateway.methods_prompt:_queue_attached_media`
fn queue_attached_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let media_path = locals.take("media_path");
        let kind = locals.take("kind");
        let extra = locals.take("extra");
        world
            .call(
                &world
                    .call(
                        &session,
                        "setdefault",
                        Args::new([text("attached_media"), list(vec![])]),
                    )
                    .await?,
                "append",
                Args::new([call(world, "builtins:str", Args::new([media_path.clone()])).await?]),
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("attached"), Val::Bool(true));
            new_1.put(text("kind"), kind.clone());
            new_1.put(
                text("path"),
                call(world, "builtins:str", Args::new([media_path.clone()])).await?,
            );
            new_1.put(text("name"), world.get(&media_path, "name").await?);
            new_1.put(
                text("count"),
                call(
                    world,
                    "builtins:len",
                    Args::new([item(world, &session, &text("attached_media")).await?]),
                )
                .await?,
            );
            new_1.all(&extra, world).await?;
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "tui_gateway.methods_prompt:_queue_attached_media",
    queue_attached_media
)];
