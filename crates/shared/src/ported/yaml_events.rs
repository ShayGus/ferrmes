//! `ruamel.yaml.events` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.events:CommentCheck`
fn comment_check(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `ruamel.yaml.events:Event.__init__`
fn event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let mut comment = locals.take("comment");
        world.set(&this, "start_mark", start_mark.clone()).await?;
        world.set(&this, "end_mark", end_mark.clone()).await?;
        if is_same(
            &comment,
            &world.look_up("ruamel.yaml.events:CommentCheck").await?,
        ) {
            comment = Val::None;
        }
        world.set(&this, "comment", comment.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:Event.__repr__`
fn event_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut arguments = Val::None;
        if true {
            arguments = list(vec![]);
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([this.clone(), text("value")]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &arguments,
                        "append",
                        Args::new([call(
                            world,
                            "builtins:repr",
                            Args::new([world.get(&this, "value").await?]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            let mut each_1 = Each::of(
                world,
                &list(vec![
                    text("anchor"),
                    text("tag"),
                    text("implicit"),
                    text("flow_style"),
                    text("style"),
                ]),
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                let v = call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), key.clone(), Val::None]),
                )
                .await?;
                if !v.is_none() {
                    world
                        .call(
                            &arguments,
                            "append",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(world, &key, 's', "").await?;
                                shown_3.push_str("=");
                                shown_3 += &shown(world, &v, 'r', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?;
                }
            }
            if !contains(
                world,
                &list(vec![
                    Val::None,
                    world.look_up("ruamel.yaml.events:CommentCheck").await?,
                ]),
                &world.get(&this, "comment").await?,
            )
            .await?
            {
                world
                    .call(
                        &arguments,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("comment=");
                            shown_4 +=
                                &shown(world, &world.get(&this, "comment").await?, 'r', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
            }
            if world
                .is_true(&world.look_up("ruamel.yaml.events:SHOW_LINES").await?)
                .await?
            {
                world
                    .call(
                        &arguments,
                        "append",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("(");
                            shown_5 +=
                                &shown(world, &world.get(&this, "start_mark.line").await?, ' ', "")
                                    .await?;
                            shown_5.push_str(":");
                            shown_5 += &shown(
                                world,
                                &world.get(&this, "start_mark.column").await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str("/");
                            shown_5 +=
                                &shown(world, &world.get(&this, "end_mark.line").await?, ' ', "")
                                    .await?;
                            shown_5.push_str(":");
                            shown_5 +=
                                &shown(world, &world.get(&this, "end_mark.column").await?, ' ', "")
                                    .await?;
                            shown_5.push_str(")");
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
            }
            arguments = world
                .call(&text(", "), "join", Args::new([arguments.clone()]))
                .await?;
        } else {
            let attributes = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &list(vec![
                        text("anchor"),
                        text("tag"),
                        text("implicit"),
                        text("value"),
                        text("flow_style"),
                        text("style"),
                    ]),
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let key_2 = thing_8;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "builtins:hasattr",
                                Args::new([this.clone(), key_2.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_6.push(key_2.clone());
                }
                all_6
            });
            arguments = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(world, &attributes).await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let key_2 = thing_11;
                            all_9.push({
                                let mut shown_12 = String::new();
                                shown_12 += &shown(world, &key_2, 's', "").await?;
                                shown_12.push_str("=");
                                shown_12 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([this.clone(), key_2.clone()]),
                                    )
                                    .await?,
                                    'r',
                                    "",
                                )
                                .await?;
                                Val::from(shown_12)
                            });
                        }
                        all_9
                    })]),
                )
                .await?;
            if !contains(
                world,
                &list(vec![
                    Val::None,
                    world.look_up("ruamel.yaml.events:CommentCheck").await?,
                ]),
                &world.get(&this, "comment").await?,
            )
            .await?
            {
                arguments = change(world, Op::Add, &arguments, &{
                    let mut shown_13 = String::new();
                    shown_13.push_str(", comment=");
                    shown_13 += &shown(world, &world.get(&this, "comment").await?, 'r', "").await?;
                    Val::from(shown_13)
                })
                .await?;
            }
        }
        Ok({
            let mut shown_14 = String::new();
            shown_14 += &shown(
                world,
                &world.get(&this, "__class__.__name__").await?,
                's',
                "",
            )
            .await?;
            shown_14.push_str("(");
            shown_14 += &shown(world, &arguments, 's', "").await?;
            shown_14.push_str(")");
            Val::from(shown_14)
        })
    })
}

/// `ruamel.yaml.events:Event.compact_repr`
fn event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.events:NodeEvent.__init__`
fn node_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:Event").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "anchor", anchor.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:CollectionStartEvent.__init__`
fn collection_start_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let tag = locals.take("tag");
        let implicit = locals.take("implicit");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let flow_style = locals.take("flow_style");
        let comment = locals.take("comment");
        let nr_items = locals.take("nr_items");
        world
            .call(
                &world.look_up("ruamel.yaml.events:NodeEvent").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    anchor.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "ctag", tag.clone()).await?;
        world.set(&this, "implicit", implicit.clone()).await?;
        world.set(&this, "flow_style", flow_style.clone()).await?;
        world.set(&this, "nr_items", nr_items.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:CollectionStartEvent.tag`
fn collection_start_event_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.get(&this, "ctag").await?.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:str",
                Args::new([world.get(&this, "ctag").await?]),
            )
            .await?
        })
    })
}

/// `ruamel.yaml.events:StreamStartEvent.__init__`
fn stream_start_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let encoding = locals.take("encoding");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:Event").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "encoding", encoding.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:DocumentStartEvent.__init__`
fn document_start_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let explicit = locals.take("explicit");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:Event").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "explicit", explicit.clone()).await?;
        world.set(&this, "version", version.clone()).await?;
        world.set(&this, "tags", tags.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:DocumentStartEvent.compact_repr`
fn document_start_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start = if world.is_true(&world.get(&this, "explicit").await?).await? {
            text(" ---")
        } else {
            text("")
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_1 += &shown(world, &start, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.events:DocumentEndEvent.__init__`
fn document_end_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let explicit = locals.take("explicit");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:Event").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "explicit", explicit.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:DocumentEndEvent.compact_repr`
fn document_end_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let end = if world.is_true(&world.get(&this, "explicit").await?).await? {
            text(" ...")
        } else {
            text("")
        };
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_1 += &shown(world, &end, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.events:AliasEvent.__init__`
fn alias_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let style = locals.take("style");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:NodeEvent").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    anchor.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "style", style.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:AliasEvent.compact_repr`
fn alias_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_1.push_str(" *");
            shown_1 += &shown(world, &world.get(&this, "anchor").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.events:ScalarEvent.__init__`
fn scalar_event_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let tag = locals.take("tag");
        let implicit = locals.take("implicit");
        let value = locals.take("value");
        let start_mark = locals.take("start_mark");
        let end_mark = locals.take("end_mark");
        let style = locals.take("style");
        let comment = locals.take("comment");
        world
            .call(
                &world.look_up("ruamel.yaml.events:NodeEvent").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    anchor.clone(),
                    start_mark.clone(),
                    end_mark.clone(),
                    comment.clone(),
                ]),
            )
            .await?;
        world.set(&this, "ctag", tag.clone()).await?;
        world.set(&this, "implicit", implicit.clone()).await?;
        world.set(&this, "value", value.clone()).await?;
        world.set(&this, "style", style.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:ScalarEvent.tag`
fn scalar_event_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(if world.get(&this, "ctag").await?.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:str",
                Args::new([world.get(&this, "ctag").await?]),
            )
            .await?
        })
    })
}

/// `ruamel.yaml.events:ScalarEvent.tag.setter`
fn scalar_event_tag_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut val = locals.take("val");
        if world
            .is_instance(&val, &world.name("builtins:str")?)
            .await?
        {
            val = call(
                world,
                "ruamel.yaml.events:Tag",
                Args::default().with("suffix", val.clone()),
            )
            .await?;
        }
        world.set(&this, "ctag", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.events:ScalarEvent.compact_repr`
fn scalar_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let style = if world.get(&this, "style").await?.is_none() {
            text(":")
        } else {
            world.get(&this, "style").await?
        };
        let anchor = if world.is_true(&world.get(&this, "anchor").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("&");
                shown_1 += &shown(world, &world.get(&this, "anchor").await?, ' ', "").await?;
                shown_1.push_str(" ");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let tag = if world.is_true(&world.get(&this, "tag").await?).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("<");
                shown_2 += &shown(world, &world.get(&this, "tag").await?, 's', "").await?;
                shown_2.push_str("> ");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        let mut value = world.get(&this, "value").await?;
        let mut each_3 = Each::of(
            world,
            &list(vec![
                Val::tuple([text("\\"), text("\\\\")]),
                Val::tuple([text("\t"), text("\\t")]),
                Val::tuple([text("\n"), text("\\n")]),
                Val::tuple([text("\u{7}"), text("")]),
                Val::tuple([text("\r"), text("\\r")]),
                Val::tuple([text("\u{8}"), text("\\b")]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let ch = part_5;
            let rep = part_6;
            value = world
                .call(&value, "replace", Args::new([ch.clone(), rep.clone()]))
                .await?;
        }
        Ok({
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_7.push_str(" ");
            shown_7 += &shown(world, &anchor, ' ', "").await?;
            shown_7 += &shown(world, &tag, ' ', "").await?;
            shown_7 += &shown(world, &style, ' ', "").await?;
            shown_7 += &shown(world, &value, ' ', "").await?;
            Val::from(shown_7)
        })
    })
}

/// `ruamel.yaml.events:SequenceStartEvent.compact_repr`
fn sequence_start_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let flow = if world
            .is_true(&world.get(&this, "flow_style").await?)
            .await?
        {
            text(" []")
        } else {
            text("")
        };
        let anchor = if world.is_true(&world.get(&this, "anchor").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" &");
                shown_1 += &shown(world, &world.get(&this, "anchor").await?, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let tag = if world.is_true(&world.get(&this, "tag").await?).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" <");
                shown_2 += &shown(world, &world.get(&this, "tag").await?, 's', "").await?;
                shown_2.push_str(">");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_3 += &shown(world, &flow, ' ', "").await?;
            shown_3 += &shown(world, &anchor, ' ', "").await?;
            shown_3 += &shown(world, &tag, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `ruamel.yaml.events:MappingStartEvent.compact_repr`
fn mapping_start_event_compact_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let flow = if world
            .is_true(&world.get(&this, "flow_style").await?)
            .await?
        {
            text(" {}")
        } else {
            text("")
        };
        let anchor = if world.is_true(&world.get(&this, "anchor").await?).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" &");
                shown_1 += &shown(world, &world.get(&this, "anchor").await?, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        let tag = if world.is_true(&world.get(&this, "tag").await?).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" <");
                shown_2 += &shown(world, &world.get(&this, "tag").await?, 's', "").await?;
                shown_2.push_str(">");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&this, "crepr").await?, ' ', "").await?;
            shown_3 += &shown(world, &flow, ' ', "").await?;
            shown_3 += &shown(world, &anchor, ' ', "").await?;
            shown_3 += &shown(world, &tag, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.events:CommentCheck", comment_check),
    code!("ruamel.yaml.events:Event.__init__", event_init),
    code!("ruamel.yaml.events:Event.__repr__", event_repr),
    code!("ruamel.yaml.events:Event.compact_repr", event_compact_repr),
    code!("ruamel.yaml.events:NodeEvent.__init__", node_event_init),
    code!(
        "ruamel.yaml.events:CollectionStartEvent.__init__",
        collection_start_event_init
    ),
    code!(
        "ruamel.yaml.events:CollectionStartEvent.tag",
        collection_start_event_tag
    ),
    code!(
        "ruamel.yaml.events:StreamStartEvent.__init__",
        stream_start_event_init
    ),
    code!(
        "ruamel.yaml.events:DocumentStartEvent.__init__",
        document_start_event_init
    ),
    code!(
        "ruamel.yaml.events:DocumentStartEvent.compact_repr",
        document_start_event_compact_repr
    ),
    code!(
        "ruamel.yaml.events:DocumentEndEvent.__init__",
        document_end_event_init
    ),
    code!(
        "ruamel.yaml.events:DocumentEndEvent.compact_repr",
        document_end_event_compact_repr
    ),
    code!("ruamel.yaml.events:AliasEvent.__init__", alias_event_init),
    code!(
        "ruamel.yaml.events:AliasEvent.compact_repr",
        alias_event_compact_repr
    ),
    code!("ruamel.yaml.events:ScalarEvent.__init__", scalar_event_init),
    code!("ruamel.yaml.events:ScalarEvent.tag", scalar_event_tag),
    code!(
        "ruamel.yaml.events:ScalarEvent.tag.setter",
        scalar_event_tag_setter
    ),
    code!(
        "ruamel.yaml.events:ScalarEvent.compact_repr",
        scalar_event_compact_repr
    ),
    code!(
        "ruamel.yaml.events:SequenceStartEvent.compact_repr",
        sequence_start_event_compact_repr
    ),
    code!(
        "ruamel.yaml.events:MappingStartEvent.compact_repr",
        mapping_start_event_compact_repr
    ),
];
