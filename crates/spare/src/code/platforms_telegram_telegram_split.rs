//! `plugins.platforms.telegram.telegram_split` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_split:reply_message_count`
fn reply_message_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let content = locals.take("content");
        let metadata = locals.take("metadata");
        let utf16_len = world.look_up("gateway.platforms.base:utf16_len").await?;
        let rich_part_count = world
            .look_up("plugins.platforms.telegram.rich_parts:rich_part_count")
            .await?;
        let parts = world
            .call(
                &rich_part_count,
                "__call__",
                Args::new([adapter.clone(), content.clone(), metadata.clone()]),
            )
            .await?;
        if !parts.is_none() {
            return Ok(parts.clone());
        }
        let limit = world.get(&adapter, "MAX_MESSAGE_LENGTH").await?;
        let formatted = world
            .call(&adapter, "format_message", Args::new([content.clone()]))
            .await?;
        let size = world
            .call(&utf16_len, "__call__", Args::new([formatted.clone()]))
            .await?;
        if ordered(world, &size, &limit, std::cmp::Ordering::is_le).await? {
            return Ok(Val::Int(1));
        }
        call(
            world,
            "builtins:len",
            Args::new([world
                .call(
                    &adapter,
                    "truncate_message",
                    Args::new([formatted.clone(), limit.clone()]).with("len_fn", utf16_len.clone()),
                )
                .await?]),
        )
        .await
    })
}

/// `plugins.platforms.telegram.telegram_split:send_reply_document`
fn send_reply_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.shared("adapter");
        let chat_id = locals.shared("chat_id");
        let file_path = locals.shared("file_path");
        let caption = locals.shared("caption");
        let file_name = locals.shared("file_name");
        let reply_to = locals.shared("reply_to");
        let metadata = locals.shared("metadata");
        let sendresult = Shared::of(world.look_up("gateway.platforms.base:SendResult").await?);
        let flood_stage = Shared::of(
            world
                .look_up("plugins.platforms.telegram.telegram_media_flood:_FLOOD_STAGE")
                .await?,
        );
        let build = Shared::of(world.closure(
            "plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.build",
            &[],
            send_reply_document_build,
            vec![Param {
                name: "handle",
                kind: "",
                default: None,
            }],
            &[
                ("adapter", &adapter),
                ("caption", &caption),
                ("file_name", &file_name),
                ("file_path", &file_path),
            ],
        ));
        let failed = Shared::of(world.closure(
            "plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.failed",
            &["async"],
            send_reply_document_failed,
            vec![Param {
                name: "error",
                kind: "",
                default: None,
            }],
            &[("SendResult", &sendresult)],
        ));
        let redo = Shared::of(Val::None);
        redo.set(world.closure(
            "plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.redo",
            &["async"],
            send_reply_document_redo,
            vec![Param {
                name: "path",
                kind: "",
                default: None,
            }],
            &[
                ("SendResult", &sendresult),
                ("_FLOOD_STAGE", &flood_stage),
                ("adapter", &adapter),
                ("build", &build),
                ("chat_id", &chat_id),
                ("failed", &failed),
                ("file_path", &file_path),
                ("metadata", &metadata),
                ("redo", &redo),
                ("reply_to", &reply_to),
            ],
        ));
        world
            .wait(
                world
                    .call(&redo.get(), "__call__", Args::new([Val::None]))
                    .await?,
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.build`
fn send_reply_document_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        let adapter = locals.shared("adapter");
        let caption = locals.shared("caption");
        let file_name = locals.shared("file_name");
        let file_path = locals.shared("file_path");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("document"), handle.clone());
            new_1.put(text("filename"), {
                let first_2 = file_name.get();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    item(
                        world,
                        &world
                            .call(
                                &file_path.get(),
                                "rsplit",
                                Args::new([text("/"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?
                }
            });
            new_1.put(
                text("caption"),
                world
                    .call(&adapter.get(), "_caption_1024", Args::new([caption.get()]))
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.failed`
fn send_reply_document_failed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let sendresult = locals.shared("SendResult");
        world
            .call(
                &sendresult.get(),
                "__call__",
                Args::default().with("success", Val::Bool(false)).with(
                    "error",
                    call(world, "builtins:str", Args::new([error.clone()])).await?,
                ),
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_split:send_reply_document.<locals>.redo`
fn send_reply_document_redo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let sendresult = locals.shared("SendResult");
        let flood_stage = locals.shared("_FLOOD_STAGE");
        let adapter = locals.shared("adapter");
        let build = locals.shared("build");
        let chat_id = locals.shared("chat_id");
        let failed = locals.shared("failed");
        let file_path = locals.shared("file_path");
        let metadata = locals.shared("metadata");
        let redo = locals.shared("redo");
        let reply_to = locals.shared("reply_to");
        if ordered(
            world,
            &world
                .call(&flood_stage.get(), "get", Args::default())
                .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return world
                .call(
                    &sendresult.get(),
                    "__call__",
                    Args::default()
                        .with("success", Val::Bool(false))
                        .with("error", text("long reply file superseded by messages")),
                )
                .await;
        }
        world
            .wait(
                world
                    .call(
                        &adapter.get(),
                        "_send_local_file",
                        Args::new([
                            text("File"),
                            {
                                let first_1 = path.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    file_path.get()
                                }
                            },
                            chat_id.get(),
                            reply_to.get(),
                            metadata.get(),
                            text("document"),
                            build.get(),
                            failed.get(),
                        ])
                        .with("redo", redo.get())
                        .with("source", file_path.get()),
                    )
                    .await?,
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.telegram_split:reply_message_count",
        reply_message_count
    ),
    code!(
        "plugins.platforms.telegram.telegram_split:send_reply_document",
        send_reply_document
    ),
];
