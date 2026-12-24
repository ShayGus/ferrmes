//! `ruamel.yaml.composer` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.composer:Composer.__init__`
fn composer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let loader = locals.take("loader");
        world.set(&this, "loader", loader.clone()).await?;
        if (!world.get(&this, "loader").await?.is_none())
            && (call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&this, "loader").await?,
                    text("_composer"),
                    Val::None,
                ]),
            )
            .await?
            .is_none())
        {
            let new_1 = this.clone();
            world
                .set(&world.get(&this, "loader").await?, "_composer", new_1)
                .await?;
        }
        world
            .set(&this, "anchors", NewDict::default().done())
            .await?;
        world
            .set(&this, "warn_double_anchors", Val::Bool(true))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.composer:Composer.parser`
fn composer_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            world.get(&this, "loader.parser").await?;
        }
        world.get(&this, "loader._parser").await
    })
}

/// `ruamel.yaml.composer:Composer.resolver`
fn composer_resolver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([world.get(&this, "loader").await?, text("typ")]),
                )
                .await?,
            )
            .await?
        {
            world.get(&this, "loader.resolver").await?;
        }
        world.get(&this, "loader._resolver").await
    })
}

/// `ruamel.yaml.composer:Composer.check_node`
fn composer_check_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world
                            .look_up("ruamel.yaml.composer:StreamStartEvent")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &world.get(&this, "parser").await?,
                    "get_event",
                    Args::default(),
                )
                .await?;
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "parser").await?,
                            "check_event",
                            Args::new([world
                                .look_up("ruamel.yaml.composer:StreamEndEvent")
                                .await?]),
                        )
                        .await?,
                )
                .await?),
        ))
    })
}

/// `ruamel.yaml.composer:Composer.get_node`
fn composer_get_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world.look_up("ruamel.yaml.composer:StreamEndEvent").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return world.call(&this, "compose_document", Args::default()).await;
        }
        Ok(Val::None)
    })
}

/// `ruamel.yaml.composer:Composer.get_single_node`
fn composer_get_single_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        let mut document = Val::None;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world.look_up("ruamel.yaml.composer:StreamEndEvent").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            document = world
                .call(&this, "compose_document", Args::default())
                .await?;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world.look_up("ruamel.yaml.composer:StreamEndEvent").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let event = world
                .call(
                    &world.get(&this, "parser").await?,
                    "get_event",
                    Args::default(),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "ruamel.yaml.composer:ComposerError",
                    Args::new([
                        text("expected a single document in the stream"),
                        world.get(&document, "start_mark").await?,
                        text("but found another document"),
                        world.get(&event, "start_mark").await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        Ok(document.clone())
    })
}

/// `ruamel.yaml.composer:Composer.compose_document`
fn composer_compose_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(&this, "anchors", NewDict::default().done())
            .await?;
        world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        let node = world
            .call(&this, "compose_node", Args::new([Val::None, Val::None]))
            .await?;
        world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        Ok(node.clone())
    })
}

/// `ruamel.yaml.composer:Composer.return_alias`
fn composer_return_alias(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let a = locals.take("a");
        Ok(a.clone())
    })
}

/// `ruamel.yaml.composer:Composer.compose_node`
fn composer_compose_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parent = locals.take("parent");
        let index = locals.take("index");
        let mut event = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world.look_up("ruamel.yaml.composer:AliasEvent").await?]),
                    )
                    .await?,
            )
            .await?
        {
            event = world
                .call(
                    &world.get(&this, "parser").await?,
                    "get_event",
                    Args::default(),
                )
                .await?;
            let alias = world.get(&event, "anchor").await?;
            if !contains(world, &world.get(&this, "anchors").await?, &alias).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "ruamel.yaml.composer:ComposerError",
                        Args::new([
                            Val::None,
                            Val::None,
                            {
                                let mut shown_1 = String::new();
                                shown_1.push_str("found undefined alias ");
                                shown_1 += &shown(world, &alias, 'r', "").await?;
                                Val::from(shown_1)
                            },
                            world.get(&event, "start_mark").await?,
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            return world
                .call(
                    &this,
                    "return_alias",
                    Args::new([item(world, &world.get(&this, "anchors").await?, &alias).await?]),
                )
                .await;
        }
        event = world
            .call(
                &world.get(&this, "parser").await?,
                "peek_event",
                Args::default(),
            )
            .await?;
        let anchor = world.get(&event, "anchor").await?;
        if !anchor.is_none() {
            if world
                .is_true(&world.get(&this, "warn_double_anchors").await?)
                .await?
                && (contains(world, &world.get(&this, "anchors").await?, &anchor).await?)
            {
                let ws = {
                    let mut shown_2 = String::new();
                    shown_2.push_str("\nfound duplicate anchor ");
                    shown_2 += &shown(world, &anchor, 'r', "").await?;
                    shown_2.push_str("\nfirst occurrence ");
                    shown_2 += &shown(
                        world,
                        &world
                            .get(
                                &item(world, &world.get(&this, "anchors").await?, &anchor).await?,
                                "start_mark",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_2.push_str("\nsecond occurrence ");
                    shown_2 +=
                        &shown(world, &world.get(&event, "start_mark").await?, ' ', "").await?;
                    Val::from(shown_2)
                };
                call(
                    world,
                    "warnings:warn",
                    Args::new([
                        ws.clone(),
                        world
                            .look_up("ruamel.yaml.composer:ReusedAnchorWarning")
                            .await?,
                    ])
                    .with("stacklevel", Val::Int(2)),
                )
                .await?;
            }
        }
        world
            .call(
                &world.get(&this, "resolver").await?,
                "descend_resolver",
                Args::new([parent.clone(), index.clone()]),
            )
            .await?;
        let mut node = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world.look_up("ruamel.yaml.composer:ScalarEvent").await?]),
                    )
                    .await?,
            )
            .await?
        {
            node = world
                .call(&this, "compose_scalar_node", Args::new([anchor.clone()]))
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world
                            .look_up("ruamel.yaml.composer:SequenceStartEvent")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            node = world
                .call(&this, "compose_sequence_node", Args::new([anchor.clone()]))
                .await?;
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world
                            .look_up("ruamel.yaml.composer:MappingStartEvent")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            node = world
                .call(&this, "compose_mapping_node", Args::new([anchor.clone()]))
                .await?;
        }
        world
            .call(
                &world.get(&this, "resolver").await?,
                "ascend_resolver",
                Args::default(),
            )
            .await?;
        Ok(node.clone())
    })
}

/// `ruamel.yaml.composer:Composer.compose_scalar_node`
fn composer_compose_scalar_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let event = world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        let mut tag = world.get(&event, "ctag").await?;
        if tag.is_none()
            || (equal(
                world,
                &call(world, "builtins:str", Args::new([tag.clone()])).await?,
                &text("!"),
            )
            .await?)
        {
            tag = world
                .call(
                    &world.get(&this, "resolver").await?,
                    "resolve",
                    Args::new([
                        world.look_up("ruamel.yaml.composer:ScalarNode").await?,
                        world.get(&event, "value").await?,
                        world.get(&event, "implicit").await?,
                    ]),
                )
                .await?;
            if !(!(world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?))
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        let node = call(
            world,
            "ruamel.yaml.composer:ScalarNode",
            Args::new([
                tag.clone(),
                world.get(&event, "value").await?,
                world.get(&event, "start_mark").await?,
                world.get(&event, "end_mark").await?,
            ])
            .with("style", world.get(&event, "style").await?)
            .with("comment", world.get(&event, "comment").await?)
            .with("anchor", anchor.clone()),
        )
        .await?;
        if !anchor.is_none() {
            let new_1 = node.clone();
            put_item(world, &world.get(&this, "anchors").await?, &anchor, new_1).await?;
        }
        Ok(node.clone())
    })
}

/// `ruamel.yaml.composer:Composer.compose_sequence_node`
fn composer_compose_sequence_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let start_event = world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        let mut tag = world.get(&start_event, "ctag").await?;
        if tag.is_none()
            || (equal(
                world,
                &call(world, "builtins:str", Args::new([tag.clone()])).await?,
                &text("!"),
            )
            .await?)
        {
            tag = world
                .call(
                    &world.get(&this, "resolver").await?,
                    "resolve",
                    Args::new([
                        world.look_up("ruamel.yaml.composer:SequenceNode").await?,
                        Val::None,
                        world.get(&start_event, "implicit").await?,
                    ]),
                )
                .await?;
            if !(!(world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?))
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        let node = call(
            world,
            "ruamel.yaml.composer:SequenceNode",
            Args::new([
                tag.clone(),
                list(vec![]),
                world.get(&start_event, "start_mark").await?,
                Val::None,
            ])
            .with("flow_style", world.get(&start_event, "flow_style").await?)
            .with("comment", world.get(&start_event, "comment").await?)
            .with("anchor", anchor.clone()),
        )
        .await?;
        if !anchor.is_none() {
            let new_1 = node.clone();
            put_item(world, &world.get(&this, "anchors").await?, &anchor, new_1).await?;
        }
        let mut index = Val::Int(0);
        while !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world
                            .look_up("ruamel.yaml.composer:SequenceEndEvent")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &world.get(&node, "value").await?,
                    "append",
                    Args::new([world
                        .call(
                            &this,
                            "compose_node",
                            Args::new([node.clone(), index.clone()]),
                        )
                        .await?]),
                )
                .await?;
            index = change(world, Op::Add, &index, &Val::Int(1)).await?;
        }
        let end_event = world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        if matches!(world.get(&node, "flow_style").await?, Val::Bool(true))
            && (!world.get(&end_event, "comment").await?.is_none())
        {
            if !world.get(&node, "comment").await?.is_none() {
                let x = world.get(&node, "flow_style").await?;
                call(
                    world,
                    "ruamel.yaml.composer:nprint",
                    Args::new([
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str(
                                "Warning: unexpected end_event commment in sequence node ",
                            );
                            shown_2 += &shown(world, &x, ' ', "").await?;
                            shown_2.push_str("\n");
                            Val::from(shown_2)
                        },
                        text("    if possible, please report an issue with reproducable data/code"),
                    ]),
                )
                .await?;
            }
            world
                .set(&node, "comment", world.get(&end_event, "comment").await?)
                .await?;
        }
        world
            .set(&node, "end_mark", world.get(&end_event, "end_mark").await?)
            .await?;
        world
            .call(
                &this,
                "check_end_doc_comment",
                Args::new([end_event.clone(), node.clone()]),
            )
            .await?;
        Ok(node.clone())
    })
}

/// `ruamel.yaml.composer:Composer.compose_mapping_node`
fn composer_compose_mapping_node(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let anchor = locals.take("anchor");
        let start_event = world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        let mut tag = world.get(&start_event, "ctag").await?;
        if tag.is_none()
            || (equal(
                world,
                &call(world, "builtins:str", Args::new([tag.clone()])).await?,
                &text("!"),
            )
            .await?)
        {
            tag = world
                .call(
                    &world.get(&this, "resolver").await?,
                    "resolve",
                    Args::new([
                        world.look_up("ruamel.yaml.composer:MappingNode").await?,
                        Val::None,
                        world.get(&start_event, "implicit").await?,
                    ]),
                )
                .await?;
            if !(!(world
                .is_instance(&tag, &world.name("builtins:str")?)
                .await?))
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
        }
        let node = call(
            world,
            "ruamel.yaml.composer:MappingNode",
            Args::new([
                tag.clone(),
                list(vec![]),
                world.get(&start_event, "start_mark").await?,
                Val::None,
            ])
            .with("flow_style", world.get(&start_event, "flow_style").await?)
            .with("comment", world.get(&start_event, "comment").await?)
            .with("anchor", anchor.clone()),
        )
        .await?;
        if !anchor.is_none() {
            let new_1 = node.clone();
            put_item(world, &world.get(&this, "anchors").await?, &anchor, new_1).await?;
        }
        while !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "parser").await?,
                        "check_event",
                        Args::new([world
                            .look_up("ruamel.yaml.composer:MappingEndEvent")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            let item_key = world
                .call(&this, "compose_node", Args::new([node.clone(), Val::None]))
                .await?;
            let item_value = world
                .call(
                    &this,
                    "compose_node",
                    Args::new([node.clone(), item_key.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&node, "value").await?,
                    "append",
                    Args::new([Val::tuple([item_key.clone(), item_value.clone()])]),
                )
                .await?;
        }
        let end_event = world
            .call(
                &world.get(&this, "parser").await?,
                "get_event",
                Args::default(),
            )
            .await?;
        if matches!(world.get(&node, "flow_style").await?, Val::Bool(true))
            && (!world.get(&end_event, "comment").await?.is_none())
        {
            world
                .set(&node, "comment", world.get(&end_event, "comment").await?)
                .await?;
        }
        world
            .set(&node, "end_mark", world.get(&end_event, "end_mark").await?)
            .await?;
        world
            .call(
                &this,
                "check_end_doc_comment",
                Args::new([end_event.clone(), node.clone()]),
            )
            .await?;
        Ok(node.clone())
    })
}

/// `ruamel.yaml.composer:Composer.check_end_doc_comment`
fn composer_check_end_doc_comment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let end_event = locals.take("end_event");
        let node = locals.take("node");
        if world
            .is_true(&world.get(&end_event, "comment").await?)
            .await?
            && world
                .is_true(
                    &item(
                        world,
                        &world.get(&end_event, "comment").await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
        {
            if world.get(&node, "comment").await?.is_none() {
                world
                    .set(&node, "comment", list(vec![Val::None, Val::None]))
                    .await?;
            }
            if !(!(world
                .is_instance(
                    &node,
                    &world.look_up("ruamel.yaml.composer:ScalarEvent").await?,
                )
                .await?))
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            world
                .call(
                    &world.get(&node, "comment").await?,
                    "append",
                    Args::new([item(
                        world,
                        &world.get(&end_event, "comment").await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?;
            let new_1 = Val::None;
            put_item(
                world,
                &world.get(&end_event, "comment").await?,
                &Val::Int(1),
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.composer:Composer.__init__", composer_init),
    code!("ruamel.yaml.composer:Composer.parser", composer_parser),
    code!("ruamel.yaml.composer:Composer.resolver", composer_resolver),
    code!(
        "ruamel.yaml.composer:Composer.check_node",
        composer_check_node
    ),
    code!("ruamel.yaml.composer:Composer.get_node", composer_get_node),
    code!(
        "ruamel.yaml.composer:Composer.get_single_node",
        composer_get_single_node
    ),
    code!(
        "ruamel.yaml.composer:Composer.compose_document",
        composer_compose_document
    ),
    code!(
        "ruamel.yaml.composer:Composer.return_alias",
        composer_return_alias
    ),
    code!(
        "ruamel.yaml.composer:Composer.compose_node",
        composer_compose_node
    ),
    code!(
        "ruamel.yaml.composer:Composer.compose_scalar_node",
        composer_compose_scalar_node
    ),
    code!(
        "ruamel.yaml.composer:Composer.compose_sequence_node",
        composer_compose_sequence_node
    ),
    code!(
        "ruamel.yaml.composer:Composer.compose_mapping_node",
        composer_compose_mapping_node
    ),
    code!(
        "ruamel.yaml.composer:Composer.check_end_doc_comment",
        composer_check_end_doc_comment
    ),
];
