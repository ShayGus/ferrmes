//! `plugins.platforms.telegram.telegram_resolved_prompt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_resolved_prompt:edit_keeping_prompt`
fn edit_keeping_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let query = locals.take("query");
        let decision = locals.take("decision");
        let badrequest = world.look_up("telegram.error:BadRequest").await?;
        let networkerror = world.look_up("telegram.error:NetworkError").await?;
        let mut body = if world.is_true(&world.get(&query, "message").await?).await? {
            call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&query, "message").await?,
                    text("text_html"),
                    Val::None,
                ]),
            )
            .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&body, &world.name("builtins:str")?)
            .await?
            && world.is_true(&body).await?
        {
            body = world
                .call(
                    &body,
                    "replace",
                    Args::new([
                        world
                            .call(&adapter, "_ea_deadline_line", Args::default())
                            .await?,
                        text(""),
                    ]),
                )
                .await?;
            let mut done_1 = block(async {
                world
                    .wait(
                        world
                            .call(
                                &query,
                                "edit_message_text",
                                Args::default()
                                    .with("text", {
                                        let mut shown_2 = String::new();
                                        shown_2 += &shown(world, &body, ' ', "").await?;
                                        shown_2.push_str("\n\n— ");
                                        shown_2 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "html:escape",
                                                Args::new([decision.clone()]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_2)
                                    })
                                    .with("parse_mode", text("HTML"))
                                    .with("reply_markup", Val::None),
                            )
                            .await?,
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_3) = &done_1 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &badrequest).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_3, &networkerror).await? {
                    let exc = Val::from(error_3.clone());
                    done_1 = block(async {
world.call(&world.look_up("plugins.platforms.telegram.telegram_resolved_prompt:logger").await?, "debug", Args::new([text("Telegram resolved-prompt edit failed: %s"), exc.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .wait(
                world
                    .call(
                        &adapter,
                        "_edit_md_quiet",
                        Args::new([query.clone(), decision.clone()]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_resolved_prompt:edit_keeping_prompt",
    edit_keeping_prompt
)];
