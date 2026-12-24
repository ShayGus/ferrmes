//! `plugins.platforms.telegram.telegram_markdown` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2`
fn to_markdown_v2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut content = locals.take("content");
        if !world.is_true(&content).await? {
            return Ok(content.clone());
        }
        let placeholders = Shared::of(NewDict::default().done());
        let counter = Shared::of(list(vec![Val::Int(0)]));
        let ph = Shared::of(world.closure(
            "plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph",
            &[],
            to_markdown_v2_ph,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[("counter", &counter), ("placeholders", &placeholders)],
        ));
        let ph_wrap = world.closure(
            "plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph_wrap",
            &[],
            to_markdown_v2_ph_wrap,
            vec![
                Param {
                    name: "open_",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "close",
                    kind: "",
                    default: None,
                },
            ],
            &[("_ph", &ph)],
        );
        if contains(world, &content, &text("\\")).await? {
            content = call(
                world,
                "plugins.platforms.telegram.telegram_markdown:map_outside_code",
                Args::new([
                    content.clone(),
                    world
                        .look_up(
                            "plugins.platforms.telegram.telegram_markdown:normalize_latex_macros",
                        )
                        .await?,
                ]),
            )
            .await?;
        }
        let text_ = Shared::of(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_wrap_markdown_tables",
                Args::new([content.clone()]),
            )
            .await?,
        );
        let protect_fenced = world.closure(
            "plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._protect_fenced",
            &[],
            to_markdown_v2_protect_fenced,
            vec![Param {
                name: "m",
                kind: "",
                default: None,
            }],
            &[("_ph", &ph)],
        );
        text_.set(call(world, "re:sub", Args::new([text("(?m)^((?:(?!```)[^\\n])*)(```[^`\\n]*\\n)([\\s\\S]*?)(^[ \\t]*```)[ \\t]*\\r?$"), protect_fenced.clone(), text_.get()])).await?);
        text_.set(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_stash_inline_code",
                Args::new([text_.get(), ph.get()]),
            )
            .await?,
        );
        let convert_link = world.closure(
            "plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_link",
            &[],
            to_markdown_v2_convert_link,
            vec![Param {
                name: "m",
                kind: "",
                default: None,
            }],
            &[("_ph", &ph), ("text", &text_)],
        );
        text_.set(
            world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.telegram_markdown:_MD_LINK_RE")
                        .await?,
                    "sub",
                    Args::new([convert_link.clone(), text_.get()]),
                )
                .await?,
        );
        text_.set(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_stash_bare_urls",
                Args::new([text_.get(), ph.get()]),
            )
            .await?,
        );
        let convert_header = world.closure(
            "plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_header",
            &[],
            to_markdown_v2_convert_header,
            vec![Param {
                name: "m",
                kind: "",
                default: None,
            }],
            &[("_ph", &ph)],
        );
        text_.set(
            call(
                world,
                "re:sub",
                Args::new([
                    text("^#{1,6}\\s+(.+)$"),
                    convert_header.clone(),
                    text_.get(),
                ])
                .with("flags", world.look_up("re:MULTILINE").await?),
            )
            .await?,
        );
        text_.set(
            call(
                world,
                "re:sub",
                Args::new([
                    text("(?m)^\\*\\*(?=>{1,3} )"),
                    world
                        .look_up("plugins.platforms.telegram.telegram_markdown:_EXPANDABLE_QUOTE")
                        .await?,
                    text_.get(),
                ]),
            )
            .await?,
        );
        text_.set(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_resolve_emphasis",
                Args::new([
                    text_.get(),
                    ph.get(),
                    world
                        .look_up("plugins.platforms.telegram.telegram_markdown:_escape_mdv2")
                        .await?,
                ]),
            )
            .await?,
        );
        text_.set(
            call(
                world,
                "re:sub",
                Args::new([
                    text("~~(.+?)~~"),
                    world
                        .call(&ph_wrap, "__call__", Args::new([text("~"), text("~")]))
                        .await?,
                    text_.get(),
                ]),
            )
            .await?,
        );
        text_.set(
            call(
                world,
                "re:sub",
                Args::new([
                    text("\\|\\|(.+?)\\|\\|"),
                    world
                        .call(&ph_wrap, "__call__", Args::new([text("||"), text("||")]))
                        .await?,
                    text_.get(),
                ]),
            )
            .await?,
        );
        let convert_blockquote = world.closure("plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_blockquote", &[], to_markdown_v2_convert_blockquote, vec![Param { name: "m", kind: "", default: None }], &[("_ph", &ph)]);
        text_.set(call(world, "re:sub", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("^(?:");
shown_1 += &shown(world, &world.look_up("plugins.platforms.telegram.telegram_markdown:_EXPANDABLE_QUOTE").await?, ' ', "").await?;
shown_1.push_str(")?>{1,3} .+$(?:\\n>{1,3} .+$)*");
Val::from(shown_1) }, convert_blockquote.clone(), text_.get()]).with("flags", world.look_up("re:MULTILINE").await?)).await?);
        text_.set(
            world
                .call(
                    &text_.get(),
                    "replace",
                    Args::new([
                        world
                            .look_up(
                                "plugins.platforms.telegram.telegram_markdown:_EXPANDABLE_QUOTE",
                            )
                            .await?,
                        text("**"),
                    ]),
                )
                .await?,
        );
        text_.set(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
                Args::new([text_.get()]),
            )
            .await?,
        );
        let expanded = NewDict::default().done();
        let mut each_2 = Each::of(
            world,
            &world
                .call(&placeholders.get(), "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let key = part_4;
            let value = part_5;
            put_item(
                world,
                &expanded,
                &key,
                call(
                    world,
                    "plugins.platforms.telegram.telegram_markdown:_expand_placeholders",
                    Args::new([value.clone(), expanded.clone()]),
                )
                .await?,
            )
            .await?;
        }
        text_.set(
            call(
                world,
                "plugins.platforms.telegram.telegram_markdown:_expand_placeholders",
                Args::new([text_.get(), expanded.clone()]),
            )
            .await?,
        );
        let safe_parts = list(vec![]);
        let mut each_6 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([call(
                    world,
                    "re:split",
                    Args::new([text("(```[\\s\\S]*?```|`[^`\\r\\n]+`)"), text_.get()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let idx = part_8;
            let seg = part_9;
            if equal(
                world,
                &op(world, Op::Mod, &idx, &Val::Int(2)).await?,
                &Val::Int(1),
            )
            .await?
            {
                world
                    .call(&safe_parts, "append", Args::new([seg.clone()]))
                    .await?;
            } else {
                world.call(&safe_parts, "append", Args::new([call(world, "re:sub", Args::new([text("[(){}]"), world.closure("plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>.<lambda>", &[], to_markdown_v2_lambda, vec![Param { name: "m", kind: "", default: None }, Param { name: "_seg", kind: "", default: Some(seg.clone()) }], &[]), seg.clone()])).await?])).await?;
            }
        }
        world
            .call(&text(""), "join", Args::new([safe_parts.clone()]))
            .await
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph`
fn to_markdown_v2_ph(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let counter = locals.shared("counter");
        let placeholders = locals.shared("placeholders");
        let key = {
            let mut shown_1 = String::new();
            shown_1.push_str("\u{0}PH");
            shown_1 += &shown(
                world,
                &item(world, &counter.get(), &Val::Int(0)).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\u{0}");
            Val::from(shown_1)
        };
        let own_2 = counter.get();
        let index_3 = Val::Int(0);
        let new = change(
            world,
            Op::Add,
            &item(world, &own_2, &index_3).await?,
            &Val::Int(1),
        )
        .await?;
        put_item(world, &own_2, &index_3, new).await?;
        let new_4 = value.clone();
        put_item(world, &placeholders.get(), &key, new_4).await?;
        Ok(key.clone())
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph_wrap`
fn to_markdown_v2_ph_wrap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let open = locals.shared("open_");
        let close = locals.shared("close");
        let ph = locals.shared("_ph");
        Ok(world.closure("plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph_wrap.<locals>.<lambda>", &[], to_markdown_v2_ph_wrap_lambda, vec![Param { name: "m", kind: "", default: None }], &[("_ph", &ph), ("close", &close), ("open_", &open)]))
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._ph_wrap.<locals>.<lambda>`
fn to_markdown_v2_ph_wrap_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let ph = locals.shared("_ph");
        let close = locals.shared("close");
        let open = locals.shared("open_");
        Ok(world
            .call(
                &ph.get(),
                "__call__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &open.get(), ' ', "").await?;
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
                            Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &close.get(), ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?)
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._protect_fenced`
fn to_markdown_v2_protect_fenced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let ph = locals.shared("_ph");
        let prefix = world.call(&m, "group", Args::new([Val::Int(1)])).await?;
        let opening = world.call(&m, "group", Args::new([Val::Int(2)])).await?;
        let mut body = world.call(&m, "group", Args::new([Val::Int(3)])).await?;
        let closing = world.call(&m, "group", Args::new([Val::Int(4)])).await?;
        body = world
            .call(
                &world
                    .call(&body, "replace", Args::new([text("\\"), text("\\\\")]))
                    .await?,
                "replace",
                Args::new([text("`"), text("\\`")]),
            )
            .await?;
        op(
            world,
            Op::Add,
            &prefix,
            &world
                .call(
                    &ph.get(),
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &opening, &body).await?,
                        &closing,
                    )
                    .await?]),
                )
                .await?,
        )
        .await
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_link`
fn to_markdown_v2_convert_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let ph = locals.shared("_ph");
        let text_ = locals.shared("text");
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_markdown:_crosses_quote_edge",
                    Args::new([
                        text_.get(),
                        world.call(&m, "start", Args::default()).await?,
                        world.call(&m, "end", Args::default()).await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            return world.call(&m, "group", Args::new([Val::Int(0)])).await;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.telegram.telegram_markdown:link_target_renders",
                    Args::new([world.call(&m, "group", Args::new([Val::Int(2)])).await?]),
                )
                .await?,
            )
            .await?)
        {
            return world
                .call(
                    &ph.get(),
                    "__call__",
                    Args::new([call(
                        world,
                        "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
                        Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                    )
                    .await?]),
                )
                .await;
        }
        let url = world
            .call(
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                        "replace",
                        Args::new([text("\\"), text("\\\\")]),
                    )
                    .await?,
                "replace",
                Args::new([text(")"), text("\\)")]),
            )
            .await?;
        world
            .call(
                &ph.get(),
                "__call__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("[");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
                            Args::new([world.call(&m, "group", Args::new([Val::Int(1)])).await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("](");
                    shown_1 += &shown(world, &url, ' ', "").await?;
                    shown_1.push_str(")");
                    Val::from(shown_1)
                }]),
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_header`
fn to_markdown_v2_convert_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let ph = locals.shared("_ph");
        let inner = call(
            world,
            "re:sub",
            Args::new([
                text("\\*\\*(.+?)\\*\\*"),
                text("\\1"),
                world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        world
            .call(
                &ph.get(),
                "__call__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("*");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
                            Args::new([inner.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("*");
                    Val::from(shown_1)
                }]),
            )
            .await
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>._convert_blockquote`
fn to_markdown_v2_convert_blockquote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let ph = locals.shared("_ph");
        let lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                        "split",
                        Args::new([text("\n")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                all_1.push(
                    world
                        .call(&line, "split", Args::new([text(" "), Val::Int(1)]))
                        .await?,
                );
            }
            all_1
        });
        let expandable = world
            .call(
                &item(
                    world,
                    &item(world, &lines, &Val::Int(0)).await?,
                    &Val::Int(0),
                )
                .await?,
                "startswith",
                Args::new([world
                    .look_up("plugins.platforms.telegram.telegram_markdown:_EXPANDABLE_QUOTE")
                    .await?]),
            )
            .await?;
        let new_4 = world
            .call(
                &item(
                    world,
                    &item(world, &lines, &Val::Int(0)).await?,
                    &Val::Int(0),
                )
                .await?,
                "replace",
                Args::new([
                    world
                        .look_up("plugins.platforms.telegram.telegram_markdown:_EXPANDABLE_QUOTE")
                        .await?,
                    text("**"),
                ]),
            )
            .await?;
        put_item(
            world,
            &item(world, &lines, &Val::Int(0)).await?,
            &Val::Int(0),
            new_4,
        )
        .await?;
        let last = if world.is_true(&expandable).await?
            && world
                .is_true(
                    &world
                        .call(
                            &item(
                                world,
                                &item(world, &lines, &Val::Int(-1)).await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "endswith",
                            Args::new([text("||")]),
                        )
                        .await?,
                )
                .await?
        {
            op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                &Val::Int(1),
            )
            .await?
        } else {
            Val::Int(-1)
        };
        world.call(&text("\n"), "join", Args::new([list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &call(world, "builtins:enumerate", Args::new([lines.clone()])).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let [part_8, part_9] = unpack(world, &thing_7).await?;
let i = part_8;
let [part_10, part_11] = unpack(world, &part_9).await?;
let p = part_10;
let c = part_11;
all_5.push(world.call(&ph.get(), "__call__", Args::new([if equal(world, &i, &last).await? { { let mut shown_12 = String::new();
shown_12 += &shown(world, &p, ' ', "").await?;
shown_12.push_str(" ");
shown_12 += &shown(world, &call(world, "plugins.platforms.telegram.telegram_markdown:_escape_mdv2", Args::new([item(world, &c, &slice(world, Val::None, Val::Int(-2), Val::None).await?).await?])).await?, ' ', "").await?;
shown_12.push_str("||");
Val::from(shown_12) } } else { { let mut shown_13 = String::new();
shown_13 += &shown(world, &p, ' ', "").await?;
shown_13.push_str(" ");
shown_13 += &shown(world, &call(world, "plugins.platforms.telegram.telegram_markdown:_escape_mdv2", Args::new([c.clone()])).await?, ' ', "").await?;
Val::from(shown_13) } }])).await?);
}
all_5 })])).await
    })
}

/// `plugins.platforms.telegram.telegram_markdown:to_markdown_v2.<locals>.<lambda>`
fn to_markdown_v2_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let m = locals.take("m");
        let seg = locals.take("_seg");
        Ok(call(
            world,
            "plugins.platforms.telegram.telegram_markdown:_escape_bare_bracket",
            Args::new([m.clone(), seg.clone()]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_markdown:to_markdown_v2",
    to_markdown_v2
)];
