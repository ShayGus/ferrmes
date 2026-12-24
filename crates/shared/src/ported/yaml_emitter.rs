//! `ruamel.yaml.emitter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.emitter:ScalarAnalysis.__init__`
fn scalar_analysis_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scalar = locals.take("scalar");
        let empty = locals.take("empty");
        let multiline = locals.take("multiline");
        let allow_flow_plain = locals.take("allow_flow_plain");
        let allow_block_plain = locals.take("allow_block_plain");
        let allow_single_quoted = locals.take("allow_single_quoted");
        let allow_double_quoted = locals.take("allow_double_quoted");
        let allow_block = locals.take("allow_block");
        world.set(&this, "scalar", scalar.clone()).await?;
        world.set(&this, "empty", empty.clone()).await?;
        world.set(&this, "multiline", multiline.clone()).await?;
        world
            .set(&this, "allow_flow_plain", allow_flow_plain.clone())
            .await?;
        world
            .set(&this, "allow_block_plain", allow_block_plain.clone())
            .await?;
        world
            .set(&this, "allow_single_quoted", allow_single_quoted.clone())
            .await?;
        world
            .set(&this, "allow_double_quoted", allow_double_quoted.clone())
            .await?;
        world.set(&this, "allow_block", allow_block.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:ScalarAnalysis.__repr__`
fn scalar_analysis_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("scalar=");
            shown_1 += &shown(world, &world.get(&this, "scalar").await?, 'r', "").await?;
            shown_1.push_str(", empty=");
            shown_1 += &shown(world, &world.get(&this, "empty").await?, ' ', "").await?;
            shown_1.push_str(", multiline=");
            shown_1 += &shown(world, &world.get(&this, "multiline").await?, ' ', "").await?;
            shown_1.push_str(", allow_flow_plain=");
            shown_1 += &shown(world, &world.get(&this, "allow_flow_plain").await?, ' ', "").await?;
            shown_1.push_str(", allow_block_plain=");
            shown_1 += &shown(
                world,
                &world.get(&this, "allow_block_plain").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(", allow_single_quoted=");
            shown_1 += &shown(
                world,
                &world.get(&this, "allow_single_quoted").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(", allow_double_quoted=");
            shown_1 += &shown(
                world,
                &world.get(&this, "allow_double_quoted").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(", allow_block=");
            shown_1 += &shown(world, &world.get(&this, "allow_block").await?, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.emitter:Indents.__init__`
fn indents_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "values", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Indents.append`
fn indents_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        let seq = locals.take("seq");
        world
            .call(
                &world.get(&this, "values").await?,
                "append",
                Args::new([Val::tuple([val.clone(), seq.clone()])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Indents.pop`
fn indents_pop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        item(
            world,
            &world
                .call(&world.get(&this, "values").await?, "pop", Args::default())
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `ruamel.yaml.emitter:Indents.seq_seq`
fn indents_seq_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &item(
                        world,
                        &item(world, &world.get(&this, "values").await?, &Val::Int(-2)).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &item(world, &world.get(&this, "values").await?, &Val::Int(-1)).await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(Val::Bool(true)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `ruamel.yaml.emitter:Indents.last_seq`
fn indents_last_seq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                item(
                    world,
                    &item(world, &world.get(&this, "values").await?, &Val::Int(-2)).await?,
                    &Val::Int(1),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:IndexError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Indents.seq_flow_align`
fn indents_seq_flow_align(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seq_indent = locals.take("seq_indent");
        let column = locals.take("column");
        let pre_comment = locals.take("pre_comment");
        if (ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "values").await?]),
            )
            .await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || !(world
                .is_true(
                    &item(
                        world,
                        &item(world, &world.get(&this, "values").await?, &Val::Int(-1)).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?)
        {
            if (equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "values").await?]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?)
                || !world.is_true(&pre_comment).await?
            {
                return Ok(Val::Int(0));
            }
        }
        let base = if !item(
            world,
            &item(world, &world.get(&this, "values").await?, &Val::Int(-1)).await?,
            &Val::Int(0),
        )
        .await?
        .is_none()
        {
            item(
                world,
                &item(world, &world.get(&this, "values").await?, &Val::Int(-1)).await?,
                &Val::Int(0),
            )
            .await?
        } else {
            Val::Int(0)
        };
        if world.is_true(&pre_comment).await? {
            return op(world, Op::Add, &base, &seq_indent).await;
        }
        op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &op(world, Op::Add, &base, &seq_indent).await?,
                &column,
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `ruamel.yaml.emitter:Indents.__len__`
fn indents_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "values").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.emitter:Emitter.__init__`
fn emitter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let canonical = locals.take("canonical");
        let indent = locals.take("indent");
        let width = locals.take("width");
        let allow_unicode = locals.take("allow_unicode");
        let line_break = locals.take("line_break");
        let block_seq_indent = locals.take("block_seq_indent");
        let top_level_colon_align = locals.take("top_level_colon_align");
        let prefix_colon = locals.take("prefix_colon");
        let brace_single_entry_mapping_in_flow_sequence =
            locals.take("brace_single_entry_mapping_in_flow_sequence");
        let dumper = locals.take("dumper");
        world.set(&this, "dumper", dumper.clone()).await?;
        if (!world.get(&this, "dumper").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "dumper").await?,
                    text("_emitter"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "dumper").await?, "_emitter", new_1)
                .await?;
        }
        world.set(&this, "stream", stream.clone()).await?;
        world.set(&this, "encoding", Val::None).await?;
        world.set(&this, "allow_space_break", Val::None).await?;
        world.set(&this, "states", list(vec![])).await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "expect_stream_start").await?,
            )
            .await?;
        world.set(&this, "events", list(vec![])).await?;
        world.set(&this, "event", Val::None).await?;
        world
            .set(
                &this,
                "indents",
                call(world, "ruamel.yaml.emitter:Indents", Args::default()).await?,
            )
            .await?;
        world.set(&this, "indent", Val::None).await?;
        world.set(&this, "flow_context", list(vec![])).await?;
        world.set(&this, "root_context", Val::Bool(false)).await?;
        world
            .set(&this, "sequence_context", Val::Bool(false))
            .await?;
        world
            .set(&this, "mapping_context", Val::Bool(false))
            .await?;
        world
            .set(&this, "simple_key_context", Val::Bool(false))
            .await?;
        world.set(&this, "line", Val::Int(0)).await?;
        world.set(&this, "column", Val::Int(0)).await?;
        world.set(&this, "whitespace", Val::Bool(true)).await?;
        world.set(&this, "indention", Val::Bool(true)).await?;
        world.set(&this, "compact_seq_seq", Val::Bool(true)).await?;
        world.set(&this, "compact_seq_map", Val::Bool(true)).await?;
        world.set(&this, "no_newline", Val::None).await?;
        world.set(&this, "open_ended", Val::Bool(false)).await?;
        world.set(&this, "colon", text(":")).await?;
        world
            .set(
                &this,
                "prefixed_colon",
                if prefix_colon.is_none() {
                    world.get(&this, "colon").await?
                } else {
                    op(
                        world,
                        Op::Add,
                        &prefix_colon,
                        &world.get(&this, "colon").await?,
                    )
                    .await?
                },
            )
            .await?;
        world
            .set(
                &this,
                "brace_single_entry_mapping_in_flow_sequence",
                brace_single_entry_mapping_in_flow_sequence.clone(),
            )
            .await?;
        world.set(&this, "canonical", canonical.clone()).await?;
        world
            .set(&this, "allow_unicode", allow_unicode.clone())
            .await?;
        world
            .set(
                &this,
                "unicode_supplementary",
                Val::Bool(
                    ordered(
                        world,
                        &world.look_up("sys:maxunicode").await?,
                        &Val::Int(65_535),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                ),
            )
            .await?;
        world
            .set(
                &this,
                "sequence_dash_offset",
                if world.is_true(&block_seq_indent).await? {
                    block_seq_indent.clone()
                } else {
                    Val::Int(0)
                },
            )
            .await?;
        world
            .set(
                &this,
                "top_level_colon_align",
                top_level_colon_align.clone(),
            )
            .await?;
        world
            .set(&this, "best_sequence_indent", Val::Int(2))
            .await?;
        world.set(&this, "requested_indent", indent.clone()).await?;
        if world.is_true(&indent).await?
            && ('compare: {
                let side_4 = Val::Int(1);
                let side_2 = indent.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_3 = Val::Int(10);
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            })
        {
            world
                .set(&this, "best_sequence_indent", indent.clone())
                .await?;
        }
        world
            .set(
                &this,
                "best_map_indent",
                world.get(&this, "best_sequence_indent").await?,
            )
            .await?;
        world.set(&this, "best_width", Val::Int(80)).await?;
        if world.is_true(&width).await?
            && (ordered(
                world,
                &width,
                &op(
                    world,
                    Op::Mul,
                    &world.get(&this, "best_sequence_indent").await?,
                    &Val::Int(2),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world.set(&this, "best_width", width.clone()).await?;
        }
        world.set(&this, "best_line_break", text("\n")).await?;
        if contains(
            world,
            &list(vec![text("\r"), text("\n"), text("\r\n")]),
            &line_break,
        )
        .await?
        {
            world
                .set(&this, "best_line_break", line_break.clone())
                .await?;
        }
        world.set(&this, "tag_prefixes", Val::None).await?;
        world.set(&this, "prepared_anchor", Val::None).await?;
        world.set(&this, "prepared_tag", Val::None).await?;
        world.set(&this, "analysis", Val::None).await?;
        world.set(&this, "style", Val::None).await?;
        world
            .set(&this, "scalar_after_indicator", Val::Bool(true))
            .await?;
        world.set(&this, "alt_null", text("null")).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.stream`
fn emitter_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            return Ok(Flow::Return(world.get(&this, "_stream").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "ruamel.yaml.emitter:YAMLStreamError",
                            Args::new([text("output stream needs to be specified")]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.stream.setter`
fn emitter_stream_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let val = locals.take("val");
        if val.is_none() {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([val.clone(), text("write")]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:YAMLStreamError",
                    Args::new([text("stream argument needs to have a write() method")]),
                )
                .await?,
            )
            .await);
        }
        world.set(&this, "_stream", val.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.serializer`
fn emitter_serializer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.get(&this, "dumper").await?, text("typ")]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(world.get(&this, "dumper.serializer").await?));
            }
            return Ok(Flow::Return(world.get(&this, "dumper._serializer").await?));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(this.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.flow_level`
fn emitter_flow_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "flow_context").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.emitter:Emitter.dispose`
fn emitter_dispose(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "states", list(vec![])).await?;
        world.set(&this, "state", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.emit`
fn emitter_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        if world
            .is_true(
                &call(
                    world,
                    "ruamel.yaml.emitter:dbg",
                    Args::new([world.look_up("ruamel.yaml.emitter:DBG_EVENT").await?]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "ruamel.yaml.emitter:nprint",
                Args::new([event.clone()]),
            )
            .await?;
        }
        world
            .call(
                &world.get(&this, "events").await?,
                "append",
                Args::new([event.clone()]),
            )
            .await?;
        while !(world
            .is_true(
                &world
                    .call(&this, "need_more_events", Args::default())
                    .await?,
            )
            .await?)
        {
            world
                .set(
                    &this,
                    "event",
                    world
                        .call(
                            &world.get(&this, "events").await?,
                            "pop",
                            Args::new([Val::Int(0)]),
                        )
                        .await?,
                )
                .await?;
            world.call(&this, "state", Args::default()).await?;
            world.set(&this, "event", Val::None).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.need_more_events`
fn emitter_need_more_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world.is_true(&world.get(&this, "events").await?).await?) {
            return Ok(Val::Bool(true));
        }
        let event = item(world, &world.get(&this, "events").await?, &Val::Int(0)).await?;
        if world
            .is_instance(
                &event,
                &world
                    .look_up("ruamel.yaml.emitter:DocumentStartEvent")
                    .await?,
            )
            .await?
        {
            return world
                .call(&this, "need_events", Args::new([Val::Int(1)]))
                .await;
        } else if world
            .is_instance(
                &event,
                &world
                    .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                    .await?,
            )
            .await?
        {
            return world
                .call(&this, "need_events", Args::new([Val::Int(2)]))
                .await;
        } else if world
            .is_instance(
                &event,
                &world
                    .look_up("ruamel.yaml.emitter:MappingStartEvent")
                    .await?,
            )
            .await?
        {
            return world
                .call(&this, "need_events", Args::new([Val::Int(3)]))
                .await;
        } else {
            return Ok(Val::Bool(false));
        }
    })
}

/// `ruamel.yaml.emitter:Emitter.need_events`
fn emitter_need_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let count = locals.take("count");
        let mut level = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &world.get(&this, "events").await?,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let event = thing_2;
            if world
                .is_instance(
                    &event,
                    &Val::tuple([
                        world
                            .look_up("ruamel.yaml.emitter:DocumentStartEvent")
                            .await?,
                        world
                            .look_up("ruamel.yaml.emitter:CollectionStartEvent")
                            .await?,
                    ]),
                )
                .await?
            {
                level = change(world, Op::Add, &level, &Val::Int(1)).await?;
            } else if world
                .is_instance(
                    &event,
                    &Val::tuple([
                        world
                            .look_up("ruamel.yaml.emitter:DocumentEndEvent")
                            .await?,
                        world
                            .look_up("ruamel.yaml.emitter:CollectionEndEvent")
                            .await?,
                    ]),
                )
                .await?
            {
                level = change(world, Op::Sub, &level, &Val::Int(1)).await?;
            } else if world
                .is_instance(
                    &event,
                    &world.look_up("ruamel.yaml.emitter:StreamEndEvent").await?,
                )
                .await?
            {
                level = Val::Int(-1);
            }
            if ordered(world, &level, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                return Ok(Val::Bool(false));
            }
        }
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "events").await?]),
                )
                .await?,
                &op(world, Op::Add, &count, &Val::Int(1)).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `ruamel.yaml.emitter:Emitter.increase_indent`
fn emitter_increase_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let flow = locals.take("flow");
        let sequence = locals.take("sequence");
        let indentless = locals.take("indentless");
        world
            .call(
                &world.get(&this, "indents").await?,
                "append",
                Args::new([world.get(&this, "indent").await?, sequence.clone()]),
            )
            .await?;
        if world.get(&this, "indent").await?.is_none() {
            if world.is_true(&flow).await? {
                world
                    .set(&this, "indent", world.get(&this, "requested_indent").await?)
                    .await?;
            } else {
                world.set(&this, "indent", Val::Int(0)).await?;
            }
        } else if !world.is_true(&indentless).await? {
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "indent").await?,
                &if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "indents").await?,
                                "last_seq",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    world.get(&this, "best_sequence_indent").await?
                } else {
                    world.get(&this, "best_map_indent").await?
                },
            )
            .await?;
            world.set(&own_1, "indent", new).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_stream_start`
fn emitter_expect_stream_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:StreamStartEvent")
                    .await?,
            )
            .await?
        {
            if world
                .is_true(&world.get(&this, "event.encoding").await?)
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([world.get(&this, "stream").await?, text("encoding")]),
                        )
                        .await?,
                    )
                    .await?)
            {
                world
                    .set(&this, "encoding", world.get(&this, "event.encoding").await?)
                    .await?;
            }
            world
                .call(&this, "write_stream_start", Args::default())
                .await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "expect_first_document_start").await?,
                )
                .await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("expected StreamStartEvent, but got ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "event").await?, 's', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_nothing`
fn emitter_expect_nothing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        return Err(raised(
            world,
            &call(
                world,
                "ruamel.yaml.emitter:EmitterError",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("expected nothing, but got ");
                    shown_1 += &shown(world, &world.get(&this, "event").await?, 's', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_first_document_start`
fn emitter_expect_first_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "expect_document_start",
                Args::default().with("first", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_document_start`
fn emitter_expect_document_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = locals.take("first");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:DocumentStartEvent")
                    .await?,
            )
            .await?
        {
            if (world
                .is_true(&world.get(&this, "event.version").await?)
                .await?
                || world
                    .is_true(&world.get(&this, "event.tags").await?)
                    .await?)
                && world
                    .is_true(&world.get(&this, "open_ended").await?)
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("..."), Val::Bool(true)]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
            }
            if world
                .is_true(&world.get(&this, "event.version").await?)
                .await?
            {
                let version_text = world
                    .call(
                        &this,
                        "prepare_version",
                        Args::new([world.get(&this, "event.version").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "write_version_directive",
                        Args::new([version_text.clone()]),
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "tag_prefixes",
                    world
                        .call(
                            &world.get(&this, "DEFAULT_TAG_PREFIXES").await?,
                            "copy",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.tags").await?)
                .await?
            {
                let handles = call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(
                            &world.get(&this, "event.tags").await?,
                            "keys",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
                let mut each_1 = Each::of(world, &handles).await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    let handle = thing_2;
                    let prefix =
                        item(world, &world.get(&this, "event.tags").await?, &handle).await?;
                    let new_3 = handle.clone();
                    put_item(
                        world,
                        &world.get(&this, "tag_prefixes").await?,
                        &prefix,
                        new_3,
                    )
                    .await?;
                    let handle_text = world
                        .call(&this, "prepare_tag_handle", Args::new([handle.clone()]))
                        .await?;
                    let prefix_text = world
                        .call(&this, "prepare_tag_prefix", Args::new([prefix.clone()]))
                        .await?;
                    world
                        .call(
                            &this,
                            "write_tag_directive",
                            Args::new([handle_text.clone(), prefix_text.clone()]),
                        )
                        .await?;
                }
            }
            let implicit = {
                let first_8 = first.clone();
                if world.is_true(&first_8).await? {
                    {
                        let first_7 = Val::Bool(
                            !(world
                                .is_true(&world.get(&this, "event.explicit").await?)
                                .await?),
                        );
                        if world.is_true(&first_7).await? {
                            {
                                let first_6 = Val::Bool(
                                    !(world.is_true(&world.get(&this, "canonical").await?).await?),
                                );
                                if world.is_true(&first_6).await? {
                                    {
                                        let first_5 = Val::Bool(
                                            !(world
                                                .is_true(&world.get(&this, "event.version").await?)
                                                .await?),
                                        );
                                        if world.is_true(&first_5).await? {
                                            {
                                                let first_4 = Val::Bool(
                                                    !(world
                                                        .is_true(
                                                            &world.get(&this, "event.tags").await?,
                                                        )
                                                        .await?),
                                                );
                                                if world.is_true(&first_4).await? {
                                                    Val::Bool(
                                                        !(world
                                                            .is_true(
                                                                &world
                                                                    .call(
                                                                        &this,
                                                                        "check_empty_document",
                                                                        Args::default(),
                                                                    )
                                                                    .await?,
                                                            )
                                                            .await?),
                                                    )
                                                } else {
                                                    first_4
                                                }
                                            }
                                        } else {
                                            first_5
                                        }
                                    }
                                } else {
                                    first_6
                                }
                            }
                        } else {
                            first_7
                        }
                    }
                } else {
                    first_8
                }
            };
            if !world.is_true(&implicit).await? {
                world.call(&this, "write_indent", Args::default()).await?;
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("---"), Val::Bool(true)]),
                    )
                    .await?;
                if world.is_true(&world.get(&this, "canonical").await?).await? {
                    world.call(&this, "write_indent", Args::default()).await?;
                }
            }
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "expect_document_root").await?,
                )
                .await?;
        } else if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:StreamEndEvent").await?,
            )
            .await?
        {
            if world
                .is_true(&world.get(&this, "open_ended").await?)
                .await?
            {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("..."), Val::Bool(true)]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world
                .call(&this, "write_stream_end", Args::default())
                .await?;
            world
                .set(&this, "state", world.get(&this, "expect_nothing").await?)
                .await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("expected DocumentStartEvent, but got ");
                        shown_9 +=
                            &shown(world, &world.get(&this, "event").await?, 's', "").await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_document_end`
fn emitter_expect_document_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:DocumentEndEvent")
                    .await?,
            )
            .await?
        {
            world.call(&this, "write_indent", Args::default()).await?;
            if world
                .is_true(&world.get(&this, "event.explicit").await?)
                .await?
            {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("..."), Val::Bool(true)]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world.call(&this, "flush_stream", Args::default()).await?;
            world
                .set(
                    &this,
                    "state",
                    world.get(&this, "expect_document_start").await?,
                )
                .await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("expected DocumentEndEvent, but got ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "event").await?, 's', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_document_root`
fn emitter_expect_document_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "states").await?,
                "append",
                Args::new([world.get(&this, "expect_document_end").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "expect_node",
                Args::default().with("root", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_node`
fn emitter_expect_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let root = locals.take("root");
        let sequence = locals.take("sequence");
        let mapping = locals.take("mapping");
        let simple_key = locals.take("simple_key");
        world.set(&this, "root_context", root.clone()).await?;
        world
            .set(&this, "sequence_context", sequence.clone())
            .await?;
        let mut force_flow_indent = Val::Bool(false);
        world.set(&this, "mapping_context", mapping.clone()).await?;
        world
            .set(&this, "simple_key_context", simple_key.clone())
            .await?;
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:AliasEvent").await?,
            )
            .await?
        {
            world.call(&this, "expect_alias", Args::default()).await?;
        } else if world
            .is_instance(
                &world.get(&this, "event").await?,
                &Val::tuple([
                    world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    world
                        .look_up("ruamel.yaml.emitter:CollectionStartEvent")
                        .await?,
                ]),
            )
            .await?
        {
            if world
                .is_true(
                    &world
                        .call(&this, "process_anchor", Args::new([text("&")]))
                        .await?,
                )
                .await?
                && world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    )
                    .await?
                && world
                    .is_true(&world.get(&this, "sequence_context").await?)
                    .await?
            {
                world
                    .set(&this, "sequence_context", Val::Bool(false))
                    .await?;
            }
            if world.is_true(&root).await?
                && world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    )
                    .await?
                && !(world
                    .is_true(&world.get(&this, "scalar_after_indicator").await?)
                    .await?)
            {
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world.call(&this, "process_tag", Args::default()).await?;
            if world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                )
                .await?
            {
                world.call(&this, "expect_scalar", Args::default()).await?;
            } else if world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world
                        .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                        .await?,
                )
                .await?
            {
                let [part_1, part_2] = unpack(
                    world,
                    &Val::tuple([
                        world.get(&this, "indention").await?,
                        world.get(&this, "no_newline").await?,
                    ]),
                )
                .await?;
                let i2 = part_1;
                let _n2 = part_2;
                if world
                    .is_true(&world.get(&this, "event.comment").await?)
                    .await?
                {
                    if matches!(
                        world.get(&this, "event.flow_style").await?,
                        Val::Bool(false)
                    ) {
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &this,
                                        "write_post_comment",
                                        Args::new([world.get(&this, "event").await?]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            world.set(&this, "indention", Val::Bool(false)).await?;
                            world.set(&this, "no_newline", Val::Bool(true)).await?;
                        }
                    }
                    let mut column = Val::None;
                    if world
                        .is_true(&world.get(&this, "event.flow_style").await?)
                        .await?
                    {
                        column = world.get(&this, "column").await?;
                    }
                    if world
                        .is_true(
                            &world
                                .call(
                                    &this,
                                    "write_pre_comment",
                                    Args::new([world.get(&this, "event").await?]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        if world
                            .is_true(&world.get(&this, "event.flow_style").await?)
                            .await?
                        {
                            force_flow_indent = Val::Bool(
                                !(world
                                    .is_true(
                                        &item(
                                            world,
                                            &item(
                                                world,
                                                &world.get(&this, "indents.values").await?,
                                                &Val::Int(-1),
                                            )
                                            .await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                    )
                                    .await?),
                            );
                        }
                        world.set(&this, "indention", i2.clone()).await?;
                        world
                            .set(
                                &this,
                                "no_newline",
                                Val::Bool(
                                    !(world.is_true(&world.get(&this, "indention").await?).await?),
                                ),
                            )
                            .await?;
                    }
                    if world
                        .is_true(&world.get(&this, "event.flow_style").await?)
                        .await?
                    {
                        world.set(&this, "column", column.clone()).await?;
                    }
                }
                if world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?
                    || world.is_true(&world.get(&this, "canonical").await?).await?
                    || world
                        .is_true(&world.get(&this, "event.flow_style").await?)
                        .await?
                    || world
                        .is_true(
                            &world
                                .call(&this, "check_empty_sequence", Args::default())
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &this,
                            "expect_flow_sequence",
                            Args::new([force_flow_indent.clone()]),
                        )
                        .await?;
                } else {
                    world
                        .call(&this, "expect_block_sequence", Args::default())
                        .await?;
                }
                if world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "indents").await?,
                                "seq_seq",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    world.set(&this, "indention", Val::Bool(true)).await?;
                    world.set(&this, "no_newline", Val::Bool(false)).await?;
                }
            } else if world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world
                        .look_up("ruamel.yaml.emitter:MappingStartEvent")
                        .await?,
                )
                .await?
            {
                if matches!(
                    world.get(&this, "event.flow_style").await?,
                    Val::Bool(false)
                ) && world
                    .is_true(&world.get(&this, "event.comment").await?)
                    .await?
                {
                    world
                        .call(
                            &this,
                            "write_post_comment",
                            Args::new([world.get(&this, "event").await?]),
                        )
                        .await?;
                }
                if world
                    .is_true(&world.get(&this, "event.comment").await?)
                    .await?
                    && world
                        .is_true(
                            &item(
                                world,
                                &world.get(&this, "event.comment").await?,
                                &Val::Int(1),
                            )
                            .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &this,
                            "write_pre_comment",
                            Args::new([world.get(&this, "event").await?]),
                        )
                        .await?;
                    if world
                        .is_true(&world.get(&this, "event.flow_style").await?)
                        .await?
                        && world
                            .is_true(&world.get(&this, "indents.values").await?)
                            .await?
                    {
                        force_flow_indent = Val::Bool(
                            !(world
                                .is_true(
                                    &item(
                                        world,
                                        &item(
                                            world,
                                            &world.get(&this, "indents.values").await?,
                                            &Val::Int(-1),
                                        )
                                        .await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                )
                                .await?),
                        );
                    }
                }
                if world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?
                    || world.is_true(&world.get(&this, "canonical").await?).await?
                    || world
                        .is_true(&world.get(&this, "event.flow_style").await?)
                        .await?
                    || world
                        .is_true(
                            &world
                                .call(&this, "check_empty_mapping", Args::default())
                                .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &this,
                            "expect_flow_mapping",
                            Args::default()
                                .with(
                                    "single",
                                    Val::Bool(
                                        equal(
                                            world,
                                            &world.get(&this, "event.nr_items").await?,
                                            &Val::Int(1),
                                        )
                                        .await?,
                                    ),
                                )
                                .with("force_flow_indent", force_flow_indent.clone()),
                        )
                        .await?;
                } else {
                    world
                        .call(&this, "expect_block_mapping", Args::default())
                        .await?;
                }
            }
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("expected NodeEvent, but got ");
                        shown_3 +=
                            &shown(world, &world.get(&this, "event").await?, 's', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_alias`
fn emitter_expect_alias(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "event.anchor").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("anchor is not specified for alias")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(&this, "process_anchor", Args::new([text("*")]))
            .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_scalar`
fn emitter_expect_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "increase_indent",
                Args::default().with("flow", Val::Bool(true)),
            )
            .await?;
        world.call(&this, "process_scalar", Args::default()).await?;
        world
            .set(
                &this,
                "indent",
                world
                    .call(&world.get(&this, "indents").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "state",
                world
                    .call(&world.get(&this, "states").await?, "pop", Args::default())
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_sequence`
fn emitter_expect_flow_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let force_flow_indent = locals.take("force_flow_indent");
        if world.is_true(&force_flow_indent).await? {
            world
                .call(
                    &this,
                    "increase_indent",
                    Args::default()
                        .with("flow", Val::Bool(true))
                        .with("sequence", Val::Bool(true)),
                )
                .await?;
        }
        let ind = world
            .call(
                &world.get(&this, "indents").await?,
                "seq_flow_align",
                Args::new([
                    world.get(&this, "best_sequence_indent").await?,
                    world.get(&this, "column").await?,
                    force_flow_indent.clone(),
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "write_indicator",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Mul, &text(" "), &ind).await?,
                        &world.get(&this, "flow_seq_start").await?,
                    )
                    .await?,
                    Val::Bool(true),
                ])
                .with("whitespace", Val::Bool(true)),
            )
            .await?;
        if !world.is_true(&force_flow_indent).await? {
            world
                .call(
                    &this,
                    "increase_indent",
                    Args::default()
                        .with("flow", Val::Bool(true))
                        .with("sequence", Val::Bool(true)),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "flow_context").await?,
                "append",
                Args::new([text("[")]),
            )
            .await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "expect_first_flow_sequence_item").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_first_flow_sequence_item`
fn emitter_expect_first_flow_sequence_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:SequenceEndEvent")
                    .await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            let popped = world
                .call(
                    &world.get(&this, "flow_context").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            if !(equal(world, &popped, &text("[")).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([world.get(&this, "flow_seq_end").await?, Val::Bool(false)]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_post_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            } else if equal(world, &world.get(&this, "flow_level").await?, &Val::Int(0)).await? {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
            }
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            if world.is_true(&world.get(&this, "canonical").await?).await?
                || (ordered(
                    world,
                    &world.get(&this, "column").await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world.get(&this, "expect_flow_sequence_item").await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "expect_node",
                    Args::default().with("sequence", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_sequence_item`
fn emitter_expect_flow_sequence_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:SequenceEndEvent")
                    .await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            let popped = world
                .call(
                    &world.get(&this, "flow_context").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            if !(equal(world, &popped, &text("[")).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if world.is_true(&world.get(&this, "canonical").await?).await? {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([
                            world.get(&this, "flow_seq_separator").await?,
                            Val::Bool(false),
                        ]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([world.get(&this, "flow_seq_end").await?, Val::Bool(false)]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_post_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            } else {
                world.set(&this, "no_newline", Val::Bool(false)).await?;
            }
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([
                        world.get(&this, "flow_seq_separator").await?,
                        Val::Bool(false),
                    ]),
                )
                .await?;
            if world.is_true(&world.get(&this, "canonical").await?).await?
                || (ordered(
                    world,
                    &world.get(&this, "column").await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&this, "write_indent", Args::default()).await?;
            }
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world.get(&this, "expect_flow_sequence_item").await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "expect_node",
                    Args::default().with("sequence", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_mapping`
fn emitter_expect_flow_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let single = locals.take("single");
        let force_flow_indent = locals.take("force_flow_indent");
        if world.is_true(&force_flow_indent).await? {
            world
                .call(
                    &this,
                    "increase_indent",
                    Args::default()
                        .with("flow", Val::Bool(true))
                        .with("sequence", Val::Bool(false)),
                )
                .await?;
        }
        let ind = world
            .call(
                &world.get(&this, "indents").await?,
                "seq_flow_align",
                Args::new([
                    world.get(&this, "best_sequence_indent").await?,
                    world.get(&this, "column").await?,
                    force_flow_indent.clone(),
                ]),
            )
            .await?;
        let mut map_init = world.get(&this, "flow_map_start").await?;
        if world.is_true(&single).await?
            && world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?
            && (equal(
                world,
                &item(
                    world,
                    &world.get(&this, "flow_context").await?,
                    &Val::Int(-1),
                )
                .await?,
                &text("["),
            )
            .await?)
            && !(world.is_true(&world.get(&this, "canonical").await?).await?)
            && !(world
                .is_true(
                    &world
                        .get(&this, "brace_single_entry_mapping_in_flow_sequence")
                        .await?,
                )
                .await?)
        {
            map_init = text("");
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Mul, &text(" "), &ind).await?,
                        &map_init,
                    )
                    .await?,
                    Val::Bool(true),
                ])
                .with("whitespace", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &world.get(&this, "flow_context").await?,
                "append",
                Args::new([map_init.clone()]),
            )
            .await?;
        if !world.is_true(&force_flow_indent).await? {
            world
                .call(
                    &this,
                    "increase_indent",
                    Args::default()
                        .with("flow", Val::Bool(true))
                        .with("sequence", Val::Bool(false)),
                )
                .await?;
        }
        world
            .set(
                &this,
                "state",
                world.get(&this, "expect_first_flow_mapping_key").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_first_flow_mapping_key`
fn emitter_expect_first_flow_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:MappingEndEvent").await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            let popped = world
                .call(
                    &world.get(&this, "flow_context").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            if !(equal(world, &popped, &text("{")).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([world.get(&this, "flow_map_end").await?, Val::Bool(false)]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_post_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            } else if equal(world, &world.get(&this, "flow_level").await?, &Val::Int(0)).await? {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
            }
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            if world.is_true(&world.get(&this, "canonical").await?).await?
                || (ordered(
                    world,
                    &world.get(&this, "column").await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&this, "write_indent", Args::default()).await?;
            }
            if !(world.is_true(&world.get(&this, "canonical").await?).await?)
                && world
                    .is_true(
                        &world
                            .call(&this, "check_simple_key", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "expect_flow_mapping_simple_value").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default()
                            .with("mapping", Val::Bool(true))
                            .with("simple_key", Val::Bool(true)),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("?"), Val::Bool(true)]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "expect_flow_mapping_value").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default().with("mapping", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_mapping_key`
fn emitter_expect_flow_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:MappingEndEvent").await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            let popped = world
                .call(
                    &world.get(&this, "flow_context").await?,
                    "pop",
                    Args::default(),
                )
                .await?;
            if !(contains(world, &list(vec![text("{"), text("")]), &popped).await?) {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            if world.is_true(&world.get(&this, "canonical").await?).await? {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([
                            world.get(&this, "flow_map_separator").await?,
                            Val::Bool(false),
                        ]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
            }
            if !equal(world, &popped, &text("")).await? {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([world.get(&this, "flow_map_end").await?, Val::Bool(false)]),
                    )
                    .await?;
            }
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_post_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            } else {
                world.set(&this, "no_newline", Val::Bool(false)).await?;
            }
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([
                        world.get(&this, "flow_map_separator").await?,
                        Val::Bool(false),
                    ]),
                )
                .await?;
            if world.is_true(&world.get(&this, "canonical").await?).await?
                || (ordered(
                    world,
                    &world.get(&this, "column").await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.call(&this, "write_indent", Args::default()).await?;
            }
            if !(world.is_true(&world.get(&this, "canonical").await?).await?)
                && world
                    .is_true(
                        &world
                            .call(&this, "check_simple_key", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "expect_flow_mapping_simple_value").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default()
                            .with("mapping", Val::Bool(true))
                            .with("simple_key", Val::Bool(true)),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("?"), Val::Bool(true)]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "expect_flow_mapping_value").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default().with("mapping", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_mapping_simple_value`
fn emitter_expect_flow_mapping_simple_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([world.get(&this, "event").await?, text("style"), text("?")]),
            )
            .await?,
            &text("-"),
        )
        .await?
        {
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([world.get(&this, "prefixed_colon").await?, Val::Bool(false)]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "states").await?,
                "append",
                Args::new([world.get(&this, "expect_flow_mapping_key").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "expect_node",
                Args::default().with("mapping", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_flow_mapping_value`
fn emitter_expect_flow_mapping_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "canonical").await?).await?
            || (ordered(
                world,
                &world.get(&this, "column").await?,
                &world.get(&this, "best_width").await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world.call(&this, "write_indent", Args::default()).await?;
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([world.get(&this, "prefixed_colon").await?, Val::Bool(true)]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "states").await?,
                "append",
                Args::new([world.get(&this, "expect_flow_mapping_key").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "expect_node",
                Args::default().with("mapping", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_sequence`
fn emitter_expect_block_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut indentless = Val::None;
        if world
            .is_true(&world.get(&this, "mapping_context").await?)
            .await?
        {
            indentless = Val::Bool(!(world.is_true(&world.get(&this, "indention").await?).await?));
        } else {
            indentless = Val::Bool(false);
            if !(world
                .is_true(&world.get(&this, "compact_seq_seq").await?)
                .await?)
                && (!equal(world, &world.get(&this, "column").await?, &Val::Int(0)).await?)
            {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
            }
        }
        world
            .call(
                &this,
                "increase_indent",
                Args::default()
                    .with("flow", Val::Bool(false))
                    .with("sequence", Val::Bool(true))
                    .with("indentless", indentless.clone()),
            )
            .await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "expect_first_block_sequence_item").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_first_block_sequence_item`
fn emitter_expect_first_block_sequence_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "expect_block_sequence_item",
                Args::default().with("first", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_sequence_item`
fn emitter_expect_block_sequence_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = locals.take("first");
        if !world.is_true(&first).await?
            && world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world
                        .look_up("ruamel.yaml.emitter:SequenceEndEvent")
                        .await?,
                )
                .await?
        {
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_pre_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            world.set(&this, "no_newline", Val::Bool(false)).await?;
        } else {
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_pre_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            }
            let nonl = if equal(world, &world.get(&this, "column").await?, &Val::Int(0)).await? {
                world.get(&this, "no_newline").await?
            } else {
                Val::Bool(false)
            };
            world.call(&this, "write_indent", Args::default()).await?;
            let ind = world.get(&this, "sequence_dash_offset").await?;
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &op(world, Op::Mul, &text(" "), &ind).await?,
                            &text("-"),
                        )
                        .await?,
                        Val::Bool(true),
                    ])
                    .with("indention", Val::Bool(true)),
                )
                .await?;
            if world.is_true(&nonl).await?
                || (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &world.get(&this, "sequence_dash_offset").await?,
                        &Val::Int(2),
                    )
                    .await?,
                    &world.get(&this, "best_sequence_indent").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world.set(&this, "no_newline", Val::Bool(true)).await?;
            }
            world
                .call(
                    &world.get(&this, "states").await?,
                    "append",
                    Args::new([world.get(&this, "expect_block_sequence_item").await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "expect_node",
                    Args::default().with("sequence", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_mapping`
fn emitter_expect_block_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(&world.get(&this, "mapping_context").await?)
            .await?)
            && !(world
                .is_true(&world.get(&this, "compact_seq_map").await?)
                .await?
                || (equal(world, &world.get(&this, "column").await?, &Val::Int(0)).await?))
        {
            world
                .call(&this, "write_line_break", Args::default())
                .await?;
        }
        world
            .call(
                &this,
                "increase_indent",
                Args::default()
                    .with("flow", Val::Bool(false))
                    .with("sequence", Val::Bool(false)),
            )
            .await?;
        world
            .set(
                &this,
                "state",
                world.get(&this, "expect_first_block_mapping_key").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_first_block_mapping_key`
fn emitter_expect_first_block_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "expect_block_mapping_key",
                Args::default().with("first", Val::Bool(true)),
            )
            .await
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_mapping_key`
fn emitter_expect_block_mapping_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let first = locals.take("first");
        if !world.is_true(&first).await?
            && world
                .is_instance(
                    &world.get(&this, "event").await?,
                    &world.look_up("ruamel.yaml.emitter:MappingEndEvent").await?,
                )
                .await?
        {
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_pre_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            }
            world
                .set(
                    &this,
                    "indent",
                    world
                        .call(&world.get(&this, "indents").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "state",
                    world
                        .call(&world.get(&this, "states").await?, "pop", Args::default())
                        .await?,
                )
                .await?;
        } else {
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "write_pre_comment",
                        Args::new([world.get(&this, "event").await?]),
                    )
                    .await?;
            }
            world.call(&this, "write_indent", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&this, "check_simple_key", Args::default())
                        .await?,
                )
                .await?
            {
                if !(world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &Val::tuple([
                            world
                                .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                                .await?,
                            world
                                .look_up("ruamel.yaml.emitter:MappingStartEvent")
                                .await?,
                        ]),
                    )
                    .await?)
                {
                    let mut done_1 = block(async {
                        if equal(world, &world.get(&this, "event.style").await?, &text("?")).await?
                        {
                            world
                                .call(
                                    &this,
                                    "write_indicator",
                                    Args::new([text("?"), Val::Bool(true)])
                                        .with("indention", Val::Bool(true)),
                                )
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_2) = &done_1 {
                        let error_2 = error_2.clone();
                        if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                            done_1 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    done_1?;
                }
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world
                            .get(&this, "expect_block_mapping_simple_value")
                            .await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default()
                            .with("mapping", Val::Bool(true))
                            .with("simple_key", Val::Bool(true)),
                    )
                    .await?;
                if world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world.look_up("ruamel.yaml.emitter:AliasEvent").await?,
                    )
                    .await?
                    && !(equal(world, &world.get(&this, "event.style").await?, &text("?")).await?)
                {
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([text(" ")]),
                        )
                        .await?;
                }
            } else {
                world
                    .call(
                        &this,
                        "write_indicator",
                        Args::new([text("?"), Val::Bool(true)]).with("indention", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "states").await?,
                        "append",
                        Args::new([world.get(&this, "expect_block_mapping_value").await?]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "expect_node",
                        Args::default().with("mapping", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_mapping_simple_value`
fn emitter_expect_block_mapping_simple_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([world.get(&this, "event").await?, text("style"), Val::None]),
            )
            .await?,
            &text("?"),
        )
        .await?
        {
            let mut c = Val::None;
            if (equal(world, &world.get(&this, "indent").await?, &Val::Int(0)).await?)
                && (!world.get(&this, "top_level_colon_align").await?.is_none())
            {
                c = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Mul,
                        &text(" "),
                        &op(
                            world,
                            Op::Sub,
                            &world.get(&this, "top_level_colon_align").await?,
                            &world.get(&this, "column").await?,
                        )
                        .await?,
                    )
                    .await?,
                    &world.get(&this, "colon").await?,
                )
                .await?;
            } else {
                c = world.get(&this, "prefixed_colon").await?;
            }
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([c.clone(), Val::Bool(false)]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "states").await?,
                "append",
                Args::new([world.get(&this, "expect_block_mapping_key").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "expect_node",
                Args::default().with("mapping", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.expect_block_mapping_value`
fn emitter_expect_block_mapping_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "write_indent", Args::default()).await?;
        world
            .call(
                &this,
                "write_indicator",
                Args::new([world.get(&this, "prefixed_colon").await?, Val::Bool(true)])
                    .with("indention", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &world.get(&this, "states").await?,
                "append",
                Args::new([world.get(&this, "expect_block_mapping_key").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "expect_node",
                Args::default().with("mapping", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.check_empty_sequence`
fn emitter_check_empty_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world
                            .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                            .await?,
                    )
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "events").await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            world
                                .is_instance(
                                    &item(world, &world.get(&this, "events").await?, &Val::Int(0))
                                        .await?,
                                    &world
                                        .look_up("ruamel.yaml.emitter:SequenceEndEvent")
                                        .await?,
                                )
                                .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `ruamel.yaml.emitter:Emitter.check_empty_mapping`
fn emitter_check_empty_mapping(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world
                            .look_up("ruamel.yaml.emitter:MappingStartEvent")
                            .await?,
                    )
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "events").await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            world
                                .is_instance(
                                    &item(world, &world.get(&this, "events").await?, &Val::Int(0))
                                        .await?,
                                    &world.look_up("ruamel.yaml.emitter:MappingEndEvent").await?,
                                )
                                .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `ruamel.yaml.emitter:Emitter.check_empty_document`
fn emitter_check_empty_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_instance(
                &world.get(&this, "event").await?,
                &world
                    .look_up("ruamel.yaml.emitter:DocumentStartEvent")
                    .await?,
            )
            .await?)
            || !(world.is_true(&world.get(&this, "events").await?).await?)
        {
            return Ok(Val::Bool(false));
        }
        let event = item(world, &world.get(&this, "events").await?, &Val::Int(0)).await?;
        Ok({
            let first_4 = Val::Bool(
                world
                    .is_instance(
                        &event,
                        &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    )
                    .await?,
            );
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(world.get(&event, "anchor").await?.is_none());
                    if world.is_true(&first_3).await? {
                        {
                            let first_2 = Val::Bool(world.get(&event, "tag").await?.is_none());
                            if world.is_true(&first_2).await? {
                                {
                                    let first_1 = world.get(&event, "implicit").await?;
                                    if world.is_true(&first_1).await? {
                                        Val::Bool(
                                            equal(
                                                world,
                                                &world.get(&event, "value").await?,
                                                &text(""),
                                            )
                                            .await?,
                                        )
                                    } else {
                                        first_1
                                    }
                                }
                            } else {
                                first_2
                            }
                        }
                    } else {
                        first_3
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `ruamel.yaml.emitter:Emitter.check_simple_key`
fn emitter_check_simple_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut length = Val::Int(0);
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:NodeEvent").await?,
            )
            .await?
            && (!world.get(&this, "event.anchor").await?.is_none())
        {
            if world.get(&this, "prepared_anchor").await?.is_none() {
                world
                    .set(
                        &this,
                        "prepared_anchor",
                        world
                            .call(
                                &this,
                                "prepare_anchor",
                                Args::new([world.get(&this, "event.anchor").await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
            length = change(
                world,
                Op::Add,
                &length,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "prepared_anchor").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &Val::tuple([
                    world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    world
                        .look_up("ruamel.yaml.emitter:CollectionStartEvent")
                        .await?,
                ]),
            )
            .await?
            && (!world.get(&this, "event.tag").await?.is_none())
        {
            if world.get(&this, "prepared_tag").await?.is_none() {
                world
                    .set(
                        &this,
                        "prepared_tag",
                        world
                            .call(
                                &this,
                                "prepare_tag",
                                Args::new([world.get(&this, "event.ctag").await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
            length = change(
                world,
                Op::Add,
                &length,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "prepared_tag").await?]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
            )
            .await?
        {
            if world.get(&this, "analysis").await?.is_none() {
                world
                    .set(
                        &this,
                        "analysis",
                        world
                            .call(
                                &this,
                                "analyze_scalar",
                                Args::new([world.get(&this, "event.value").await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
            length = change(
                world,
                Op::Add,
                &length,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "analysis.scalar").await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok({
            let first_10 = Val::Bool(
                ordered(
                    world,
                    &length,
                    &world.get(&this, "MAX_SIMPLE_KEY_LENGTH").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            );
            if world.is_true(&first_10).await? {
                {
                    let first_9 = Val::Bool(
                        world
                            .is_instance(
                                &world.get(&this, "event").await?,
                                &world.look_up("ruamel.yaml.emitter:AliasEvent").await?,
                            )
                            .await?,
                    );
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        {
                            let first_7 = {
                                let first_8 = Val::Bool(
                                    world
                                        .is_instance(
                                            &world.get(&this, "event").await?,
                                            &world
                                                .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                                                .await?,
                                        )
                                        .await?,
                                );
                                if world.is_true(&first_8).await? {
                                    Val::Bool(matches!(
                                        world.get(&this, "event.flow_style").await?,
                                        Val::Bool(true)
                                    ))
                                } else {
                                    first_8
                                }
                            };
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                {
                                    let first_5 = {
                                        let first_6 = Val::Bool(
                                            world
                                                .is_instance(
                                                    &world.get(&this, "event").await?,
                                                    &world
                                                        .look_up(
                                                            "ruamel.yaml.emitter:MappingStartEvent",
                                                        )
                                                        .await?,
                                                )
                                                .await?,
                                        );
                                        if world.is_true(&first_6).await? {
                                            Val::Bool(matches!(
                                                world.get(&this, "event.flow_style").await?,
                                                Val::Bool(true)
                                            ))
                                        } else {
                                            first_6
                                        }
                                    };
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        {
                                            let first_2 = {
                                                let first_4 = Val::Bool(world.is_instance(&world.get(&this, "event").await?, &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?).await?);
                                                if world.is_true(&first_4).await? {
                                                    {
                                                        let first_3 = Val::Bool(
                                                            !(world
                                                                .is_true(
                                                                    &world
                                                                        .get(
                                                                            &this,
                                                                            "analysis.empty",
                                                                        )
                                                                        .await?,
                                                                )
                                                                .await?
                                                                && world
                                                                    .is_true(
                                                                        &world
                                                                            .get(&this, "style")
                                                                            .await?,
                                                                    )
                                                                    .await?
                                                                && (!contains(
                                                                    world,
                                                                    &text("'\""),
                                                                    &world
                                                                        .get(&this, "style")
                                                                        .await?,
                                                                )
                                                                .await?)),
                                                        );
                                                        if world.is_true(&first_3).await? {
                                                            Val::Bool(!(world.is_true(&world.get(&this, "analysis.multiline").await?).await?))
                                                        } else {
                                                            first_3
                                                        }
                                                    }
                                                } else {
                                                    first_4
                                                }
                                            };
                                            if world.is_true(&first_2).await? {
                                                first_2
                                            } else {
                                                {
                                                    let first_1 = world
                                                        .call(
                                                            &this,
                                                            "check_empty_sequence",
                                                            Args::default(),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_1).await? {
                                                        first_1
                                                    } else {
                                                        world
                                                            .call(
                                                                &this,
                                                                "check_empty_mapping",
                                                                Args::default(),
                                                            )
                                                            .await?
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                first_10
            }
        })
    })
}

/// `ruamel.yaml.emitter:Emitter.process_anchor`
fn emitter_process_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indicator = locals.take("indicator");
        if world.get(&this, "event.anchor").await?.is_none() {
            world.set(&this, "prepared_anchor", Val::None).await?;
            return Ok(Val::Bool(false));
        }
        if world.get(&this, "prepared_anchor").await?.is_none() {
            world
                .set(
                    &this,
                    "prepared_anchor",
                    world
                        .call(
                            &this,
                            "prepare_anchor",
                            Args::new([world.get(&this, "event.anchor").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if world
            .is_true(&world.get(&this, "prepared_anchor").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &indicator,
                            &world.get(&this, "prepared_anchor").await?,
                        )
                        .await?,
                        Val::Bool(true),
                    ]),
                )
                .await?;
            world.set(&this, "no_newline", Val::Bool(false)).await?;
        }
        world.set(&this, "prepared_anchor", Val::None).await?;
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.emitter:Emitter.process_tag`
fn emitter_process_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = world.get(&this, "event.tag").await?;
        if world
            .is_instance(
                &world.get(&this, "event").await?,
                &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
            )
            .await?
        {
            if world.get(&this, "style").await?.is_none() {
                world
                    .set(
                        &this,
                        "style",
                        world
                            .call(&this, "choose_scalar_style", Args::default())
                            .await?,
                    )
                    .await?;
                if (equal(world, &world.get(&this, "event.value").await?, &text("")).await?)
                    && (equal(world, &world.get(&this, "style").await?, &text("'")).await?)
                    && (equal(world, &tag, &text("tag:yaml.org,2002:null")).await?)
                    && (!world.get(&this, "alt_null").await?.is_none())
                {
                    let new_1 = world.get(&this, "alt_null").await?;
                    world
                        .set(&world.get(&this, "event").await?, "value", new_1)
                        .await?;
                    world.set(&this, "analysis", Val::None).await?;
                    world
                        .set(
                            &this,
                            "style",
                            world
                                .call(&this, "choose_scalar_style", Args::default())
                                .await?,
                        )
                        .await?;
                }
            }
            if (!(world.is_true(&world.get(&this, "canonical").await?).await?) || tag.is_none())
                && (((equal(world, &world.get(&this, "style").await?, &text("")).await?)
                    && world
                        .is_true(
                            &item(
                                world,
                                &world.get(&this, "event.implicit").await?,
                                &Val::Int(0),
                            )
                            .await?,
                        )
                        .await?)
                    || ((!equal(world, &world.get(&this, "style").await?, &text("")).await?)
                        && world
                            .is_true(
                                &item(
                                    world,
                                    &world.get(&this, "event.implicit").await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            )
                            .await?))
            {
                world.set(&this, "prepared_tag", Val::None).await?;
                return Ok(Val::None);
            }
            if world
                .is_true(
                    &item(
                        world,
                        &world.get(&this, "event.implicit").await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?
                && tag.is_none()
            {
                tag = text("!");
                world.set(&this, "prepared_tag", Val::None).await?;
            }
        } else if (!(world.is_true(&world.get(&this, "canonical").await?).await?) || tag.is_none())
            && world
                .is_true(&world.get(&this, "event.implicit").await?)
                .await?
        {
            world.set(&this, "prepared_tag", Val::None).await?;
            return Ok(Val::None);
        }
        if tag.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("tag is not specified")]),
                )
                .await?,
            )
            .await);
        }
        if world.get(&this, "prepared_tag").await?.is_none() {
            world
                .set(
                    &this,
                    "prepared_tag",
                    world
                        .call(
                            &this,
                            "prepare_tag",
                            Args::new([world.get(&this, "event.ctag").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if world
            .is_true(&world.get(&this, "prepared_tag").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "write_indicator",
                    Args::new([world.get(&this, "prepared_tag").await?, Val::Bool(true)]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "sequence_context").await?)
                .await?
                && !(world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?)
                && world
                    .is_instance(
                        &world.get(&this, "event").await?,
                        &world.look_up("ruamel.yaml.emitter:ScalarEvent").await?,
                    )
                    .await?
            {
                world.set(&this, "no_newline", Val::Bool(true)).await?;
            }
        }
        world.set(&this, "prepared_tag", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.choose_scalar_style`
fn emitter_choose_scalar_style(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if (equal(world, &world.get(&this, "event.value").await?, &text("")).await?)
            && (equal(
                world,
                &world.get(&this, "event.ctag.handle").await?,
                &text("!!"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        if world.get(&this, "analysis").await?.is_none() {
            world
                .set(
                    &this,
                    "analysis",
                    world
                        .call(
                            &this,
                            "analyze_scalar",
                            Args::new([world.get(&this, "event.value").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if (equal(world, &world.get(&this, "event.style").await?, &text("\"")).await?)
            || world.is_true(&world.get(&this, "canonical").await?).await?
        {
            return Ok(text("\""));
        }
        if (!(world
            .is_true(&world.get(&this, "event.style").await?)
            .await?)
            || (equal(world, &world.get(&this, "event.style").await?, &text("?")).await?)
            || (equal(world, &world.get(&this, "event.style").await?, &text("-")).await?))
            && (world
                .is_true(
                    &item(
                        world,
                        &world.get(&this, "event.implicit").await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?
                || !(world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.implicit").await?,
                            &Val::Int(2),
                        )
                        .await?,
                    )
                    .await?))
        {
            if !(world
                .is_true(&world.get(&this, "simple_key_context").await?)
                .await?
                && (world
                    .is_true(&world.get(&this, "analysis.empty").await?)
                    .await?
                    || world
                        .is_true(&world.get(&this, "analysis.multiline").await?)
                        .await?))
                && ((world
                    .is_true(&world.get(&this, "flow_level").await?)
                    .await?
                    && world
                        .is_true(&world.get(&this, "analysis.allow_flow_plain").await?)
                        .await?)
                    || (!(world
                        .is_true(&world.get(&this, "flow_level").await?)
                        .await?)
                        && world
                            .is_true(&world.get(&this, "analysis.allow_block_plain").await?)
                            .await?))
            {
                return Ok(text(""));
            }
            if equal(world, &world.get(&this, "event.style").await?, &text("-")).await? {
                return Ok(text(""));
            }
        }
        let new_1 = Val::Bool(true);
        world
            .set(&world.get(&this, "analysis").await?, "allow_block", new_1)
            .await?;
        if world
            .is_true(&world.get(&this, "event.style").await?)
            .await?
            && (contains(world, &text("|>"), &world.get(&this, "event.style").await?).await?)
        {
            if !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
                && !(world
                    .is_true(&world.get(&this, "simple_key_context").await?)
                    .await?)
                && world
                    .is_true(&world.get(&this, "analysis.allow_block").await?)
                    .await?
            {
                return world.get(&this, "event.style").await;
            }
        }
        if !(world
            .is_true(&world.get(&this, "event.style").await?)
            .await?)
            && world
                .is_true(&world.get(&this, "analysis.allow_double_quoted").await?)
                .await?
        {
            if (contains(world, &world.get(&this, "event.value").await?, &text("'")).await?)
                || (contains(world, &world.get(&this, "event.value").await?, &text("\n")).await?)
            {
                return Ok(text("\""));
            }
        }
        if !(world
            .is_true(&world.get(&this, "event.style").await?)
            .await?)
            || (equal(world, &world.get(&this, "event.style").await?, &text("'")).await?)
        {
            if world
                .is_true(&world.get(&this, "analysis.allow_single_quoted").await?)
                .await?
                && !(world
                    .is_true(&world.get(&this, "simple_key_context").await?)
                    .await?
                    && world
                        .is_true(&world.get(&this, "analysis.multiline").await?)
                        .await?)
            {
                return Ok(text("'"));
            }
        }
        Ok(text("\""))
    })
}

/// `ruamel.yaml.emitter:Emitter.process_scalar`
fn emitter_process_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "analysis").await?.is_none() {
            world
                .set(
                    &this,
                    "analysis",
                    world
                        .call(
                            &this,
                            "analyze_scalar",
                            Args::new([world.get(&this, "event.value").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        if world.get(&this, "style").await?.is_none() {
            world
                .set(
                    &this,
                    "style",
                    world
                        .call(&this, "choose_scalar_style", Args::default())
                        .await?,
                )
                .await?;
        }
        let split = Val::Bool(
            !(world
                .is_true(&world.get(&this, "simple_key_context").await?)
                .await?),
        );
        if world
            .is_true(&world.get(&this, "sequence_context").await?)
            .await?
            && !(world
                .is_true(&world.get(&this, "flow_level").await?)
                .await?)
        {
            world.call(&this, "write_indent", Args::default()).await?;
        }
        if equal(world, &world.get(&this, "style").await?, &text("\"")).await? {
            world
                .call(
                    &this,
                    "write_double_quoted",
                    Args::new([world.get(&this, "analysis.scalar").await?, split.clone()]),
                )
                .await?;
        } else if equal(world, &world.get(&this, "style").await?, &text("'")).await? {
            world
                .call(
                    &this,
                    "write_single_quoted",
                    Args::new([world.get(&this, "analysis.scalar").await?, split.clone()]),
                )
                .await?;
        } else if equal(world, &world.get(&this, "style").await?, &text(">")).await? {
            let mut cmx = Val::None;
            let mut done_1 = block(async {
                cmx = item(
                    world,
                    &item(
                        world,
                        &world.get(&this, "event.comment").await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &Val::tuple([
                        world.name("builtins:IndexError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    let _e = Val::from(error_2.clone());
                    done_1 = block(async {
                        cmx = text("");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
            world
                .call(
                    &this,
                    "write_folded",
                    Args::new([world.get(&this, "analysis.scalar").await?, cmx.clone()]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
                && (ordered(
                    world,
                    &world
                        .get(
                            &item(
                                world,
                                &world.get(&this, "event.comment").await?,
                                &Val::Int(0),
                            )
                            .await?,
                            "column",
                        )
                        .await?,
                    &world.get(&this, "indent").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                let new_3 = op(
                    world,
                    Op::Sub,
                    &world.get(&this, "indent").await?,
                    &Val::Int(1),
                )
                .await?;
                world
                    .set(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "column",
                        new_3,
                    )
                    .await?;
            }
        } else if equal(world, &world.get(&this, "style").await?, &text("|")).await? {
            let mut cmx = Val::None;
            let mut done_4 = block(async {
                cmx = item(
                    world,
                    &item(
                        world,
                        &world.get(&this, "event.comment").await?,
                        &Val::Int(1),
                    )
                    .await?,
                    &Val::Int(0),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &Val::tuple([
                        world.name("builtins:IndexError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_4 = block(async {
                        cmx = text("");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_4?;
            world
                .call(
                    &this,
                    "write_literal",
                    Args::new([world.get(&this, "analysis.scalar").await?, cmx.clone()]),
                )
                .await?;
            if world
                .is_true(&world.get(&this, "event.comment").await?)
                .await?
                && world
                    .is_true(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                    )
                    .await?
                && (ordered(
                    world,
                    &world
                        .get(
                            &item(
                                world,
                                &world.get(&this, "event.comment").await?,
                                &Val::Int(0),
                            )
                            .await?,
                            "column",
                        )
                        .await?,
                    &world.get(&this, "indent").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                let new_6 = op(
                    world,
                    Op::Sub,
                    &world.get(&this, "indent").await?,
                    &Val::Int(1),
                )
                .await?;
                world
                    .set(
                        &item(
                            world,
                            &world.get(&this, "event.comment").await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "column",
                        new_6,
                    )
                    .await?;
            }
        } else {
            world
                .call(
                    &this,
                    "write_plain",
                    Args::new([world.get(&this, "analysis.scalar").await?, split.clone()]),
                )
                .await?;
        }
        world.set(&this, "analysis", Val::None).await?;
        world.set(&this, "style", Val::None).await?;
        if world
            .is_true(&world.get(&this, "event.comment").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "write_post_comment",
                    Args::new([world.get(&this, "event").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.prepare_version`
fn emitter_prepare_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        let [part_1, part_2] = unpack(world, &version).await?;
        let major = part_1;
        let minor = part_2;
        if !equal(world, &major, &Val::Int(1)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("unsupported YAML version: ");
                        shown_3 += &shown(world, &major, ' ', "d").await?;
                        shown_3.push_str(".");
                        shown_3 += &shown(world, &minor, ' ', "d").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &major, ' ', "d").await?;
            shown_4.push_str(".");
            shown_4 += &shown(world, &minor, ' ', "d").await?;
            Val::from(shown_4)
        })
    })
}

/// `ruamel.yaml.emitter:Emitter.prepare_tag_handle`
fn emitter_prepare_tag_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handle = locals.take("handle");
        if !world.is_true(&handle).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("tag handle must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        if (!equal(
            world,
            &item(world, &handle, &Val::Int(0)).await?,
            &text("!"),
        )
        .await?)
            || (!equal(
                world,
                &item(world, &handle, &Val::Int(-1)).await?,
                &text("!"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("tag handle must start and end with '!': ");
                        shown_1 += &shown(world, &handle, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut each_2 = Each::of(
            world,
            &item(
                world,
                &handle,
                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let ch = thing_3;
            if !(('compare: {
                let side_7 = text("0");
                let side_5 = ch.clone();
                if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_6 = text("9");
                if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_10 = text("A");
                let side_8 = ch.clone();
                if !(ordered(world, &side_10, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_9 = text("Z");
                if !(ordered(world, &side_8, &side_9, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_13 = text("a");
                let side_11 = ch.clone();
                if !(ordered(world, &side_13, &side_11, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_12 = text("z");
                if !(ordered(world, &side_11, &side_12, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || (contains(world, &text("-_"), &ch).await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.emitter:EmitterError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("invalid character ");
                            shown_4 += &shown(world, &ch, 'r', "").await?;
                            shown_4.push_str(" in the tag handle: ");
                            shown_4 += &shown(world, &handle, 'r', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(handle.clone())
    })
}

/// `ruamel.yaml.emitter:Emitter.prepare_tag_prefix`
fn emitter_prepare_tag_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefix = locals.take("prefix");
        if !world.is_true(&prefix).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("tag prefix must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        let chunks = list(vec![]);
        let value_1 = Val::Int(0);
        let mut start = value_1.clone();
        let mut end = value_1.clone();
        if equal(
            world,
            &item(world, &prefix, &Val::Int(0)).await?,
            &text("!"),
        )
        .await?
        {
            end = Val::Int(1);
        }
        let mut ch_set = text("-;/?:@&=+$,_.~*'()[]");
        if world.is_true(&world.get(&this, "dumper").await?).await? {
            let version = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "dumper").await?,
                    text("version"),
                    Val::tuple([Val::Int(1), Val::Int(2)]),
                ]),
            )
            .await?;
            if version.is_none()
                || (ordered(
                    world,
                    &version,
                    &Val::tuple([Val::Int(1), Val::Int(2)]),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                ch_set = change(world, Op::Add, &ch_set, &text("#")).await?;
            }
        }
        let mut data = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let mut ch = item(world, &prefix, &end).await?;
            if ('compare: {
                let side_4 = text("0");
                let side_2 = ch.clone();
                if !(ordered(world, &side_4, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_3 = text("9");
                if !(ordered(world, &side_2, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_7 = text("A");
                let side_5 = ch.clone();
                if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_6 = text("Z");
                if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_10 = text("a");
                let side_8 = ch.clone();
                if !(ordered(world, &side_10, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_9 = text("z");
                if !(ordered(world, &side_8, &side_9, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || (contains(world, &ch_set, &ch).await?)
            {
                end = change(world, Op::Add, &end, &Val::Int(1)).await?;
            } else {
                if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([item(
                                world,
                                &prefix,
                                &slice(world, start.clone(), end.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?;
                }
                let value_11 = op(world, Op::Add, &end, &Val::Int(1)).await?;
                start = value_11.clone();
                end = value_11.clone();
                data = ch.clone();
                let mut each_12 = Each::of(world, &data).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    ch = thing_13;
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([{
                                let mut shown_14 = String::new();
                                shown_14.push_str("%");
                                shown_14 += &shown(
                                    world,
                                    &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                                    ' ',
                                    "02X",
                                )
                                .await?;
                                Val::from(shown_14)
                            }]),
                        )
                        .await?;
                }
            }
        }
        if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([item(
                        world,
                        &prefix,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(&text(""), "join", Args::new([chunks.clone()]))
            .await
    })
}

/// `ruamel.yaml.emitter:Emitter.prepare_tag`
fn emitter_prepare_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut tag = locals.take("tag");
        if !world.is_true(&tag).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("tag must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        tag = call(world, "builtins:str", Args::new([tag.clone()])).await?;
        if (equal(world, &tag, &text("!")).await?) || (equal(world, &tag, &text("!!")).await?) {
            return Ok(tag.clone());
        }
        let mut handle = Val::None;
        let mut suffix = tag.clone();
        let prefixes = call(
            world,
            "builtins:sorted",
            Args::new([world
                .call(
                    &world.get(&this, "tag_prefixes").await?,
                    "keys",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let mut each_1 = Each::of(world, &prefixes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prefix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&tag, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
                && ((equal(world, &prefix, &text("!")).await?)
                    || (ordered(
                        world,
                        &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        &call(world, "builtins:len", Args::new([tag.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?))
            {
                handle = item(world, &world.get(&this, "tag_prefixes").await?, &prefix).await?;
                suffix = item(
                    world,
                    &tag,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
            }
        }
        let chunks = list(vec![]);
        let value_3 = Val::Int(0);
        let mut start = value_3.clone();
        let mut end = value_3.clone();
        let mut ch_set = text("-;/?:@&=+$,_.~*'()[]");
        if world.is_true(&world.get(&this, "dumper").await?).await? {
            let version = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "dumper").await?,
                    text("version"),
                    Val::tuple([Val::Int(1), Val::Int(2)]),
                ]),
            )
            .await?;
            if version.is_none()
                || (ordered(
                    world,
                    &version,
                    &Val::tuple([Val::Int(1), Val::Int(2)]),
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                ch_set = change(world, Op::Add, &ch_set, &text("#")).await?;
            }
        }
        let mut data = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([suffix.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let mut ch = item(world, &suffix, &end).await?;
            if ('compare: {
                let side_6 = text("0");
                let side_4 = ch.clone();
                if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_5 = text("9");
                if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_9 = text("A");
                let side_7 = ch.clone();
                if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_8 = text("Z");
                if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || ('compare: {
                let side_12 = text("a");
                let side_10 = ch.clone();
                if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_11 = text("z");
                if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            }) || (contains(world, &ch_set, &ch).await?)
                || ((equal(world, &ch, &text("!")).await?)
                    && (!equal(world, &handle, &text("!")).await?))
            {
                end = change(world, Op::Add, &end, &Val::Int(1)).await?;
            } else {
                if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([item(
                                world,
                                &suffix,
                                &slice(world, start.clone(), end.clone(), Val::None).await?,
                            )
                            .await?]),
                        )
                        .await?;
                }
                let value_13 = op(world, Op::Add, &end, &Val::Int(1)).await?;
                start = value_13.clone();
                end = value_13.clone();
                data = ch.clone();
                let mut each_14 = Each::of(world, &data).await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    ch = thing_15;
                    world
                        .call(
                            &chunks,
                            "append",
                            Args::new([{
                                let mut shown_16 = String::new();
                                shown_16.push_str("%");
                                shown_16 += &shown(
                                    world,
                                    &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                                    ' ',
                                    "02X",
                                )
                                .await?;
                                Val::from(shown_16)
                            }]),
                        )
                        .await?;
                }
            }
        }
        if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
            world
                .call(
                    &chunks,
                    "append",
                    Args::new([item(
                        world,
                        &suffix,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
        }
        let suffix_text = world
            .call(&text(""), "join", Args::new([chunks.clone()]))
            .await?;
        if world.is_true(&handle).await? {
            return Ok({
                let mut shown_17 = String::new();
                shown_17 += &shown(world, &handle, 's', "").await?;
                shown_17 += &shown(world, &suffix_text, 's', "").await?;
                Val::from(shown_17)
            });
        } else {
            return Ok({
                let mut shown_18 = String::new();
                shown_18.push_str("!<");
                shown_18 += &shown(world, &suffix_text, 's', "").await?;
                shown_18.push_str(">");
                Val::from(shown_18)
            });
        }
    })
}

/// `ruamel.yaml.emitter:Emitter.prepare_anchor`
fn emitter_prepare_anchor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let anchor = locals.take("anchor");
        if !world.is_true(&anchor).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("anchor must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(world, &anchor).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let ch = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "ruamel.yaml.emitter:check_anchorname_char",
                        Args::new([ch.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.emitter:EmitterError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("invalid character ");
                            shown_3 += &shown(world, &ch, 'r', "").await?;
                            shown_3.push_str(" in the anchor: ");
                            shown_3 += &shown(world, &anchor, 'r', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(anchor.clone())
    })
}

/// `ruamel.yaml.emitter:Emitter.analyze_scalar`
fn emitter_analyze_scalar(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scalar = locals.take("scalar");
        if !world.is_true(&scalar).await? {
            return call(
                world,
                "ruamel.yaml.emitter:ScalarAnalysis",
                Args::default()
                    .with("scalar", scalar.clone())
                    .with("empty", Val::Bool(true))
                    .with("multiline", Val::Bool(false))
                    .with("allow_flow_plain", Val::Bool(false))
                    .with("allow_block_plain", Val::Bool(true))
                    .with("allow_single_quoted", Val::Bool(true))
                    .with("allow_double_quoted", Val::Bool(true))
                    .with("allow_block", Val::Bool(false)),
            )
            .await;
        }
        let mut block_indicators = Val::Bool(false);
        let mut flow_indicators = Val::Bool(false);
        let mut line_breaks = Val::Bool(false);
        let mut special_characters = Val::Bool(false);
        let mut leading_space = Val::Bool(false);
        let mut leading_break = Val::Bool(false);
        let mut trailing_space = Val::Bool(false);
        let mut trailing_break = Val::Bool(false);
        let mut break_space = Val::Bool(false);
        let mut space_break = Val::Bool(false);
        if world
            .is_true(
                &world
                    .call(&scalar, "startswith", Args::new([text("---")]))
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(&scalar, "startswith", Args::new([text("...")]))
                        .await?,
                )
                .await?
        {
            block_indicators = Val::Bool(true);
            flow_indicators = Val::Bool(true);
        }
        let mut preceeded_by_whitespace = Val::Bool(true);
        let mut followed_by_whitespace = Val::Bool(
            (equal(
                world,
                &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                || (contains(
                    world,
                    &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}"),
                    &item(world, &scalar, &Val::Int(1)).await?,
                )
                .await?),
        );
        let mut previous_space = Val::Bool(false);
        let mut previous_break = Val::Bool(false);
        let mut index = Val::Int(0);
        while ordered(
            world,
            &index,
            &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let ch = item(world, &scalar, &index).await?;
            if equal(world, &index, &Val::Int(0)).await? {
                if contains(world, &text("#,[]{}&*!|>'\"%@`"), &ch).await? {
                    flow_indicators = Val::Bool(true);
                    block_indicators = Val::Bool(true);
                }
                if contains(world, &text("?:"), &ch).await? {
                    if equal(
                        world,
                        &world.get(&this, "serializer.use_version").await?,
                        &Val::tuple([Val::Int(1), Val::Int(1)]),
                    )
                    .await?
                    {
                        flow_indicators = Val::Bool(true);
                    } else if equal(
                        world,
                        &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?
                    {
                        flow_indicators = Val::Bool(true);
                    }
                    if world.is_true(&followed_by_whitespace).await? {
                        block_indicators = Val::Bool(true);
                    }
                }
                if (equal(world, &ch, &text("-")).await?)
                    && world.is_true(&followed_by_whitespace).await?
                {
                    flow_indicators = Val::Bool(true);
                    block_indicators = Val::Bool(true);
                }
            } else {
                if contains(world, &text(",[]{}"), &ch).await? {
                    flow_indicators = Val::Bool(true);
                }
                if (equal(world, &ch, &text("?")).await?)
                    && (equal(
                        world,
                        &world.get(&this, "serializer.use_version").await?,
                        &Val::tuple([Val::Int(1), Val::Int(1)]),
                    )
                    .await?)
                {
                    flow_indicators = Val::Bool(true);
                }
                if equal(world, &ch, &text(":")).await? {
                    if world.is_true(&followed_by_whitespace).await? {
                        flow_indicators = Val::Bool(true);
                        block_indicators = Val::Bool(true);
                    }
                }
                if (equal(world, &ch, &text("#")).await?)
                    && world.is_true(&preceeded_by_whitespace).await?
                {
                    flow_indicators = Val::Bool(true);
                    block_indicators = Val::Bool(true);
                }
            }
            if contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await? {
                line_breaks = Val::Bool(true);
            }
            if !((equal(world, &ch, &text("\n")).await?)
                || ('compare: {
                    let side_12 = text(" ");
                    let side_10 = ch.clone();
                    if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_11 = text("~");
                    if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                }))
            {
                if ((equal(world, &ch, &text("\u{85}")).await?)
                    || ('compare: {
                        let side_3 = text("\u{a0}");
                        let side_1 = ch.clone();
                        if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_2 = text("\u{d7ff}");
                        if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    })
                    || ('compare: {
                        let side_6 = text("\u{e000}");
                        let side_4 = ch.clone();
                        if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_5 = text("�");
                        if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    })
                    || (world
                        .is_true(&world.get(&this, "unicode_supplementary").await?)
                        .await?
                        && ('compare: {
                            let side_9 = text("𐀀");
                            let side_7 = ch.clone();
                            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            let side_8 = text("\u{10ffff}");
                            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le)
                                .await?)
                            {
                                break 'compare false;
                            }
                            true
                        })))
                    && (!equal(world, &ch, &text("\u{feff}")).await?)
                {
                    if !(world
                        .is_true(&world.get(&this, "allow_unicode").await?)
                        .await?)
                    {
                        special_characters = Val::Bool(true);
                    }
                } else {
                    special_characters = Val::Bool(true);
                }
            }
            if equal(world, &ch, &text(" ")).await? {
                if equal(world, &index, &Val::Int(0)).await? {
                    leading_space = Val::Bool(true);
                }
                if equal(
                    world,
                    &index,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
                {
                    trailing_space = Val::Bool(true);
                }
                if world.is_true(&previous_break).await? {
                    break_space = Val::Bool(true);
                }
                previous_space = Val::Bool(true);
                previous_break = Val::Bool(false);
            } else if contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await? {
                if equal(world, &index, &Val::Int(0)).await? {
                    leading_break = Val::Bool(true);
                }
                if equal(
                    world,
                    &index,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
                {
                    trailing_break = Val::Bool(true);
                }
                if world.is_true(&previous_space).await? {
                    space_break = Val::Bool(true);
                }
                previous_space = Val::Bool(false);
                previous_break = Val::Bool(true);
            } else {
                previous_space = Val::Bool(false);
                previous_break = Val::Bool(false);
            }
            index = change(world, Op::Add, &index, &Val::Int(1)).await?;
            preceeded_by_whitespace =
                Val::Bool(contains(world, &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}"), &ch).await?);
            followed_by_whitespace = Val::Bool(
                (ordered(
                    world,
                    &op(world, Op::Add, &index, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([scalar.clone()])).await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
                    || (contains(
                        world,
                        &text("\u{0} \t\r\n\u{85}\u{2028}\u{2029}"),
                        &item(
                            world,
                            &scalar,
                            &op(world, Op::Add, &index, &Val::Int(1)).await?,
                        )
                        .await?,
                    )
                    .await?),
            );
        }
        let mut allow_flow_plain = Val::Bool(true);
        let mut allow_block_plain = Val::Bool(true);
        let mut allow_single_quoted = Val::Bool(true);
        let allow_double_quoted = Val::Bool(true);
        let mut allow_block = Val::Bool(true);
        if world.is_true(&leading_space).await?
            || world.is_true(&leading_break).await?
            || world.is_true(&trailing_space).await?
            || world.is_true(&trailing_break).await?
        {
            let value_13 = Val::Bool(false);
            allow_flow_plain = value_13.clone();
            allow_block_plain = value_13.clone();
        }
        if world.is_true(&trailing_space).await? {
            allow_block = Val::Bool(false);
        }
        if world.is_true(&break_space).await? {
            let value_14 = Val::Bool(false);
            allow_flow_plain = value_14.clone();
            allow_block_plain = value_14.clone();
            allow_single_quoted = value_14.clone();
        }
        if world.is_true(&special_characters).await? {
            let value_15 = Val::Bool(false);
            allow_flow_plain = value_15.clone();
            allow_block_plain = value_15.clone();
            allow_single_quoted = value_15.clone();
            allow_block = value_15.clone();
        } else if world.is_true(&space_break).await? {
            let value_16 = Val::Bool(false);
            allow_flow_plain = value_16.clone();
            allow_block_plain = value_16.clone();
            allow_single_quoted = value_16.clone();
            if !(world
                .is_true(&world.get(&this, "allow_space_break").await?)
                .await?)
            {
                allow_block = Val::Bool(false);
            }
        }
        if world.is_true(&line_breaks).await? {
            let value_17 = Val::Bool(false);
            allow_flow_plain = value_17.clone();
            allow_block_plain = value_17.clone();
        }
        if world.is_true(&flow_indicators).await? {
            allow_flow_plain = Val::Bool(false);
        }
        if world.is_true(&block_indicators).await? {
            allow_block_plain = Val::Bool(false);
        }
        call(
            world,
            "ruamel.yaml.emitter:ScalarAnalysis",
            Args::default()
                .with("scalar", scalar.clone())
                .with("empty", Val::Bool(false))
                .with("multiline", line_breaks.clone())
                .with("allow_flow_plain", allow_flow_plain.clone())
                .with("allow_block_plain", allow_block_plain.clone())
                .with("allow_single_quoted", allow_single_quoted.clone())
                .with("allow_double_quoted", allow_double_quoted.clone())
                .with("allow_block", allow_block.clone()),
        )
        .await
    })
}

/// `ruamel.yaml.emitter:Emitter.flush_stream`
fn emitter_flush_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "stream").await?, text("flush")]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(&world.get(&this, "stream").await?, "flush", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_stream_start`
fn emitter_write_stream_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "encoding").await?).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "encoding").await?,
                            "startswith",
                            Args::new([text("utf-16")]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &world.get(&this, "stream").await?,
                    "write",
                    Args::new([world
                        .call(
                            &text("\u{feff}"),
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_stream_end`
fn emitter_write_stream_end(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "flush_stream", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_indicator`
fn emitter_write_indicator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indicator = locals.take("indicator");
        let need_whitespace = locals.take("need_whitespace");
        let whitespace = locals.take("whitespace");
        let indention = locals.take("indention");
        let mut data = Val::None;
        if world
            .is_true(&world.get(&this, "whitespace").await?)
            .await?
            || !world.is_true(&need_whitespace).await?
        {
            data = indicator.clone();
        } else {
            data = op(world, Op::Add, &text(" "), &indicator).await?;
        }
        world.set(&this, "whitespace", whitespace.clone()).await?;
        world
            .set(&this, "indention", {
                let first_1 = world.get(&this, "indention").await?;
                if world.is_true(&first_1).await? {
                    indention.clone()
                } else {
                    first_1
                }
            })
            .await?;
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "column").await?,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
        )
        .await?;
        world.set(&own_2, "column", new).await?;
        world.set(&this, "open_ended", Val::Bool(false)).await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?,
            )
            .await?
        {
            data = world
                .call(
                    &data,
                    "encode",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "stream").await?,
                "write",
                Args::new([data.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_indent`
fn emitter_write_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indent = {
            let first_1 = world.get(&this, "indent").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(0)
            }
        };
        if !(world.is_true(&world.get(&this, "indention").await?).await?)
            || (ordered(
                world,
                &world.get(&this, "column").await?,
                &indent,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || ((equal(world, &world.get(&this, "column").await?, &indent).await?)
                && !(world
                    .is_true(&world.get(&this, "whitespace").await?)
                    .await?))
        {
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([world.get(&this, "no_newline").await?]),
                    )
                    .await?,
                )
                .await?
            {
                world.set(&this, "no_newline", Val::Bool(false)).await?;
            } else {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
            }
        }
        if ordered(
            world,
            &world.get(&this, "column").await?,
            &indent,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            world.set(&this, "whitespace", Val::Bool(true)).await?;
            let mut data = op(
                world,
                Op::Mul,
                &text(" "),
                &op(world, Op::Sub, &indent, &world.get(&this, "column").await?).await?,
            )
            .await?;
            world.set(&this, "column", indent.clone()).await?;
            if world.is_true(&world.get(&this, "encoding").await?).await? {
                data = world
                    .call(
                        &data,
                        "encode",
                        Args::new([world.get(&this, "encoding").await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "stream").await?,
                    "write",
                    Args::new([data.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_line_break`
fn emitter_write_line_break(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut data = locals.take("data");
        if data.is_none() {
            data = world.get(&this, "best_line_break").await?;
        }
        world.set(&this, "whitespace", Val::Bool(true)).await?;
        world.set(&this, "indention", Val::Bool(true)).await?;
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "line").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "line", new).await?;
        world.set(&this, "column", Val::Int(0)).await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:bool",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?,
            )
            .await?
        {
            data = world
                .call(
                    &data,
                    "encode",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "stream").await?,
                "write",
                Args::new([data.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_version_directive`
fn emitter_write_version_directive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let version_text = locals.take("version_text");
        let mut data = {
            let mut shown_1 = String::new();
            shown_1.push_str("%YAML ");
            shown_1 += &shown(world, &version_text, 's', "").await?;
            Val::from(shown_1)
        };
        if world.is_true(&world.get(&this, "encoding").await?).await? {
            data = world
                .call(
                    &data,
                    "encode",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "stream").await?,
                "write",
                Args::new([data.clone()]),
            )
            .await?;
        world
            .call(&this, "write_line_break", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_tag_directive`
fn emitter_write_tag_directive(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handle_text = locals.take("handle_text");
        let prefix_text = locals.take("prefix_text");
        let mut data = {
            let mut shown_1 = String::new();
            shown_1.push_str("%TAG ");
            shown_1 += &shown(world, &handle_text, 's', "").await?;
            shown_1.push_str(" ");
            shown_1 += &shown(world, &prefix_text, 's', "").await?;
            Val::from(shown_1)
        };
        if world.is_true(&world.get(&this, "encoding").await?).await? {
            data = world
                .call(
                    &data,
                    "encode",
                    Args::new([world.get(&this, "encoding").await?]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "stream").await?,
                "write",
                Args::new([data.clone()]),
            )
            .await?;
        world
            .call(&this, "write_line_break", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_single_quoted`
fn emitter_write_single_quoted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let split = locals.take("split");
        if world
            .is_true(&world.get(&this, "root_context").await?)
            .await?
        {
            if !world.get(&this, "requested_indent").await?.is_none() {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
                if !equal(
                    world,
                    &world.get(&this, "requested_indent").await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world.call(&this, "write_indent", Args::default()).await?;
                }
            }
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([text("'"), Val::Bool(true)]),
            )
            .await?;
        let mut spaces = Val::Bool(false);
        let mut breaks = Val::Bool(false);
        let value_1 = Val::Int(0);
        let mut start = value_1.clone();
        let mut end = value_1.clone();
        let mut data = Val::None;
        let mut br = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut ch = Val::None;
            if ordered(
                world,
                &end,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                ch = item(world, &text_, &end).await?;
            }
            if world.is_true(&spaces).await? {
                if ch.is_none() || (!equal(world, &ch, &text(" ")).await?) {
                    if (equal(
                        world,
                        &op(world, Op::Add, &start, &Val::Int(1)).await?,
                        &end,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &world.get(&this, "column").await?,
                            &world.get(&this, "best_width").await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                        && world.is_true(&split).await?
                        && (!equal(world, &start, &Val::Int(0)).await?)
                        && (!equal(
                            world,
                            &end,
                            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                        )
                        .await?)
                    {
                        world.call(&this, "write_indent", Args::default()).await?;
                    } else {
                        data = item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?;
                        let own_2 = this.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_2, "column").await?,
                            &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        )
                        .await?;
                        world.set(&own_2, "column", new).await?;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world.get(&this, "encoding").await?]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            data = world
                                .call(
                                    &data,
                                    "encode",
                                    Args::new([world.get(&this, "encoding").await?]),
                                )
                                .await?;
                        }
                        world
                            .call(
                                &world.get(&this, "stream").await?,
                                "write",
                                Args::new([data.clone()]),
                            )
                            .await?;
                    }
                    start = end.clone();
                }
            } else if world.is_true(&breaks).await? {
                if ch.is_none()
                    || (!contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?)
                {
                    if equal(world, &item(world, &text_, &start).await?, &text("\n")).await? {
                        world
                            .call(&this, "write_line_break", Args::default())
                            .await?;
                    }
                    let mut each_3 = Each::of(
                        world,
                        &item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        br = thing_4;
                        if equal(world, &br, &text("\n")).await? {
                            world
                                .call(&this, "write_line_break", Args::default())
                                .await?;
                        } else {
                            world
                                .call(&this, "write_line_break", Args::new([br.clone()]))
                                .await?;
                        }
                    }
                    world.call(&this, "write_indent", Args::default()).await?;
                    start = end.clone();
                }
            } else if ch.is_none()
                || (contains(world, &text(" \n\u{85}\u{2028}\u{2029}"), &ch).await?)
                || (equal(world, &ch, &text("'")).await?)
            {
                if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
                    data = item(
                        world,
                        &text_,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?;
                    let own_5 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_5, "column").await?,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    )
                    .await?;
                    world.set(&own_5, "column", new).await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        data = world
                            .call(
                                &data,
                                "encode",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([data.clone()]),
                        )
                        .await?;
                    start = end.clone();
                }
            }
            if equal(world, &ch, &text("'")).await? {
                data = text("''");
                let own_6 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "column").await?,
                    &Val::Int(2),
                )
                .await?;
                world.set(&own_6, "column", new).await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    data = world
                        .call(
                            &data,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "stream").await?,
                        "write",
                        Args::new([data.clone()]),
                    )
                    .await?;
                start = op(world, Op::Add, &end, &Val::Int(1)).await?;
            }
            if !ch.is_none() {
                spaces = Val::Bool(equal(world, &ch, &text(" ")).await?);
                breaks = Val::Bool(contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?);
            }
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([text("'"), Val::Bool(false)]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_double_quoted`
fn emitter_write_double_quoted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let split = locals.take("split");
        if world
            .is_true(&world.get(&this, "root_context").await?)
            .await?
        {
            if !world.get(&this, "requested_indent").await?.is_none() {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
                if !equal(
                    world,
                    &world.get(&this, "requested_indent").await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world.call(&this, "write_indent", Args::default()).await?;
                }
            }
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([text("\""), Val::Bool(true)]),
            )
            .await?;
        let value_1 = Val::Int(0);
        let mut start = value_1.clone();
        let mut end = value_1.clone();
        let mut data = Val::None;
        let mut need_backslash = Val::None;
        let mut space_pos = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut ch = Val::None;
            if ordered(
                world,
                &end,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                ch = item(world, &text_, &end).await?;
            }
            if ch.is_none()
                || (contains(world, &text("\"\\\u{85}\u{2028}\u{2029}\u{feff}"), &ch).await?)
                || !(('compare: {
                    let side_6 = text(" ");
                    let side_4 = ch.clone();
                    if !(ordered(world, &side_6, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    let side_5 = text("~");
                    if !(ordered(world, &side_4, &side_5, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                }) || (world
                    .is_true(&world.get(&this, "allow_unicode").await?)
                    .await?
                    && (('compare: {
                        let side_9 = text("\u{a0}");
                        let side_7 = ch.clone();
                        if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_8 = text("\u{d7ff}");
                        if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    }) || ('compare: {
                        let side_12 = text("\u{e000}");
                        let side_10 = ch.clone();
                        if !(ordered(world, &side_12, &side_10, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_11 = text("�");
                        if !(ordered(world, &side_10, &side_11, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    }) || ('compare: {
                        let side_15 = text("𐀀");
                        let side_13 = ch.clone();
                        if !(ordered(world, &side_15, &side_13, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_14 = text("\u{10ffff}");
                        if !(ordered(world, &side_13, &side_14, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    }))))
            {
                if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
                    data = item(
                        world,
                        &text_,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?;
                    let own_2 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_2, "column").await?,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    )
                    .await?;
                    world.set(&own_2, "column", new).await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        data = world
                            .call(
                                &data,
                                "encode",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([data.clone()]),
                        )
                        .await?;
                    start = end.clone();
                }
                if !ch.is_none() {
                    if contains(world, &world.get(&this, "ESCAPE_REPLACEMENTS").await?, &ch).await?
                    {
                        data = op(
                            world,
                            Op::Add,
                            &text("\\"),
                            &item(world, &world.get(&this, "ESCAPE_REPLACEMENTS").await?, &ch)
                                .await?,
                        )
                        .await?;
                    } else if ordered(world, &ch, &text("ÿ"), std::cmp::Ordering::is_le).await? {
                        data = op(
                            world,
                            Op::Mod,
                            &text("\\x%02X"),
                            &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                        )
                        .await?;
                    } else if ordered(world, &ch, &text("\u{ffff}"), std::cmp::Ordering::is_le)
                        .await?
                    {
                        data = op(
                            world,
                            Op::Mod,
                            &text("\\u%04X"),
                            &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                        )
                        .await?;
                    } else {
                        data = op(
                            world,
                            Op::Mod,
                            &text("\\U%08X"),
                            &call(world, "builtins:ord", Args::new([ch.clone()])).await?,
                        )
                        .await?;
                    }
                    let own_3 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_3, "column").await?,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    )
                    .await?;
                    world.set(&own_3, "column", new).await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        data = world
                            .call(
                                &data,
                                "encode",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([data.clone()]),
                        )
                        .await?;
                    start = op(world, Op::Add, &end, &Val::Int(1)).await?;
                }
            }
            if ('compare: {
                let side_24 = Val::Int(0);
                let side_22 = end.clone();
                if !(ordered(world, &side_24, &side_22, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_23 = op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                    &Val::Int(1),
                )
                .await?;
                if !(ordered(world, &side_22, &side_23, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            }) && ((equal(world, &ch, &text(" ")).await?)
                || (ordered(world, &start, &end, std::cmp::Ordering::is_ge).await?))
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &world.get(&this, "column").await?,
                        &op(world, Op::Sub, &end, &start).await?,
                    )
                    .await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                && world.is_true(&split).await?
            {
                need_backslash = Val::Bool(true);
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                    &end,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    let mut done_16 = block(async {
                        space_pos = world
                            .call(&text_, "index", Args::new([text(" "), end.clone()]))
                            .await?;
                        let mut done_17 = block(async {
                            space_pos = world
                                .call(
                                    &text_,
                                    "index",
                                    Args::new([text("\n"), end.clone(), space_pos.clone()]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_18) = &done_17 {
                            let error_18 = error_18.clone();
                            if takes(
                                world,
                                &error_18,
                                &Val::tuple([
                                    world.name("builtins:ValueError")?,
                                    world.name("builtins:IndexError")?,
                                ]),
                            )
                            .await?
                            {
                                done_17 = block(async { Ok(Flow::Next) }).await;
                            }
                        }
                        done_17?;
                        if (equal(world, &item(world, &text_, &space_pos).await?, &text("\n"))
                            .await?)
                            && (!equal(
                                world,
                                &item(
                                    world,
                                    &text_,
                                    &op(world, Op::Add, &space_pos, &Val::Int(1)).await?,
                                )
                                .await?,
                                &text(" "),
                            )
                            .await?)
                        {
                        } else if (!contains(
                            world,
                            &item(
                                world,
                                &text_,
                                &slice(world, end.clone(), space_pos.clone(), Val::None).await?,
                            )
                            .await?,
                            &text("\""),
                        )
                        .await?)
                            && (!contains(
                                world,
                                &item(
                                    world,
                                    &text_,
                                    &slice(world, end.clone(), space_pos.clone(), Val::None)
                                        .await?,
                                )
                                .await?,
                                &text("'"),
                            )
                            .await?)
                            && (!contains(
                                world,
                                &text(" \n"),
                                &item(
                                    world,
                                    &text_,
                                    &op(world, Op::Add, &space_pos, &Val::Int(1)).await?,
                                )
                                .await?,
                            )
                            .await?)
                            && (!equal(
                                world,
                                &item(
                                    world,
                                    &text_,
                                    &slice(
                                        world,
                                        op(world, Op::Sub, &end, &Val::Int(1)).await?,
                                        op(world, Op::Add, &end, &Val::Int(1)).await?,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                &text("  "),
                            )
                            .await?)
                            && (!equal(world, &start, &end).await?)
                        {
                            need_backslash = Val::Bool(false);
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_19) = &done_16 {
                        let error_19 = error_19.clone();
                        if takes(
                            world,
                            &error_19,
                            &Val::tuple([
                                world.name("builtins:ValueError")?,
                                world.name("builtins:IndexError")?,
                            ]),
                        )
                        .await?
                        {
                            done_16 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    done_16?;
                }
                data = op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(world, start.clone(), end.clone(), Val::None).await?,
                    )
                    .await?,
                    &if world.is_true(&need_backslash).await? {
                        text("\\")
                    } else {
                        text("")
                    },
                )
                .await?;
                if ordered(world, &start, &end, std::cmp::Ordering::is_lt).await? {
                    start = end.clone();
                }
                let own_20 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_20, "column").await?,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                )
                .await?;
                world.set(&own_20, "column", new).await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    data = world
                        .call(
                            &data,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "stream").await?,
                        "write",
                        Args::new([data.clone()]),
                    )
                    .await?;
                world.call(&this, "write_indent", Args::default()).await?;
                world.set(&this, "whitespace", Val::Bool(false)).await?;
                world.set(&this, "indention", Val::Bool(false)).await?;
                if equal(world, &item(world, &text_, &start).await?, &text(" ")).await? {
                    if !world.is_true(&need_backslash).await? {
                        start = change(world, Op::Add, &start, &Val::Int(1)).await?;
                    }
                    data = if world.is_true(&need_backslash).await? {
                        text("\\")
                    } else {
                        text("")
                    };
                    let own_21 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_21, "column").await?,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                    )
                    .await?;
                    world.set(&own_21, "column", new).await?;
                    if world
                        .is_true(
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        data = world
                            .call(
                                &data,
                                "encode",
                                Args::new([world.get(&this, "encoding").await?]),
                            )
                            .await?;
                    }
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([data.clone()]),
                        )
                        .await?;
                }
            }
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([text("\""), Val::Bool(false)]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.determine_block_hints`
fn emitter_determine_block_hints(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut indent = Val::Int(0);
        let mut indicator = text("");
        let mut hints = text("");
        if world.is_true(&text_).await? {
            if contains(
                world,
                &text(" \n\u{85}\u{2028}\u{2029}"),
                &item(world, &text_, &Val::Int(0)).await?,
            )
            .await?
            {
                indent = Val::Int(2);
                hints = change(
                    world,
                    Op::Add,
                    &hints,
                    &call(world, "builtins:str", Args::new([indent.clone()])).await?,
                )
                .await?;
            } else if world
                .is_true(&world.get(&this, "root_context").await?)
                .await?
            {
                let mut position = Val::None;
                let mut each_1 = Each::of(world, &list(vec![text("---"), text("...")])).await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    let end = thing_2;
                    position = Val::Int(-1);
                    let mut pos = Val::Int(0);
                    while equal(world, &position, &Val::Int(-1)).await? {
                        pos = world
                            .call(&text_, "find", Args::new([end.clone(), pos.clone()]))
                            .await?;
                        if equal(world, &pos, &Val::Int(-1)).await? {
                            break;
                        }
                        if !equal(world, &pos, &Val::Int(0)).await? {
                            if !equal(
                                world,
                                &item(
                                    world,
                                    &text_,
                                    &op(world, Op::Sub, &pos, &Val::Int(1)).await?,
                                )
                                .await?,
                                &text("\n"),
                            )
                            .await?
                            {
                                pos = change(world, Op::Add, &pos, &Val::Int(1)).await?;
                                continue;
                            }
                        }
                        let mut done_3 = block(async {
                            if contains(
                                world,
                                &text(" \r\n"),
                                &item(
                                    world,
                                    &text_,
                                    &op(
                                        world,
                                        Op::Add,
                                        &pos,
                                        &call(world, "builtins:len", Args::new([end.clone()]))
                                            .await?,
                                    )
                                    .await?,
                                )
                                .await?,
                            )
                            .await?
                            {
                                position = pos.clone();
                                return Ok(Flow::Break);
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                        if let Err(error_4) = &done_3 {
                            let error_4 = error_4.clone();
                            if takes(world, &error_4, &world.name("builtins:IndexError")?).await? {
                                done_3 = block(async { Ok(Flow::Next) }).await;
                            }
                        }
                        match done_3? {
                            Flow::Break => break,
                            Flow::Next | Flow::Return(_) | Flow::Continue => {}
                        }
                        pos = change(world, Op::Add, &pos, &Val::Int(1)).await?;
                    }
                    if !equal(world, &position, &Val::Int(-1)).await? {
                        break;
                    }
                }
                if !equal(world, &position, &Val::Int(-1)).await? {
                    indent = Val::Int(2);
                }
            }
            if !contains(
                world,
                &text("\n\u{85}\u{2028}\u{2029}"),
                &item(world, &text_, &Val::Int(-1)).await?,
            )
            .await?
            {
                indicator = text("-");
            } else if (equal(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                || (contains(
                    world,
                    &text("\n\u{85}\u{2028}\u{2029}"),
                    &item(world, &text_, &Val::Int(-2)).await?,
                )
                .await?)
            {
                indicator = text("+");
            }
        }
        hints = change(world, Op::Add, &hints, &indicator).await?;
        Ok(Val::tuple([
            hints.clone(),
            indent.clone(),
            indicator.clone(),
        ]))
    })
}

/// `ruamel.yaml.emitter:Emitter.write_folded`
fn emitter_write_folded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut comment = locals.take("comment");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&this, "determine_block_hints", Args::new([text_.clone()]))
                .await?,
        )
        .await?;
        let hints = part_1;
        let _indent = part_2;
        let indicator = part_3;
        if !(world
            .is_instance(&comment, &world.name("builtins:str")?)
            .await?)
        {
            comment = text("");
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &text(">"), &hints).await?,
                        &comment,
                    )
                    .await?,
                    Val::Bool(true),
                ]),
            )
            .await?;
        if equal(world, &indicator, &text("+")).await? {
            world.set(&this, "open_ended", Val::Bool(true)).await?;
        }
        world
            .call(&this, "write_line_break", Args::default())
            .await?;
        let mut leading_space = Val::Bool(true);
        let mut spaces = Val::Bool(false);
        let mut breaks = Val::Bool(true);
        let value_4 = Val::Int(0);
        let mut start = value_4.clone();
        let mut end = value_4.clone();
        let mut br = Val::None;
        let mut data = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut ch = Val::None;
            if ordered(
                world,
                &end,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                ch = item(world, &text_, &end).await?;
            }
            if world.is_true(&breaks).await? {
                if ch.is_none()
                    || (!contains(world, &text("\n\u{85}\u{2028}\u{2029}\u{7}"), &ch).await?)
                {
                    if !world.is_true(&leading_space).await?
                        && !ch.is_none()
                        && (!equal(world, &ch, &text(" ")).await?)
                        && (equal(world, &item(world, &text_, &start).await?, &text("\n")).await?)
                    {
                        world
                            .call(&this, "write_line_break", Args::default())
                            .await?;
                    }
                    leading_space = Val::Bool(equal(world, &ch, &text(" ")).await?);
                    let mut each_5 = Each::of(
                        world,
                        &item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        br = thing_6;
                        if equal(world, &br, &text("\n")).await? {
                            world
                                .call(&this, "write_line_break", Args::default())
                                .await?;
                        } else {
                            world
                                .call(&this, "write_line_break", Args::new([br.clone()]))
                                .await?;
                        }
                    }
                    if !ch.is_none() {
                        world.call(&this, "write_indent", Args::default()).await?;
                    }
                    start = end.clone();
                }
            } else if world.is_true(&spaces).await? {
                if !equal(world, &ch, &text(" ")).await? {
                    if (equal(
                        world,
                        &op(world, Op::Add, &start, &Val::Int(1)).await?,
                        &end,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &world.get(&this, "column").await?,
                            &world.get(&this, "best_width").await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)
                    {
                        world.call(&this, "write_indent", Args::default()).await?;
                    } else {
                        data = item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?;
                        let own_7 = this.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_7, "column").await?,
                            &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        )
                        .await?;
                        world.set(&own_7, "column", new).await?;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world.get(&this, "encoding").await?]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            data = world
                                .call(
                                    &data,
                                    "encode",
                                    Args::new([world.get(&this, "encoding").await?]),
                                )
                                .await?;
                        }
                        world
                            .call(
                                &world.get(&this, "stream").await?,
                                "write",
                                Args::new([data.clone()]),
                            )
                            .await?;
                    }
                    start = end.clone();
                }
            } else if ch.is_none()
                || (contains(world, &text(" \n\u{85}\u{2028}\u{2029}\u{7}"), &ch).await?)
            {
                data = item(
                    world,
                    &text_,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?;
                let own_8 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_8, "column").await?,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                )
                .await?;
                world.set(&own_8, "column", new).await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    data = world
                        .call(
                            &data,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "stream").await?,
                        "write",
                        Args::new([data.clone()]),
                    )
                    .await?;
                if equal(world, &ch, &text("\u{7}")).await? {
                    if (ordered(
                        world,
                        &end,
                        &op(
                            world,
                            Op::Sub,
                            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                            &Val::Int(1),
                        )
                        .await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &item(
                                            world,
                                            &text_,
                                            &op(world, Op::Add, &end, &Val::Int(2)).await?,
                                        )
                                        .await?,
                                        "isspace",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        world
                            .call(&this, "write_line_break", Args::default())
                            .await?;
                        world.call(&this, "write_indent", Args::default()).await?;
                        end = change(world, Op::Add, &end, &Val::Int(2)).await?;
                    } else {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "ruamel.yaml.emitter:EmitterError",
                                Args::new([text("unexcpected fold indicator \\a before space")]),
                            )
                            .await?,
                        )
                        .await);
                    }
                }
                if ch.is_none() {
                    world
                        .call(&this, "write_line_break", Args::default())
                        .await?;
                }
                start = end.clone();
            }
            if !ch.is_none() {
                breaks = Val::Bool(contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?);
                spaces = Val::Bool(equal(world, &ch, &text(" ")).await?);
            }
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_literal`
fn emitter_write_literal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let mut comment = locals.take("comment");
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&this, "determine_block_hints", Args::new([text_.clone()]))
                .await?,
        )
        .await?;
        let hints = part_1;
        let indent = part_2;
        let indicator = part_3;
        if !(world
            .is_instance(&comment, &world.name("builtins:str")?)
            .await?)
        {
            comment = text("");
        }
        world
            .call(
                &this,
                "write_indicator",
                Args::new([
                    op(
                        world,
                        Op::Add,
                        &op(world, Op::Add, &text("|"), &hints).await?,
                        &comment,
                    )
                    .await?,
                    Val::Bool(true),
                ]),
            )
            .await?;
        if equal(world, &indicator, &text("+")).await? {
            world.set(&this, "open_ended", Val::Bool(true)).await?;
        }
        world
            .call(&this, "write_line_break", Args::default())
            .await?;
        let mut breaks = Val::Bool(true);
        let value_4 = Val::Int(0);
        let mut start = value_4.clone();
        let mut end = value_4.clone();
        let mut br = Val::None;
        let mut idnx = Val::None;
        let mut data = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut ch = Val::None;
            if ordered(
                world,
                &end,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                ch = item(world, &text_, &end).await?;
            }
            if world.is_true(&breaks).await? {
                if ch.is_none()
                    || (!contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?)
                {
                    let mut each_5 = Each::of(
                        world,
                        &item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        br = thing_6;
                        if equal(world, &br, &text("\n")).await? {
                            world
                                .call(&this, "write_line_break", Args::default())
                                .await?;
                        } else {
                            world
                                .call(&this, "write_line_break", Args::new([br.clone()]))
                                .await?;
                        }
                    }
                    if !ch.is_none() {
                        if world
                            .is_true(&world.get(&this, "root_context").await?)
                            .await?
                        {
                            idnx = if !world.get(&this, "indent").await?.is_none() {
                                world.get(&this, "indent").await?
                            } else {
                                Val::Int(0)
                            };
                            world
                                .call(
                                    &world.get(&this, "stream").await?,
                                    "write",
                                    Args::new([op(
                                        world,
                                        Op::Mul,
                                        &text(" "),
                                        &op(world, Op::Add, &indent, &idnx).await?,
                                    )
                                    .await?]),
                                )
                                .await?;
                        } else {
                            world.call(&this, "write_indent", Args::default()).await?;
                        }
                    }
                    start = end.clone();
                }
            } else if ch.is_none()
                || (contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?)
            {
                data = item(
                    world,
                    &text_,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    data = world
                        .call(
                            &data,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                world
                    .call(
                        &world.get(&this, "stream").await?,
                        "write",
                        Args::new([data.clone()]),
                    )
                    .await?;
                if ch.is_none() {
                    world
                        .call(&this, "write_line_break", Args::default())
                        .await?;
                }
                start = end.clone();
            }
            if !ch.is_none() {
                breaks = Val::Bool(contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?);
            }
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_plain`
fn emitter_write_plain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let split = locals.take("split");
        if world
            .is_true(&world.get(&this, "root_context").await?)
            .await?
        {
            if !world.get(&this, "requested_indent").await?.is_none() {
                world
                    .call(&this, "write_line_break", Args::default())
                    .await?;
                if !equal(
                    world,
                    &world.get(&this, "requested_indent").await?,
                    &Val::Int(0),
                )
                .await?
                {
                    world.call(&this, "write_indent", Args::default()).await?;
                }
            } else {
                world.set(&this, "open_ended", Val::Bool(true)).await?;
            }
        }
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        let mut data = Val::None;
        if !(world
            .is_true(&world.get(&this, "whitespace").await?)
            .await?)
        {
            data = text(" ");
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "column").await?,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
            )
            .await?;
            world.set(&own_1, "column", new).await?;
            if world.is_true(&world.get(&this, "encoding").await?).await? {
                data = world
                    .call(
                        &data,
                        "encode",
                        Args::new([world.get(&this, "encoding").await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "stream").await?,
                    "write",
                    Args::new([data.clone()]),
                )
                .await?;
        }
        world.set(&this, "whitespace", Val::Bool(false)).await?;
        world.set(&this, "indention", Val::Bool(false)).await?;
        let mut spaces = Val::Bool(false);
        let mut breaks = Val::Bool(false);
        let value_2 = Val::Int(0);
        let mut start = value_2.clone();
        let mut end = value_2.clone();
        let mut br = Val::None;
        while ordered(
            world,
            &end,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut ch = Val::None;
            if ordered(
                world,
                &end,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                ch = item(world, &text_, &end).await?;
            }
            if world.is_true(&spaces).await? {
                if !equal(world, &ch, &text(" ")).await? {
                    if (equal(
                        world,
                        &op(world, Op::Add, &start, &Val::Int(1)).await?,
                        &end,
                    )
                    .await?)
                        && (ordered(
                            world,
                            &world.get(&this, "column").await?,
                            &world.get(&this, "best_width").await?,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?)
                        && world.is_true(&split).await?
                    {
                        world.call(&this, "write_indent", Args::default()).await?;
                        world.set(&this, "whitespace", Val::Bool(false)).await?;
                        world.set(&this, "indention", Val::Bool(false)).await?;
                    } else {
                        data = item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?;
                        let own_3 = this.clone();
                        let new = change(
                            world,
                            Op::Add,
                            &world.get(&own_3, "column").await?,
                            &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        )
                        .await?;
                        world.set(&own_3, "column", new).await?;
                        if world.is_true(&world.get(&this, "encoding").await?).await? {
                            data = world
                                .call(
                                    &data,
                                    "encode",
                                    Args::new([world.get(&this, "encoding").await?]),
                                )
                                .await?;
                        }
                        world
                            .call(
                                &world.get(&this, "stream").await?,
                                "write",
                                Args::new([data.clone()]),
                            )
                            .await?;
                    }
                    start = end.clone();
                }
            } else if world.is_true(&breaks).await? {
                if !contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await? {
                    if equal(world, &item(world, &text_, &start).await?, &text("\n")).await? {
                        world
                            .call(&this, "write_line_break", Args::default())
                            .await?;
                    }
                    let mut each_4 = Each::of(
                        world,
                        &item(
                            world,
                            &text_,
                            &slice(world, start.clone(), end.clone(), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        br = thing_5;
                        if equal(world, &br, &text("\n")).await? {
                            world
                                .call(&this, "write_line_break", Args::default())
                                .await?;
                        } else {
                            world
                                .call(&this, "write_line_break", Args::new([br.clone()]))
                                .await?;
                        }
                    }
                    world.call(&this, "write_indent", Args::default()).await?;
                    world.set(&this, "whitespace", Val::Bool(false)).await?;
                    world.set(&this, "indention", Val::Bool(false)).await?;
                    start = end.clone();
                }
            } else if ch.is_none()
                || (contains(world, &text(" \n\u{85}\u{2028}\u{2029}"), &ch).await?)
            {
                data = item(
                    world,
                    &text_,
                    &slice(world, start.clone(), end.clone(), Val::None).await?,
                )
                .await?;
                if (ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        &world.get(&this, "column").await?,
                    )
                    .await?,
                    &world.get(&this, "best_width").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
                    && (!world.get(&this, "indent").await?.is_none())
                    && (ordered(
                        world,
                        &world.get(&this, "column").await?,
                        &world.get(&this, "indent").await?,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    world.call(&this, "write_indent", Args::default()).await?;
                }
                let own_6 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_6, "column").await?,
                    &call(world, "builtins:len", Args::new([data.clone()])).await?,
                )
                .await?;
                world.set(&own_6, "column", new).await?;
                if world.is_true(&world.get(&this, "encoding").await?).await? {
                    data = world
                        .call(
                            &data,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                let mut done_7 = block(async {
                    world
                        .call(
                            &world.get(&this, "stream").await?,
                            "write",
                            Args::new([data.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    {
                        done_7 = block(async {
                            call(
                                world,
                                "sys:stdout.write",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &call(world, "builtins:repr", Args::new([data.clone()]))
                                        .await?,
                                    &text("\n"),
                                )
                                .await?]),
                            )
                            .await?;
                            return Err(error_8.clone());
                        })
                        .await;
                    }
                }
                done_7?;
                start = end.clone();
            }
            if !ch.is_none() {
                spaces = Val::Bool(equal(world, &ch, &text(" ")).await?);
                breaks = Val::Bool(contains(world, &text("\n\u{85}\u{2028}\u{2029}"), &ch).await?);
            }
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_comment`
fn emitter_write_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let comment = locals.take("comment");
        let pre = locals.take("pre");
        let mut value = world.get(&comment, "value").await?;
        if !world.is_true(&pre).await?
            && (equal(
                world,
                &item(world, &value, &Val::Int(-1)).await?,
                &text("\n"),
            )
            .await?)
        {
            value = item(
                world,
                &value,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        let mut col = Val::None;
        let mut done_1 = block(async {
            col = world.get(&comment, "start_mark.column").await?;
            if world.is_true(&world.get(&comment, "value").await?).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&comment, "value").await?,
                                "startswith",
                                Args::new([text("\n")]),
                            )
                            .await?,
                    )
                    .await?
            {
                col = world.get(&this, "column").await?;
            } else if ordered(
                world,
                &col,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "column").await?,
                    &Val::Int(1),
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                world.name("builtins:ValueError")?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    col = op(
                        world,
                        Op::Add,
                        &world.get(&this, "column").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
            let mut nr_spaces =
                op(world, Op::Sub, &col, &world.get(&this, "column").await?).await?;
            if world.is_true(&world.get(&this, "column").await?).await?
                && world
                    .is_true(&world.call(&value, "strip", Args::default()).await?)
                    .await?
                && (ordered(world, &nr_spaces, &Val::Int(1), std::cmp::Ordering::is_lt).await?)
                && (!equal(
                    world,
                    &item(world, &value, &Val::Int(0)).await?,
                    &text("\n"),
                )
                .await?)
            {
                nr_spaces = Val::Int(1);
            }
            value = op(
                world,
                Op::Add,
                &op(world, Op::Mul, &text(" "), &nr_spaces).await?,
                &value,
            )
            .await?;
            let mut done_4 = block(async {
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    value = world
                        .call(
                            &value,
                            "encode",
                            Args::new([world.get(&this, "encoding").await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:UnicodeDecodeError")?).await? {
                    done_4 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_4?;
            world
                .call(
                    &world.get(&this, "stream").await?,
                    "write",
                    Args::new([value.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_3 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:TypeError")?).await? {
                done_3 = block(async {
                    return Err(error_6.clone());
                })
                .await;
            }
        }
        done_3?;
        if !world.is_true(&pre).await? {
            world
                .call(&this, "write_line_break", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.emitter:Emitter.write_pre_comment`
fn emitter_write_pre_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        if world.get(&event, "comment").await?.is_none() {
            return Ok(Val::Bool(false));
        }
        let comments = item(world, &world.get(&event, "comment").await?, &Val::Int(1)).await?;
        if comments.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            let start_events = Val::tuple([
                world
                    .look_up("ruamel.yaml.emitter:MappingStartEvent")
                    .await?,
                world
                    .look_up("ruamel.yaml.emitter:SequenceStartEvent")
                    .await?,
            ]);
            let mut each_2 = Each::of(world, &comments).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let comment = thing_3;
                if world.is_instance(&event, &start_events).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([comment.clone(), text("pre_done"), Val::None]),
                            )
                            .await?,
                        )
                        .await?
                {
                    continue;
                }
                if !equal(world, &world.get(&this, "column").await?, &Val::Int(0)).await? {
                    world
                        .call(&this, "write_line_break", Args::default())
                        .await?;
                }
                world
                    .call(
                        &this,
                        "write_comment",
                        Args::new([comment.clone()]).with("pre", Val::Bool(true)),
                    )
                    .await?;
                if world.is_instance(&event, &start_events).await? {
                    world.set(&comment, "pre_done", Val::Bool(true)).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:TypeError")?).await? {
                done_1 = block(async {
                    call(
                        world,
                        "sys:stdout.write",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("eventtt ");
                            shown_5 += &shown(
                                world,
                                &call(world, "builtins:type", Args::new([event.clone()])).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_5.push_str(" ");
                            shown_5 += &shown(world, &event, ' ', "").await?;
                            Val::from(shown_5)
                        }]),
                    )
                    .await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.emitter:Emitter.write_post_comment`
fn emitter_write_post_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        if item(
            world,
            &world.get(&this, "event.comment").await?,
            &Val::Int(0),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let comment = item(world, &world.get(&event, "comment").await?, &Val::Int(0)).await?;
        world
            .call(&this, "write_comment", Args::new([comment.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.emitter:RoundTripEmitter.prepare_tag`
fn round_trip_emitter_prepare_tag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ctag = locals.take("ctag");
        if !world.is_true(&ctag).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.emitter:EmitterError",
                    Args::new([text("tag must not be empty")]),
                )
                .await?,
            )
            .await);
        }
        let tag = call(world, "builtins:str", Args::new([ctag.clone()])).await?;
        if (equal(world, &tag, &text("!")).await?) || (equal(world, &tag, &text("!!")).await?) {
            return Ok(tag.clone());
        }
        let mut handle = world.get(&ctag, "handle").await?;
        let mut suffix = world.get(&ctag, "suffix").await?;
        let prefixes = call(
            world,
            "builtins:sorted",
            Args::new([world
                .call(
                    &world.get(&this, "tag_prefixes").await?,
                    "keys",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        if handle.is_none() {
            let mut each_1 = Each::of(world, &prefixes).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let prefix = thing_2;
                if world
                    .is_true(
                        &world
                            .call(&tag, "startswith", Args::new([prefix.clone()]))
                            .await?,
                    )
                    .await?
                    && ((equal(world, &prefix, &text("!")).await?)
                        || (ordered(
                            world,
                            &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            &call(world, "builtins:len", Args::new([tag.clone()])).await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?))
                {
                    handle = item(world, &world.get(&this, "tag_prefixes").await?, &prefix).await?;
                    suffix = item(
                        world,
                        &suffix,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?;
                }
            }
        }
        if world.is_true(&handle).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &handle, 's', "").await?;
                shown_3 += &shown(world, &suffix, 's', "").await?;
                Val::from(shown_3)
            });
        } else {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("!<");
                shown_4 += &shown(world, &suffix, 's', "").await?;
                shown_4.push_str(">");
                Val::from(shown_4)
            });
        }
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.emitter:ScalarAnalysis.__init__",
        scalar_analysis_init
    ),
    code!(
        "ruamel.yaml.emitter:ScalarAnalysis.__repr__",
        scalar_analysis_repr
    ),
    code!("ruamel.yaml.emitter:Indents.__init__", indents_init),
    code!("ruamel.yaml.emitter:Indents.append", indents_append),
    code!("ruamel.yaml.emitter:Indents.pop", indents_pop),
    code!("ruamel.yaml.emitter:Indents.seq_seq", indents_seq_seq),
    code!("ruamel.yaml.emitter:Indents.last_seq", indents_last_seq),
    code!(
        "ruamel.yaml.emitter:Indents.seq_flow_align",
        indents_seq_flow_align
    ),
    code!("ruamel.yaml.emitter:Indents.__len__", indents_len),
    code!("ruamel.yaml.emitter:Emitter.__init__", emitter_init),
    code!("ruamel.yaml.emitter:Emitter.stream", emitter_stream),
    code!(
        "ruamel.yaml.emitter:Emitter.stream.setter",
        emitter_stream_setter
    ),
    code!("ruamel.yaml.emitter:Emitter.serializer", emitter_serializer),
    code!("ruamel.yaml.emitter:Emitter.flow_level", emitter_flow_level),
    code!("ruamel.yaml.emitter:Emitter.dispose", emitter_dispose),
    code!("ruamel.yaml.emitter:Emitter.emit", emitter_emit),
    code!(
        "ruamel.yaml.emitter:Emitter.need_more_events",
        emitter_need_more_events
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.need_events",
        emitter_need_events
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.increase_indent",
        emitter_increase_indent
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_stream_start",
        emitter_expect_stream_start
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_nothing",
        emitter_expect_nothing
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_first_document_start",
        emitter_expect_first_document_start
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_document_start",
        emitter_expect_document_start
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_document_end",
        emitter_expect_document_end
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_document_root",
        emitter_expect_document_root
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_node",
        emitter_expect_node
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_alias",
        emitter_expect_alias
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_scalar",
        emitter_expect_scalar
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_sequence",
        emitter_expect_flow_sequence
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_first_flow_sequence_item",
        emitter_expect_first_flow_sequence_item
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_sequence_item",
        emitter_expect_flow_sequence_item
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_mapping",
        emitter_expect_flow_mapping
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_first_flow_mapping_key",
        emitter_expect_first_flow_mapping_key
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_mapping_key",
        emitter_expect_flow_mapping_key
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_mapping_simple_value",
        emitter_expect_flow_mapping_simple_value
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_flow_mapping_value",
        emitter_expect_flow_mapping_value
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_sequence",
        emitter_expect_block_sequence
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_first_block_sequence_item",
        emitter_expect_first_block_sequence_item
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_sequence_item",
        emitter_expect_block_sequence_item
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_mapping",
        emitter_expect_block_mapping
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_first_block_mapping_key",
        emitter_expect_first_block_mapping_key
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_mapping_key",
        emitter_expect_block_mapping_key
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_mapping_simple_value",
        emitter_expect_block_mapping_simple_value
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.expect_block_mapping_value",
        emitter_expect_block_mapping_value
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.check_empty_sequence",
        emitter_check_empty_sequence
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.check_empty_mapping",
        emitter_check_empty_mapping
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.check_empty_document",
        emitter_check_empty_document
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.check_simple_key",
        emitter_check_simple_key
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.process_anchor",
        emitter_process_anchor
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.process_tag",
        emitter_process_tag
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.choose_scalar_style",
        emitter_choose_scalar_style
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.process_scalar",
        emitter_process_scalar
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.prepare_version",
        emitter_prepare_version
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.prepare_tag_handle",
        emitter_prepare_tag_handle
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.prepare_tag_prefix",
        emitter_prepare_tag_prefix
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.prepare_tag",
        emitter_prepare_tag
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.prepare_anchor",
        emitter_prepare_anchor
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.analyze_scalar",
        emitter_analyze_scalar
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.flush_stream",
        emitter_flush_stream
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_stream_start",
        emitter_write_stream_start
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_stream_end",
        emitter_write_stream_end
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_indicator",
        emitter_write_indicator
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_indent",
        emitter_write_indent
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_line_break",
        emitter_write_line_break
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_version_directive",
        emitter_write_version_directive
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_tag_directive",
        emitter_write_tag_directive
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_single_quoted",
        emitter_write_single_quoted
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_double_quoted",
        emitter_write_double_quoted
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.determine_block_hints",
        emitter_determine_block_hints
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_folded",
        emitter_write_folded
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_literal",
        emitter_write_literal
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_plain",
        emitter_write_plain
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_comment",
        emitter_write_comment
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_pre_comment",
        emitter_write_pre_comment
    ),
    code!(
        "ruamel.yaml.emitter:Emitter.write_post_comment",
        emitter_write_post_comment
    ),
    code!(
        "ruamel.yaml.emitter:RoundTripEmitter.prepare_tag",
        round_trip_emitter_prepare_tag
    ),
];
