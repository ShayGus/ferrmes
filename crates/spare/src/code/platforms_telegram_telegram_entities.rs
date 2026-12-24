//! `plugins.platforms.telegram.telegram_entities` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_entities:rich_message_text`
fn rich_message_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let skip_code = locals.take("skip_code");
        let urls = locals.take("urls");
        let mut rich = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("rich_message"), Val::None]),
        )
        .await?;
        let mut kwargs = Val::None;
        if rich.is_none()
            && world
                .is_instance(
                    &{
                        kwargs = call(
                            world,
                            "builtins:getattr",
                            Args::new([message.clone(), text("api_kwargs"), Val::None]),
                        )
                        .await?;
                        kwargs.clone()
                    },
                    &world
                        .look_up("plugins.platforms.telegram.telegram_entities:Mapping")
                        .await?,
                )
                .await?
        {
            rich = world
                .call(&kwargs, "get", Args::new([text("rich_message")]))
                .await?;
        }
        if !(world
            .is_instance(
                &rich,
                &world
                    .look_up("plugins.platforms.telegram.telegram_entities:Mapping")
                    .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        world
            .call(
                &world
                    .call(
                        &text("\n"),
                        "join",
                        Args::new([call(
                            world,
                            "plugins.platforms.telegram.telegram_entities:_rich_lines",
                            Args::new([world
                                .call(&rich, "get", Args::new([text("blocks")]))
                                .await?])
                            .with("skip_code", skip_code.clone())
                            .with(
                                "urls",
                                if urls.is_none() {
                                    Val::Bool(!world.is_true(&skip_code).await?)
                                } else {
                                    urls.clone()
                                },
                            ),
                        )
                        .await?]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_entities:rich_message_text",
    rich_message_text
)];
