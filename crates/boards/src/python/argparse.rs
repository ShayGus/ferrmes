//! `argparse` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `argparse:_AttributeHolder.__repr__`
fn attribute_holder_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let type_name = world
            .get(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__name__",
            )
            .await?;
        let arg_strings = list(vec![]);
        let star_args = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world.call(&this, "_get_args", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let arg = thing_2;
            world
                .call(
                    &arg_strings,
                    "append",
                    Args::new([call(world, "builtins:repr", Args::new([arg.clone()])).await?]),
                )
                .await?;
        }
        let mut each_3 = Each::of(
            world,
            &world.call(&this, "_get_kwargs", Args::default()).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let name = part_5;
            let value = part_6;
            if world
                .is_true(&world.call(&name, "isidentifier", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &arg_strings,
                        "append",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &text("%s=%r"),
                            &Val::tuple([name.clone(), value.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            } else {
                put_item(world, &star_args, &name, value.clone()).await?;
            }
        }
        if world.is_true(&star_args).await? {
            world
                .call(
                    &arg_strings,
                    "append",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("**%s"),
                        &call(world, "builtins:repr", Args::new([star_args.clone()])).await?,
                    )
                    .await?]),
                )
                .await?;
        }
        op(
            world,
            Op::Mod,
            &text("%s(%s)"),
            &Val::tuple([
                type_name.clone(),
                world
                    .call(&text(", "), "join", Args::new([arg_strings.clone()]))
                    .await?,
            ]),
        )
        .await
    })
}

/// `argparse:_AttributeHolder._get_kwargs`
fn attribute_holder_get_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.get(&this, "__dict__").await?,
                    "items",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `argparse:_AttributeHolder._get_args`
fn attribute_holder_get_args(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(list(vec![])) })
}

/// `argparse:_copy_items`
fn copy_items(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        if items.is_none() {
            return Ok(list(vec![]));
        }
        if is_same(
            &call(world, "builtins:type", Args::new([items.clone()])).await?,
            &world.name("builtins:list")?,
        ) {
            return item(
                world,
                &items,
                &slice(world, Val::None, Val::None, Val::None).await?,
            )
            .await;
        }
        let copy = world.look_up("copy").await?;
        world.call(&copy, "copy", Args::new([items.clone()])).await
    })
}

/// `argparse:_identity`
fn identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let value = locals.take("value");
        Ok(value.clone())
    })
}

/// `argparse:HelpFormatter.__init__`
fn help_formatter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prog = locals.take("prog");
        let indent_increment = locals.take("indent_increment");
        let max_help_position = locals.take("max_help_position");
        let mut width = locals.take("width");
        let color = locals.take("color");
        if width.is_none() {
            let shutil = world.look_up("shutil").await?;
            width = world
                .get(
                    &world
                        .call(&shutil, "get_terminal_size", Args::default())
                        .await?,
                    "columns",
                )
                .await?;
            width = change(world, Op::Sub, &width, &Val::Int(2)).await?;
        }
        world
            .call(&this, "_set_color", Args::new([color.clone()]))
            .await?;
        world.set(&this, "_prog", prog.clone()).await?;
        world
            .set(&this, "_indent_increment", indent_increment.clone())
            .await?;
        world
            .set(
                &this,
                "_max_help_position",
                call(
                    world,
                    "builtins:min",
                    Args::new([
                        max_help_position.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                op(world, Op::Sub, &width, &Val::Int(20)).await?,
                                op(world, Op::Mul, &indent_increment, &Val::Int(2)).await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_width", width.clone()).await?;
        world.set(&this, "_current_indent", Val::Int(0)).await?;
        world.set(&this, "_level", Val::Int(0)).await?;
        world.set(&this, "_action_max_length", Val::Int(0)).await?;
        world
            .set(
                &this,
                "_root_section",
                world
                    .call(&this, "_Section", Args::new([this.clone(), Val::None]))
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_current_section",
                world.get(&this, "_root_section").await?,
            )
            .await?;
        world
            .set(
                &this,
                "_whitespace_matcher",
                call(
                    world,
                    "re:compile",
                    Args::new([text("\\s+"), world.look_up("re:ASCII").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_long_break_matcher",
                call(world, "re:compile", Args::new([text("\\n\\n\\n+")])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._set_color`
fn help_formatter_set_color(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let color = locals.take("color");
        let can_colorize = world.look_up("_colorize:can_colorize").await?;
        let decolor = world.look_up("_colorize:decolor").await?;
        let get_theme = world.look_up("_colorize:get_theme").await?;
        if world.is_true(&color).await?
            && world
                .is_true(
                    &world
                        .call(&can_colorize, "__call__", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .set(
                    &this,
                    "_theme",
                    world
                        .get(
                            &world
                                .call(
                                    &get_theme,
                                    "__call__",
                                    Args::default().with("force_color", Val::Bool(true)),
                                )
                                .await?,
                            "argparse",
                        )
                        .await?,
                )
                .await?;
            world.set(&this, "_decolor", decolor.clone()).await?;
        } else {
            world
                .set(
                    &this,
                    "_theme",
                    world
                        .get(
                            &world
                                .call(
                                    &get_theme,
                                    "__call__",
                                    Args::default().with("force_no_color", Val::Bool(true)),
                                )
                                .await?,
                            "argparse",
                        )
                        .await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "_decolor",
                    world.look_up("argparse:_identity").await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._indent`
fn help_formatter_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "_current_indent").await?,
            &world.get(&this, "_indent_increment").await?,
        )
        .await?;
        world.set(&own_1, "_current_indent", new).await?;
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "_level").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_2, "_level", new).await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._dedent`
fn help_formatter_dedent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_1, "_current_indent").await?,
            &world.get(&this, "_indent_increment").await?,
        )
        .await?;
        world.set(&own_1, "_current_indent", new).await?;
        if !(ordered(
            world,
            &world.get(&this, "_current_indent").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_ge,
        )
        .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AssertionError",
                    Args::new([text("Indent decreased below 0.")]),
                )
                .await?,
            )
            .await);
        }
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Sub,
            &world.get(&own_2, "_level").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_2, "_level", new).await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._Section.__init__`
fn help_formatter_section_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let formatter = locals.take("formatter");
        let parent = locals.take("parent");
        let heading = locals.take("heading");
        world.set(&this, "formatter", formatter.clone()).await?;
        world.set(&this, "parent", parent.clone()).await?;
        world.set(&this, "heading", heading.clone()).await?;
        world.set(&this, "items", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._Section.format_help`
fn help_formatter_section_format_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "parent").await?.is_none() {
            world
                .call(
                    &world.get(&this, "formatter").await?,
                    "_indent",
                    Args::default(),
                )
                .await?;
        }
        let join = world.get(&this, "formatter._join_parts").await?;
        let item_help = world
            .call(
                &join,
                "__call__",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &world.get(&this, "items").await?).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let func = part_4;
                        let args_ = part_5;
                        all_1.push(
                            world
                                .call(&func, "__call__", Args::default().all(&args_, world).await?)
                                .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await?;
        if !world.get(&this, "parent").await?.is_none() {
            world
                .call(
                    &world.get(&this, "formatter").await?,
                    "_dedent",
                    Args::default(),
                )
                .await?;
        }
        if !world.is_true(&item_help).await? {
            return Ok(text(""));
        }
        let mut heading = Val::None;
        if (!is_same(
            &world.get(&this, "heading").await?,
            &world.look_up("argparse:SUPPRESS").await?,
        )) && (!world.get(&this, "heading").await?.is_none())
        {
            let current_indent = world.get(&this, "formatter._current_indent").await?;
            let heading_text = op(
                world,
                Op::Mod,
                &call(world, "argparse:_", Args::new([text("%(heading)s:")])).await?,
                &call(
                    world,
                    "builtins:dict",
                    Args::default().with("heading", world.get(&this, "heading").await?),
                )
                .await?,
            )
            .await?;
            let t = world.get(&this, "formatter._theme").await?;
            heading = {
                let mut shown_6 = String::new();
                shown_6 += &shown(
                    world,
                    &op(world, Op::Mul, &text(" "), &current_indent).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6 += &shown(world, &world.get(&t, "heading").await?, ' ', "").await?;
                shown_6 += &shown(world, &heading_text, ' ', "").await?;
                shown_6 += &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                shown_6.push_str("\n");
                Val::from(shown_6)
            };
        } else {
            heading = text("");
        }
        world
            .call(
                &join,
                "__call__",
                Args::new([list(vec![
                    text("\n"),
                    heading.clone(),
                    item_help.clone(),
                    text("\n"),
                ])]),
            )
            .await
    })
}

/// `argparse:HelpFormatter._add_item`
fn help_formatter_add_item(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let func = locals.take("func");
        let args_ = locals.take("args");
        world
            .call(
                &world.get(&this, "_current_section.items").await?,
                "append",
                Args::new([Val::tuple([func.clone(), args_.clone()])]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.start_section`
fn help_formatter_start_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let heading = locals.take("heading");
        world.call(&this, "_indent", Args::default()).await?;
        let section = world
            .call(
                &this,
                "_Section",
                Args::new([
                    this.clone(),
                    world.get(&this, "_current_section").await?,
                    heading.clone(),
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "_add_item",
                Args::new([world.get(&section, "format_help").await?, list(vec![])]),
            )
            .await?;
        world
            .set(&this, "_current_section", section.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.end_section`
fn help_formatter_end_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_current_section",
                world.get(&this, "_current_section.parent").await?,
            )
            .await?;
        world.call(&this, "_dedent", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.add_text`
fn help_formatter_add_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        if (!is_same(&text_, &world.look_up("argparse:SUPPRESS").await?)) && !text_.is_none() {
            world
                .call(
                    &this,
                    "_add_item",
                    Args::new([
                        world.get(&this, "_format_text").await?,
                        list(vec![text_.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.add_usage`
fn help_formatter_add_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let usage = locals.take("usage");
        let actions = locals.take("actions");
        let groups = locals.take("groups");
        let prefix = locals.take("prefix");
        if !is_same(&usage, &world.look_up("argparse:SUPPRESS").await?) {
            let args_ = Val::tuple([
                usage.clone(),
                actions.clone(),
                groups.clone(),
                prefix.clone(),
            ]);
            world
                .call(
                    &this,
                    "_add_item",
                    Args::new([world.get(&this, "_format_usage").await?, args_.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.add_argument`
fn help_formatter_add_argument(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let action = locals.take("action");
        if !is_same(
            &world.get(&action, "help").await?,
            &world.look_up("argparse:SUPPRESS").await?,
        ) {
            let get_invocation = world.closure(
                "argparse:HelpFormatter.add_argument.<locals>.<lambda>",
                &[],
                help_formatter_add_argument_lambda,
                vec![Param {
                    name: "x",
                    kind: "",
                    default: None,
                }],
                &[("self", &this)],
            );
            let invocation_lengths = list(vec![
                op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .call(&get_invocation, "__call__", Args::new([action.clone()]))
                            .await?]),
                    )
                    .await?,
                    &world.get(&this.get(), "_current_indent").await?,
                )
                .await?,
            ]);
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &this.get(),
                        "_iter_indented_subactions",
                        Args::new([action.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let subaction = thing_2;
                world
                    .call(
                        &invocation_lengths,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .call(
                                        &get_invocation,
                                        "__call__",
                                        Args::new([subaction.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?,
                            &world.get(&this.get(), "_current_indent").await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
            let action_length = call(
                world,
                "builtins:max",
                Args::new([invocation_lengths.clone()]),
            )
            .await?;
            let new_3 = call(
                world,
                "builtins:max",
                Args::new([
                    world.get(&this.get(), "_action_max_length").await?,
                    action_length.clone(),
                ]),
            )
            .await?;
            world.set(&this.get(), "_action_max_length", new_3).await?;
            world
                .call(
                    &this.get(),
                    "_add_item",
                    Args::new([
                        world.get(&this.get(), "_format_action").await?,
                        list(vec![action.clone()]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.add_argument.<locals>.<lambda>`
fn help_formatter_add_argument_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        let this = locals.shared("self");
        Ok(world
            .call(
                &this.get(),
                "_decolor",
                Args::new([world
                    .call(
                        &this.get(),
                        "_format_action_invocation",
                        Args::new([x.clone()]),
                    )
                    .await?]),
            )
            .await?)
    })
}

/// `argparse:HelpFormatter.add_arguments`
fn help_formatter_add_arguments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actions = locals.take("actions");
        let mut each_1 = Each::of(world, &actions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let action = thing_2;
            world
                .call(&this, "add_argument", Args::new([action.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter.format_help`
fn help_formatter_format_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut help = world
            .call(
                &world.get(&this, "_root_section").await?,
                "format_help",
                Args::default(),
            )
            .await?;
        if world.is_true(&help).await? {
            help = world
                .call(
                    &world.get(&this, "_long_break_matcher").await?,
                    "sub",
                    Args::new([text("\n\n"), help.clone()]),
                )
                .await?;
            help = op(
                world,
                Op::Add,
                &world.call(&help, "strip", Args::new([text("\n")])).await?,
                &text("\n"),
            )
            .await?;
        }
        Ok(help.clone())
    })
}

/// `argparse:HelpFormatter._join_parts`
fn help_formatter_join_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part_strings = locals.take("part_strings");
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &part_strings).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let part = thing_3;
                        if !(world.is_true(&part).await?
                            && (!is_same(&part, &world.look_up("argparse:SUPPRESS").await?)))
                        {
                            continue;
                        }
                        all_1.push(part.clone());
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `argparse:HelpFormatter._format_usage`
fn help_formatter_format_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let mut usage = locals.take("usage");
        let actions = locals.take("actions");
        let groups = locals.take("groups");
        let mut prefix = locals.take("prefix");
        let t = world.get(&this.get(), "_theme").await?;
        if prefix.is_none() {
            prefix = call(world, "argparse:_", Args::new([text("usage: ")])).await?;
        }
        if !usage.is_none() {
            usage = op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &world.get(&t, "prog_extra").await?,
                    &op(world, Op::Mod, &usage, &{
                        let new_1 = NewDict::default();
                        new_1.put(text("prog"), {
                            let mut shown_2 = String::new();
                            shown_2 +=
                                &shown(world, &world.get(&t, "prog").await?, ' ', "").await?;
                            shown_2 +=
                                &shown(world, &world.get(&this.get(), "_prog").await?, ' ', "")
                                    .await?;
                            shown_2 +=
                                &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                            shown_2 +=
                                &shown(world, &world.get(&t, "prog_extra").await?, ' ', "").await?;
                            Val::from(shown_2)
                        });
                        new_1.done()
                    })
                    .await?,
                )
                .await?,
                &world.get(&t, "reset").await?,
            )
            .await?;
        } else if usage.is_none() && !world.is_true(&actions).await? {
            usage = {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &world.get(&t, "prog").await?, ' ', "").await?;
                shown_3 += &shown(world, &world.get(&this.get(), "_prog").await?, ' ', "").await?;
                shown_3 += &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                Val::from(shown_3)
            };
        } else if usage.is_none() {
            let prog = op(
                world,
                Op::Mod,
                &text("%(prog)s"),
                &call(
                    world,
                    "builtins:dict",
                    Args::default().with("prog", world.get(&this.get(), "_prog").await?),
                )
                .await?,
            )
            .await?;
            let [part_4, part_5] = unpack(
                world,
                &world
                    .call(
                        &this.get(),
                        "_get_actions_usage_parts",
                        Args::new([actions.clone(), groups.clone()]),
                    )
                    .await?,
            )
            .await?;
            let mut parts = part_4;
            let pos_start = part_5;
            usage = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([call(
                        world,
                        "builtins:filter",
                        Args::new([
                            Val::None,
                            list({
                                let mut all_6 = Vec::new();
                                all_6.push(prog.clone());
                                all_6.extend(world.items(&parts).await?);
                                all_6
                            }),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            let text_width = Shared::of(
                op(
                    world,
                    Op::Sub,
                    &world.get(&this.get(), "_width").await?,
                    &world.get(&this.get(), "_current_indent").await?,
                )
                .await?,
            );
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .call(&this.get(), "_decolor", Args::new([usage.clone()]))
                            .await?]),
                    )
                    .await?,
                )
                .await?,
                &text_width.get(),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                let opt_parts = item(
                    world,
                    &parts,
                    &slice(world, Val::None, pos_start.clone(), Val::None).await?,
                )
                .await?;
                let pos_parts = item(
                    world,
                    &parts,
                    &slice(world, pos_start.clone(), Val::None, Val::None).await?,
                )
                .await?;
                let get_lines = world.closure(
                    "argparse:HelpFormatter._format_usage.<locals>.get_lines",
                    &[],
                    help_formatter_format_usage_get_lines,
                    vec![
                        Param {
                            name: "parts",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "indent",
                            kind: "",
                            default: None,
                        },
                        Param {
                            name: "prefix",
                            kind: "",
                            default: Some(Val::None),
                        },
                    ],
                    &[("self", &this), ("text_width", &text_width)],
                );
                let prog_len = call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .call(&this.get(), "_decolor", Args::new([prog.clone()]))
                        .await?]),
                )
                .await?;
                let mut lines = Val::None;
                if ordered(
                    world,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        &prog_len,
                    )
                    .await?,
                    &op(world, Op::Mul, &Val::Float(0.75), &text_width.get()).await?,
                    std::cmp::Ordering::is_le,
                )
                .await?
                {
                    let indent = op(
                        world,
                        Op::Mul,
                        &text(" "),
                        &op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                                &prog_len,
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    )
                    .await?;
                    if world.is_true(&opt_parts).await? {
                        lines = world
                            .call(
                                &get_lines,
                                "__call__",
                                Args::new([
                                    op(world, Op::Add, &list(vec![prog.clone()]), &opt_parts)
                                        .await?,
                                    indent.clone(),
                                    prefix.clone(),
                                ]),
                            )
                            .await?;
                        world
                            .call(
                                &lines,
                                "extend",
                                Args::new([world
                                    .call(
                                        &get_lines,
                                        "__call__",
                                        Args::new([pos_parts.clone(), indent.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?;
                    } else if world.is_true(&pos_parts).await? {
                        lines = world
                            .call(
                                &get_lines,
                                "__call__",
                                Args::new([
                                    op(world, Op::Add, &list(vec![prog.clone()]), &pos_parts)
                                        .await?,
                                    indent.clone(),
                                    prefix.clone(),
                                ]),
                            )
                            .await?;
                    } else {
                        lines = list(vec![prog.clone()]);
                    }
                } else {
                    let indent = op(
                        world,
                        Op::Mul,
                        &text(" "),
                        &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                    )
                    .await?;
                    parts = op(world, Op::Add, &opt_parts, &pos_parts).await?;
                    lines = world
                        .call(
                            &get_lines,
                            "__call__",
                            Args::new([parts.clone(), indent.clone()]),
                        )
                        .await?;
                    if ordered(
                        world,
                        &call(world, "builtins:len", Args::new([lines.clone()])).await?,
                        &Val::Int(1),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        lines = list(vec![]);
                        world
                            .call(
                                &lines,
                                "extend",
                                Args::new([world
                                    .call(
                                        &get_lines,
                                        "__call__",
                                        Args::new([opt_parts.clone(), indent.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?;
                        world
                            .call(
                                &lines,
                                "extend",
                                Args::new([world
                                    .call(
                                        &get_lines,
                                        "__call__",
                                        Args::new([pos_parts.clone(), indent.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?;
                    }
                    lines = op(world, Op::Add, &list(vec![prog.clone()]), &lines).await?;
                }
                usage = world
                    .call(&text("\n"), "join", Args::new([lines.clone()]))
                    .await?;
            }
            usage = world
                .call(&usage, "removeprefix", Args::new([prog.clone()]))
                .await?;
            usage = {
                let mut shown_7 = String::new();
                shown_7 += &shown(world, &world.get(&t, "prog").await?, ' ', "").await?;
                shown_7 += &shown(world, &prog, ' ', "").await?;
                shown_7 += &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                shown_7 += &shown(world, &usage, ' ', "").await?;
                Val::from(shown_7)
            };
        }
        Ok({
            let mut shown_8 = String::new();
            shown_8 += &shown(world, &world.get(&t, "usage").await?, ' ', "").await?;
            shown_8 += &shown(world, &prefix, ' ', "").await?;
            shown_8 += &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
            shown_8 += &shown(world, &usage, ' ', "").await?;
            shown_8.push_str("\n\n");
            Val::from(shown_8)
        })
    })
}

/// `argparse:HelpFormatter._format_usage.<locals>.get_lines`
fn help_formatter_format_usage_get_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let indent = locals.take("indent");
        let prefix = locals.take("prefix");
        let this = locals.shared("self");
        let text_width = locals.shared("text_width");
        let lines = list(vec![]);
        let mut line = list(vec![]);
        let indent_length = call(world, "builtins:len", Args::new([indent.clone()])).await?;
        let mut line_len = Val::None;
        if !prefix.is_none() {
            line_len = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                &Val::Int(1),
            )
            .await?;
        } else {
            line_len = op(world, Op::Sub, &indent_length, &Val::Int(1)).await?;
        }
        let mut each_1 = Each::of(world, &parts).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let part = thing_2;
            let part_len = call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&this.get(), "_decolor", Args::new([part.clone()]))
                    .await?]),
            )
            .await?;
            if (ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &line_len, &Val::Int(1)).await?,
                    &part_len,
                )
                .await?,
                &text_width.get(),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && world.is_true(&line).await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([op(
                            world,
                            Op::Add,
                            &indent,
                            &world
                                .call(&text(" "), "join", Args::new([line.clone()]))
                                .await?,
                        )
                        .await?]),
                    )
                    .await?;
                line = list(vec![]);
                line_len = op(world, Op::Sub, &indent_length, &Val::Int(1)).await?;
            }
            world
                .call(&line, "append", Args::new([part.clone()]))
                .await?;
            line_len = change(
                world,
                Op::Add,
                &line_len,
                &op(world, Op::Add, &part_len, &Val::Int(1)).await?,
            )
            .await?;
        }
        if world.is_true(&line).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &indent,
                        &world
                            .call(&text(" "), "join", Args::new([line.clone()]))
                            .await?,
                    )
                    .await?]),
                )
                .await?;
        }
        if !prefix.is_none() {
            put_item(
                world,
                &lines,
                &Val::Int(0),
                item(
                    world,
                    &item(world, &lines, &Val::Int(0)).await?,
                    &slice(world, indent_length.clone(), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(lines.clone())
    })
}

/// `argparse:HelpFormatter._is_long_option`
fn help_formatter_is_long_option(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let string = locals.take("string");
        Ok(Val::Bool(
            ordered(
                world,
                &call(world, "builtins:len", Args::new([string.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `argparse:HelpFormatter._get_actions_usage_parts`
fn help_formatter_get_actions_usage_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut actions = locals.take("actions");
        let groups = locals.take("groups");
        actions = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &actions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let action_2 = thing_3;
                if !(!is_same(
                    &world.get(&action_2, "help").await?,
                    &world.look_up("argparse:SUPPRESS").await?,
                )) {
                    continue;
                }
                all_1.push(action_2.clone());
            }
            all_1
        });
        let action_groups = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([actions.clone()]),
            )
            .await?;
        let mut group = Val::None;
        let mut action = Val::None;
        let mut each_4 = Each::of(world, &groups).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            group = thing_5;
            let mut each_6 = Each::of(world, &world.get(&group, "_group_actions").await?).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                action = thing_7;
                if contains(world, &action_groups, &action).await? {
                    put_item(world, &action_groups, &action, group.clone()).await?;
                }
            }
        }
        let positionals = list(vec![]);
        let mut group_actions = Val::None;
        let mut each_8 = Each::of(world, &actions).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            action = thing_9;
            if !(world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?)
            {
                group = world
                    .call(&action_groups, "pop", Args::new([action.clone()]))
                    .await?;
                if world.is_true(&group).await? {
                    group_actions = op(
                        world,
                        Op::Add,
                        &list({
                            let mut all_10 = Vec::new();
                            let mut each_11 =
                                Each::of(world, &world.get(&group, "_group_actions").await?)
                                    .await?;
                            while let Some(thing_12) = each_11.next(world).await? {
                                let action2 = thing_12;
                                if !(world
                                    .is_true(&world.get(&action2, "option_strings").await?)
                                    .await?
                                    && world
                                        .is_true(
                                            &world
                                                .call(
                                                    &action_groups,
                                                    "pop",
                                                    Args::new([action2.clone(), Val::None]),
                                                )
                                                .await?,
                                        )
                                        .await?)
                                {
                                    continue;
                                }
                                all_10.push(action2.clone());
                            }
                            all_10
                        }),
                        &list(vec![action.clone()]),
                    )
                    .await?;
                    world
                        .call(
                            &positionals,
                            "append",
                            Args::new([Val::tuple([
                                world.get(&group, "required").await?,
                                group_actions.clone(),
                            ])]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &positionals,
                            "append",
                            Args::new([Val::tuple([Val::None, list(vec![action.clone()])])]),
                        )
                        .await?;
                }
            }
        }
        let optionals = list(vec![]);
        let mut each_13 = Each::of(world, &actions).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            action = thing_14;
            if world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?
                && (contains(world, &action_groups, &action).await?)
            {
                group = world
                    .call(&action_groups, "pop", Args::new([action.clone()]))
                    .await?;
                if world.is_true(&group).await? {
                    group_actions = op(
                        world,
                        Op::Add,
                        &list(vec![action.clone()]),
                        &list({
                            let mut all_15 = Vec::new();
                            let mut each_16 =
                                Each::of(world, &world.get(&group, "_group_actions").await?)
                                    .await?;
                            while let Some(thing_17) = each_16.next(world).await? {
                                let action2 = thing_17;
                                if !(world
                                    .is_true(&world.get(&action2, "option_strings").await?)
                                    .await?
                                    && world
                                        .is_true(
                                            &world
                                                .call(
                                                    &action_groups,
                                                    "pop",
                                                    Args::new([action2.clone(), Val::None]),
                                                )
                                                .await?,
                                        )
                                        .await?)
                                {
                                    continue;
                                }
                                all_15.push(action2.clone());
                            }
                            all_15
                        }),
                    )
                    .await?;
                    world
                        .call(
                            &optionals,
                            "append",
                            Args::new([Val::tuple([
                                world.get(&group, "required").await?,
                                group_actions.clone(),
                            ])]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &optionals,
                            "append",
                            Args::new([Val::tuple([Val::None, list(vec![action.clone()])])]),
                        )
                        .await?;
                }
            }
        }
        let parts = list(vec![]);
        let t = world.get(&this, "_theme").await?;
        let mut pos_start = Val::None;
        let mut default = Val::None;
        let mut part = Val::None;
        let mut option_string = Val::None;
        let mut option_color = Val::None;
        let mut args_string = Val::None;
        let mut each_18 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([op(world, Op::Add, &optionals, &positionals).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_19) = each_18.next(world).await? {
            let [part_20, part_21] = unpack(world, &thing_19).await?;
            let mut i = part_20;
            let [part_22, part_23] = unpack(world, &part_21).await?;
            let required = part_22;
            group = part_23;
            let start = call(world, "builtins:len", Args::new([parts.clone()])).await?;
            if equal(
                world,
                &i,
                &call(world, "builtins:len", Args::new([optionals.clone()])).await?,
            )
            .await?
            {
                pos_start = start.clone();
            }
            let in_group = Val::Bool(
                ordered(
                    world,
                    &call(world, "builtins:len", Args::new([group.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            );
            let mut each_24 = Each::of(world, &group).await?;
            while let Some(thing_25) = each_24.next(world).await? {
                action = thing_25;
                if !(world
                    .is_true(&world.get(&action, "option_strings").await?)
                    .await?)
                {
                    default = world
                        .call(
                            &this,
                            "_get_default_metavar_for_positional",
                            Args::new([action.clone()]),
                        )
                        .await?;
                    part = world
                        .call(
                            &this,
                            "_format_args",
                            Args::new([action.clone(), default.clone()]),
                        )
                        .await?;
                    if world.is_true(&in_group).await? {
                        if (equal(world, &item(world, &part, &Val::Int(0)).await?, &text("["))
                            .await?)
                            && (equal(world, &item(world, &part, &Val::Int(-1)).await?, &text("]"))
                                .await?)
                        {
                            part = item(
                                world,
                                &part,
                                &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                            )
                            .await?;
                        }
                    }
                    part = op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &world.get(&t, "summary_action").await?,
                            &part,
                        )
                        .await?,
                        &world.get(&t, "reset").await?,
                    )
                    .await?;
                } else {
                    option_string = item(
                        world,
                        &world.get(&action, "option_strings").await?,
                        &Val::Int(0),
                    )
                    .await?;
                    if world
                        .is_true(
                            &world
                                .call(&this, "_is_long_option", Args::new([option_string.clone()]))
                                .await?,
                        )
                        .await?
                    {
                        option_color = world.get(&t, "summary_long_option").await?;
                    } else {
                        option_color = world.get(&t, "summary_short_option").await?;
                    }
                    if equal(world, &world.get(&action, "nargs").await?, &Val::Int(0)).await? {
                        part = world.call(&action, "format_usage", Args::default()).await?;
                        part = {
                            let mut shown_26 = String::new();
                            shown_26 += &shown(world, &option_color, ' ', "").await?;
                            shown_26 += &shown(world, &part, ' ', "").await?;
                            shown_26 +=
                                &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                            Val::from(shown_26)
                        };
                    } else {
                        default = world
                            .call(
                                &this,
                                "_get_default_metavar_for_optional",
                                Args::new([action.clone()]),
                            )
                            .await?;
                        args_string = world
                            .call(
                                &this,
                                "_format_args",
                                Args::new([action.clone(), default.clone()]),
                            )
                            .await?;
                        part = {
                            let mut shown_27 = String::new();
                            shown_27 += &shown(world, &option_color, ' ', "").await?;
                            shown_27 += &shown(world, &option_string, ' ', "").await?;
                            shown_27.push_str(" ");
                            shown_27 +=
                                &shown(world, &world.get(&t, "summary_label").await?, ' ', "")
                                    .await?;
                            shown_27 += &shown(world, &args_string, ' ', "").await?;
                            shown_27 +=
                                &shown(world, &world.get(&t, "reset").await?, ' ', "").await?;
                            Val::from(shown_27)
                        };
                    }
                    if !(world
                        .is_true(&world.get(&action, "required").await?)
                        .await?
                        || world.is_true(&required).await?
                        || world.is_true(&in_group).await?)
                    {
                        part = op(world, Op::Mod, &text("[%s]"), &part).await?;
                    }
                }
                world
                    .call(&parts, "append", Args::new([part.clone()]))
                    .await?;
            }
            if world.is_true(&in_group).await? {
                put_item(
                    world,
                    &parts,
                    &start,
                    op(
                        world,
                        Op::Add,
                        &if world.is_true(&required).await? {
                            text("(")
                        } else {
                            text("[")
                        },
                        &item(world, &parts, &start).await?,
                    )
                    .await?,
                )
                .await?;
                let mut each_28 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:range",
                        Args::new([
                            start.clone(),
                            op(
                                world,
                                Op::Sub,
                                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                                &Val::Int(1),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_29) = each_28.next(world).await? {
                    i = thing_29;
                    let own_30 = parts.clone();
                    let index_31 = i.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &item(world, &own_30, &index_31).await?,
                        &text(" |"),
                    )
                    .await?;
                    put_item(world, &own_30, &index_31, new).await?;
                }
                let own_32 = parts.clone();
                let index_33 = Val::Int(-1);
                let new = change(
                    world,
                    Op::Add,
                    &item(world, &own_32, &index_33).await?,
                    &if world.is_true(&required).await? {
                        text(")")
                    } else {
                        text("]")
                    },
                )
                .await?;
                put_item(world, &own_32, &index_33, new).await?;
            }
        }
        if pos_start.is_none() {
            pos_start = call(world, "builtins:len", Args::new([parts.clone()])).await?;
        }
        Ok(Val::tuple([parts.clone(), pos_start.clone()]))
    })
}

/// `argparse:HelpFormatter._format_text`
fn help_formatter_format_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        if contains(world, &text_, &text("%(prog)")).await? {
            text_ = op(
                world,
                Op::Mod,
                &text_,
                &call(
                    world,
                    "builtins:dict",
                    Args::default().with("prog", world.get(&this, "_prog").await?),
                )
                .await?,
            )
            .await?;
        }
        let text_width = call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &world.get(&this, "_width").await?,
                    &world.get(&this, "_current_indent").await?,
                )
                .await?,
                Val::Int(11),
            ]),
        )
        .await?;
        let indent = op(
            world,
            Op::Mul,
            &text(" "),
            &world.get(&this, "_current_indent").await?,
        )
        .await?;
        op(
            world,
            Op::Add,
            &world
                .call(
                    &this,
                    "_fill_text",
                    Args::new([text_.clone(), text_width.clone(), indent.clone()]),
                )
                .await?,
            &text("\n\n"),
        )
        .await
    })
}

/// `argparse:HelpFormatter._format_action`
fn help_formatter_format_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let help_position = call(
            world,
            "builtins:min",
            Args::new([
                op(
                    world,
                    Op::Add,
                    &world.get(&this, "_action_max_length").await?,
                    &Val::Int(2),
                )
                .await?,
                world.get(&this, "_max_help_position").await?,
            ]),
        )
        .await?;
        let help_width = call(
            world,
            "builtins:max",
            Args::new([
                op(
                    world,
                    Op::Sub,
                    &world.get(&this, "_width").await?,
                    &help_position,
                )
                .await?,
                Val::Int(11),
            ]),
        )
        .await?;
        let action_width = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &help_position,
                &world.get(&this, "_current_indent").await?,
            )
            .await?,
            &Val::Int(2),
        )
        .await?;
        let mut action_header = world
            .call(
                &this,
                "_format_action_invocation",
                Args::new([action.clone()]),
            )
            .await?;
        let action_header_no_color = world
            .call(&this, "_decolor", Args::new([action_header.clone()]))
            .await?;
        let mut indent_first = Val::None;
        if !(world.is_true(&world.get(&action, "help").await?).await?) {
            let tup = Val::tuple([
                world.get(&this, "_current_indent").await?,
                text(""),
                action_header.clone(),
            ]);
            action_header = op(world, Op::Mod, &text("%*s%s\n"), &tup).await?;
        } else if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([action_header_no_color.clone()]),
            )
            .await?,
            &action_width,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let action_header_color = action_header.clone();
            let tup = Val::tuple([
                world.get(&this, "_current_indent").await?,
                text(""),
                action_width.clone(),
                action_header_no_color.clone(),
            ]);
            action_header = op(world, Op::Mod, &text("%*s%-*s  "), &tup).await?;
            action_header = world
                .call(
                    &action_header,
                    "replace",
                    Args::new([action_header_no_color.clone(), action_header_color.clone()]),
                )
                .await?;
            indent_first = Val::Int(0);
        } else {
            let tup = Val::tuple([
                world.get(&this, "_current_indent").await?,
                text(""),
                action_header.clone(),
            ]);
            action_header = op(world, Op::Mod, &text("%*s%s\n"), &tup).await?;
            indent_first = help_position.clone();
        }
        let parts = list(vec![action_header.clone()]);
        if world.is_true(&world.get(&action, "help").await?).await?
            && world
                .is_true(
                    &world
                        .call(&world.get(&action, "help").await?, "strip", Args::default())
                        .await?,
                )
                .await?
        {
            let help_text = world
                .call(&this, "_expand_help", Args::new([action.clone()]))
                .await?;
            if world.is_true(&help_text).await? {
                let help_lines = world
                    .call(
                        &this,
                        "_split_lines",
                        Args::new([help_text.clone(), help_width.clone()]),
                    )
                    .await?;
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &text("%*s%s\n"),
                            &Val::tuple([
                                indent_first.clone(),
                                text(""),
                                item(world, &help_lines, &Val::Int(0)).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                let mut each_1 = Each::of(
                    world,
                    &item(
                        world,
                        &help_lines,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_2) = each_1.next(world).await? {
                    let line = thing_2;
                    world
                        .call(
                            &parts,
                            "append",
                            Args::new([op(
                                world,
                                Op::Mod,
                                &text("%*s%s\n"),
                                &Val::tuple([help_position.clone(), text(""), line.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
        } else if !(world
            .is_true(
                &world
                    .call(&action_header, "endswith", Args::new([text("\n")]))
                    .await?,
            )
            .await?)
        {
            world
                .call(&parts, "append", Args::new([text("\n")]))
                .await?;
        }
        let mut each_3 = Each::of(
            world,
            &world
                .call(
                    &this,
                    "_iter_indented_subactions",
                    Args::new([action.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let subaction = thing_4;
            world
                .call(
                    &parts,
                    "append",
                    Args::new([world
                        .call(&this, "_format_action", Args::new([subaction.clone()]))
                        .await?]),
                )
                .await?;
        }
        world
            .call(&this, "_join_parts", Args::new([parts.clone()]))
            .await
    })
}

/// `argparse:HelpFormatter._format_action_invocation`
fn help_formatter_format_action_invocation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let action = locals.take("action");
        let t = Shared::of(world.get(&this.get(), "_theme").await?);
        if !(world
            .is_true(&world.get(&action, "option_strings").await?)
            .await?)
        {
            let default = world
                .call(
                    &this.get(),
                    "_get_default_metavar_for_positional",
                    Args::new([action.clone()]),
                )
                .await?;
            return op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &world.get(&t.get(), "action").await?,
                    &world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([world
                                .call(
                                    &world
                                        .call(
                                            &this.get(),
                                            "_metavar_formatter",
                                            Args::new([action.clone(), default.clone()]),
                                        )
                                        .await?,
                                    "__call__",
                                    Args::new([Val::Int(1)]),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?,
                &world.get(&t.get(), "reset").await?,
            )
            .await;
        } else {
            let color_option_strings = world.closure(
                "argparse:HelpFormatter._format_action_invocation.<locals>.color_option_strings",
                &[],
                help_formatter_format_action_invocation_color_option_strings,
                vec![Param {
                    name: "strings",
                    kind: "",
                    default: None,
                }],
                &[("self", &this), ("t", &t)],
            );
            if equal(world, &world.get(&action, "nargs").await?, &Val::Int(0)).await? {
                let option_strings = world
                    .call(
                        &color_option_strings,
                        "__call__",
                        Args::new([world.get(&action, "option_strings").await?]),
                    )
                    .await?;
                return world
                    .call(&text(", "), "join", Args::new([option_strings.clone()]))
                    .await;
            } else {
                let default = world
                    .call(
                        &this.get(),
                        "_get_default_metavar_for_optional",
                        Args::new([action.clone()]),
                    )
                    .await?;
                let option_strings = world
                    .call(
                        &color_option_strings,
                        "__call__",
                        Args::new([world.get(&action, "option_strings").await?]),
                    )
                    .await?;
                let args_string = {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &world.get(&t.get(), "label").await?, ' ', "").await?;
                    shown_1 += &shown(
                        world,
                        &world
                            .call(
                                &this.get(),
                                "_format_args",
                                Args::new([action.clone(), default.clone()]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1 += &shown(world, &world.get(&t.get(), "reset").await?, ' ', "").await?;
                    Val::from(shown_1)
                };
                return op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world
                            .call(&text(", "), "join", Args::new([option_strings.clone()]))
                            .await?,
                        &text(" "),
                    )
                    .await?,
                    &args_string,
                )
                .await;
            }
        }
    })
}

/// `argparse:HelpFormatter._format_action_invocation.<locals>.color_option_strings`
fn help_formatter_format_action_invocation_color_option_strings(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let strings = locals.take("strings");
        let this = locals.shared("self");
        let t = locals.shared("t");
        let parts = list(vec![]);
        let mut each_1 = Each::of(world, &strings).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let s = thing_2;
            if world
                .is_true(
                    &world
                        .call(&this.get(), "_is_long_option", Args::new([s.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3 +=
                                &shown(world, &world.get(&t.get(), "long_option").await?, ' ', "")
                                    .await?;
                            shown_3 += &shown(world, &s, ' ', "").await?;
                            shown_3 += &shown(world, &world.get(&t.get(), "reset").await?, ' ', "")
                                .await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &parts,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4 +=
                                &shown(world, &world.get(&t.get(), "short_option").await?, ' ', "")
                                    .await?;
                            shown_4 += &shown(world, &s, ' ', "").await?;
                            shown_4 += &shown(world, &world.get(&t.get(), "reset").await?, ' ', "")
                                .await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
            }
        }
        Ok(parts.clone())
    })
}

/// `argparse:HelpFormatter._metavar_formatter`
fn help_formatter_metavar_formatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let default_metavar = locals.take("default_metavar");
        let result = Shared::of(Val::None);
        if !world.get(&action, "metavar").await?.is_none() {
            result.set(world.get(&action, "metavar").await?);
        } else if !world.get(&action, "choices").await?.is_none() {
            result.set(
                op(
                    world,
                    Op::Mod,
                    &text("{%s}"),
                    &world
                        .call(
                            &text(","),
                            "join",
                            Args::new([call(
                                world,
                                "builtins:map",
                                Args::new([
                                    world.name("builtins:str")?,
                                    world.get(&action, "choices").await?,
                                ]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?,
            );
        } else {
            result.set(default_metavar.clone());
        }
        let format = world.closure(
            "argparse:HelpFormatter._metavar_formatter.<locals>.format",
            &[],
            help_formatter_metavar_formatter_format,
            vec![Param {
                name: "tuple_size",
                kind: "",
                default: None,
            }],
            &[("result", &result)],
        );
        Ok(format.clone())
    })
}

/// `argparse:HelpFormatter._metavar_formatter.<locals>.format`
fn help_formatter_metavar_formatter_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tuple_size = locals.take("tuple_size");
        let result = locals.shared("result");
        if world
            .is_instance(&result.get(), &world.name("builtins:tuple")?)
            .await?
        {
            return Ok(result.get());
        } else {
            return op(world, Op::Mul, &Val::tuple([result.get()]), &tuple_size).await;
        }
    })
}

/// `argparse:HelpFormatter._format_args`
fn help_formatter_format_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let default_metavar = locals.take("default_metavar");
        let get_metavar = world
            .call(
                &this,
                "_metavar_formatter",
                Args::new([action.clone(), default_metavar.clone()]),
            )
            .await?;
        let mut result = Val::None;
        if world.get(&action, "nargs").await?.is_none() {
            result = op(
                world,
                Op::Mod,
                &text("%s"),
                &world
                    .call(&get_metavar, "__call__", Args::new([Val::Int(1)]))
                    .await?,
            )
            .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:OPTIONAL").await?,
        )
        .await?
        {
            result = op(
                world,
                Op::Mod,
                &text("[%s]"),
                &world
                    .call(&get_metavar, "__call__", Args::new([Val::Int(1)]))
                    .await?,
            )
            .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:ZERO_OR_MORE").await?,
        )
        .await?
        {
            let metavar = world
                .call(&get_metavar, "__call__", Args::new([Val::Int(1)]))
                .await?;
            if equal(
                world,
                &call(world, "builtins:len", Args::new([metavar.clone()])).await?,
                &Val::Int(2),
            )
            .await?
            {
                result = op(world, Op::Mod, &text("[%s [%s ...]]"), &metavar).await?;
            } else {
                result = op(world, Op::Mod, &text("[%s ...]"), &metavar).await?;
            }
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:ONE_OR_MORE").await?,
        )
        .await?
        {
            result = op(
                world,
                Op::Mod,
                &text("%s [%s ...]"),
                &world
                    .call(&get_metavar, "__call__", Args::new([Val::Int(2)]))
                    .await?,
            )
            .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:REMAINDER").await?,
        )
        .await?
        {
            result = text("...");
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:PARSER").await?,
        )
        .await?
        {
            result = op(
                world,
                Op::Mod,
                &text("%s ..."),
                &world
                    .call(&get_metavar, "__call__", Args::new([Val::Int(1)]))
                    .await?,
            )
            .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:SUPPRESS").await?,
        )
        .await?
        {
            result = text("");
        } else {
            let mut formats = Val::None;
            let mut done_1 = block(async {
                formats = list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([world.get(&action, "nargs").await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let _unused = thing_4;
                        all_2.push(text("%s"));
                    }
                    all_2
                });
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_1 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:TypeError")?).await? {
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([text("invalid nargs value")]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            result = op(
                world,
                Op::Mod,
                &world
                    .call(&text(" "), "join", Args::new([formats.clone()]))
                    .await?,
                &world
                    .call(
                        &get_metavar,
                        "__call__",
                        Args::new([world.get(&action, "nargs").await?]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `argparse:HelpFormatter._expand_help`
fn help_formatter_expand_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let help_string = world
            .call(&this, "_get_help_string", Args::new([action.clone()]))
            .await?;
        if !contains(world, &help_string, &text("%")).await? {
            return Ok(help_string.clone());
        }
        let params = call(
            world,
            "builtins:dict",
            Args::new([call(world, "builtins:vars", Args::new([action.clone()])).await?])
                .with("prog", world.get(&this, "_prog").await?),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:list", Args::new([params.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let value = item(world, &params, &name).await?;
            if is_same(&value, &world.look_up("argparse:SUPPRESS").await?) {
                remove_item(world, &params, &name).await?;
            } else if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([value.clone(), text("__name__")]),
                    )
                    .await?,
                )
                .await?
            {
                put_item(world, &params, &name, world.get(&value, "__name__").await?).await?;
            }
        }
        if !world
            .call(&params, "get", Args::new([text("choices")]))
            .await?
            .is_none()
        {
            put_item(
                world,
                &params,
                &text("choices"),
                world
                    .call(
                        &text(", "),
                        "join",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([
                                world.name("builtins:str")?,
                                item(world, &params, &text("choices")).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?;
        }
        op(world, Op::Mod, &help_string, &params).await
    })
}

/// `argparse:HelpFormatter._iter_indented_subactions`
fn help_formatter_iter_indented_subactions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let mut get_subactions = Val::None;
        let mut done_1 = block(async {
            get_subactions = world.get(&action, "_get_subactions").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                world.call(&this, "_indent", Args::default()).await?;
                drop({
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .call(&get_subactions, "__call__", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        locals.give(thing_4).await?;
                    }
                    Val::None
                });
                world.call(&this, "_dedent", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `argparse:HelpFormatter._split_lines`
fn help_formatter_split_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        let width = locals.take("width");
        text_ = world
            .call(
                &world
                    .call(
                        &world.get(&this, "_whitespace_matcher").await?,
                        "sub",
                        Args::new([text(" "), text_.clone()]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let textwrap = world.look_up("textwrap").await?;
        world
            .call(&textwrap, "wrap", Args::new([text_.clone(), width.clone()]))
            .await
    })
}

/// `argparse:HelpFormatter._fill_text`
fn help_formatter_fill_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        let width = locals.take("width");
        let indent = locals.take("indent");
        text_ = world
            .call(
                &world
                    .call(
                        &world.get(&this, "_whitespace_matcher").await?,
                        "sub",
                        Args::new([text(" "), text_.clone()]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await?;
        let textwrap = world.look_up("textwrap").await?;
        world
            .call(
                &textwrap,
                "fill",
                Args::new([text_.clone(), width.clone()])
                    .with("initial_indent", indent.clone())
                    .with("subsequent_indent", indent.clone()),
            )
            .await
    })
}

/// `argparse:HelpFormatter._get_help_string`
fn help_formatter_get_help_string(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        world.get(&action, "help").await
    })
}

/// `argparse:HelpFormatter._get_default_metavar_for_optional`
fn help_formatter_get_default_metavar_for_optional(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        world
            .call(&world.get(&action, "dest").await?, "upper", Args::default())
            .await
    })
}

/// `argparse:HelpFormatter._get_default_metavar_for_positional`
fn help_formatter_get_default_metavar_for_positional(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        world.get(&action, "dest").await
    })
}

/// `argparse:RawDescriptionHelpFormatter._fill_text`
fn raw_description_help_formatter_fill_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let indent = locals.take("indent");
        world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &text_,
                                "splitlines",
                                Args::default().with("keepends", Val::Bool(true)),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let line = thing_3;
                        all_1.push(op(world, Op::Add, &indent, &line).await?);
                    }
                    all_1
                })]),
            )
            .await
    })
}

/// `argparse:RawTextHelpFormatter._split_lines`
fn raw_text_help_formatter_split_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world.call(&text_, "splitlines", Args::default()).await
    })
}

/// `argparse:ArgumentDefaultsHelpFormatter._get_help_string`
fn argument_defaults_help_formatter_get_help_string(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let mut help = world.get(&action, "help").await?;
        if help.is_none() {
            help = text("");
        }
        if (!contains(world, &help, &text("%(default)")).await?)
            && (!is_same(
                &world.get(&action, "default").await?,
                &world.look_up("argparse:SUPPRESS").await?,
            ))
            && !(world
                .is_true(&world.get(&action, "required").await?)
                .await?)
        {
            let defaulting_nargs = Val::tuple([
                world.look_up("argparse:OPTIONAL").await?,
                world.look_up("argparse:ZERO_OR_MORE").await?,
            ]);
            if world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?
                || (contains(
                    world,
                    &defaulting_nargs,
                    &world.get(&action, "nargs").await?,
                )
                .await?)
            {
                help = change(
                    world,
                    Op::Add,
                    &help,
                    &call(
                        world,
                        "argparse:_",
                        Args::new([text(" (default: %(default)s)")]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        Ok(help.clone())
    })
}

/// `argparse:MetavarTypeHelpFormatter._get_default_metavar_for_optional`
fn metavar_type_help_formatter_get_default_metavar_for_optional(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        world.get(&action, "type.__name__").await
    })
}

/// `argparse:MetavarTypeHelpFormatter._get_default_metavar_for_positional`
fn metavar_type_help_formatter_get_default_metavar_for_positional(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        world.get(&action, "type.__name__").await
    })
}

/// `argparse:_get_action_name`
fn get_action_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argument = locals.take("argument");
        if argument.is_none() {
            return Ok(Val::None);
        } else if world
            .is_true(&world.get(&argument, "option_strings").await?)
            .await?
        {
            return world
                .call(
                    &text("/"),
                    "join",
                    Args::new([world.get(&argument, "option_strings").await?]),
                )
                .await;
        } else if !contains(
            world,
            &Val::tuple([Val::None, world.look_up("argparse:SUPPRESS").await?]),
            &world.get(&argument, "metavar").await?,
        )
        .await?
        {
            let metavar = world.get(&argument, "metavar").await?;
            if !(world
                .is_instance(&metavar, &world.name("builtins:tuple")?)
                .await?)
            {
                return Ok(metavar.clone());
            }
            if (equal(
                world,
                &world.get(&argument, "nargs").await?,
                &world.look_up("argparse:ZERO_OR_MORE").await?,
            )
            .await?)
                && (equal(
                    world,
                    &call(world, "builtins:len", Args::new([metavar.clone()])).await?,
                    &Val::Int(2),
                )
                .await?)
            {
                return op(world, Op::Mod, &text("%s[, %s]"), &metavar).await;
            } else if equal(
                world,
                &world.get(&argument, "nargs").await?,
                &world.look_up("argparse:ONE_OR_MORE").await?,
            )
            .await?
            {
                return op(world, Op::Mod, &text("%s[, %s]"), &metavar).await;
            } else {
                return world
                    .call(&text(", "), "join", Args::new([metavar.clone()]))
                    .await;
            }
        } else if !contains(
            world,
            &Val::tuple([Val::None, world.look_up("argparse:SUPPRESS").await?]),
            &world.get(&argument, "dest").await?,
        )
        .await?
        {
            return world.get(&argument, "dest").await;
        } else if world
            .is_true(&world.get(&argument, "choices").await?)
            .await?
        {
            return op(
                world,
                Op::Mod,
                &text("{%s}"),
                &world
                    .call(
                        &text(","),
                        "join",
                        Args::new([call(
                            world,
                            "builtins:map",
                            Args::new([
                                world.name("builtins:str")?,
                                world.get(&argument, "choices").await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await;
        } else {
            return Ok(Val::None);
        }
    })
}

/// `argparse:ArgumentError.__init__`
fn argument_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let argument = locals.take("argument");
        let message = locals.take("message");
        world
            .set(
                &this,
                "argument_name",
                call(
                    world,
                    "argparse:_get_action_name",
                    Args::new([argument.clone()]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "message", message.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:ArgumentError.__str__`
fn argument_error_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut format = Val::None;
        if world.get(&this, "argument_name").await?.is_none() {
            format = text("%(message)s");
        } else {
            format = call(
                world,
                "argparse:_",
                Args::new([text("argument %(argument_name)s: %(message)s")]),
            )
            .await?;
        }
        op(
            world,
            Op::Mod,
            &format,
            &call(
                world,
                "builtins:dict",
                Args::default()
                    .with("message", world.get(&this, "message").await?)
                    .with("argument_name", world.get(&this, "argument_name").await?),
            )
            .await?,
        )
        .await
    })
}

/// `argparse:Action.__init__`
fn action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let nargs = locals.take("nargs");
        let const_ = locals.take("const");
        let default = locals.take("default");
        let type_ = locals.take("type");
        let choices = locals.take("choices");
        let required = locals.take("required");
        let help = locals.take("help");
        let metavar = locals.take("metavar");
        let deprecated = locals.take("deprecated");
        world
            .set(&this, "option_strings", option_strings.clone())
            .await?;
        world.set(&this, "dest", dest.clone()).await?;
        world.set(&this, "nargs", nargs.clone()).await?;
        world.set(&this, "const", const_.clone()).await?;
        world.set(&this, "default", default.clone()).await?;
        world.set(&this, "type", type_.clone()).await?;
        world.set(&this, "choices", choices.clone()).await?;
        world.set(&this, "required", required.clone()).await?;
        world.set(&this, "help", help.clone()).await?;
        world.set(&this, "metavar", metavar.clone()).await?;
        world.set(&this, "deprecated", deprecated.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:Action._get_kwargs`
fn action_get_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let names = list(vec![
            text("option_strings"),
            text("dest"),
            text("nargs"),
            text("const"),
            text("default"),
            text("type"),
            text("choices"),
            text("required"),
            text("help"),
            text("metavar"),
            text("deprecated"),
        ]);
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &names).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                all_1.push(Val::tuple([
                    name.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), name.clone()]),
                    )
                    .await?,
                ]));
            }
            all_1
        }))
    })
}

/// `argparse:Action.format_usage`
fn action_format_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        item(
            world,
            &world.get(&this, "option_strings").await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `argparse:Action.__call__`
fn action_call(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:NotImplementedError",
                Args::new([text(".__call__() not defined")]),
            )
            .await?,
        )
        .await);
    })
}

/// `argparse:BooleanOptionalAction.__init__`
fn boolean_optional_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        let option_strings_2 = list(vec![]);
        let mut each_1 = Each::of(world, &option_strings).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut option_string = thing_2;
            world
                .call(
                    &option_strings_2,
                    "append",
                    Args::new([option_string.clone()]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&option_string, "startswith", Args::new([text("--")]))
                        .await?,
                )
                .await?
            {
                if world
                    .is_true(
                        &world
                            .call(&option_string, "startswith", Args::new([text("--no-")]))
                            .await?,
                    )
                    .await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("invalid option name ");
                                shown_3 += &shown(world, &option_string, 'r', "").await?;
                                shown_3.push_str(" for BooleanOptionalAction");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                option_string = op(
                    world,
                    Op::Add,
                    &text("--no-"),
                    &item(
                        world,
                        &option_string,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
                world
                    .call(
                        &option_strings_2,
                        "append",
                        Args::new([option_string.clone()]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("argparse:BooleanOptionalAction"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings_2.clone())
                    .with("dest", dest.clone())
                    .with("nargs", Val::Int(0))
                    .with("default", default.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:BooleanOptionalAction.__call__`
fn boolean_optional_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let option_string = locals.take("option_string");
        if contains(
            world,
            &world.get(&this, "option_strings").await?,
            &option_string,
        )
        .await?
        {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    namespace.clone(),
                    world.get(&this, "dest").await?,
                    Val::Bool(
                        !(world
                            .is_true(
                                &world
                                    .call(&option_string, "startswith", Args::new([text("--no-")]))
                                    .await?,
                            )
                            .await?),
                    ),
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:BooleanOptionalAction.format_usage`
fn boolean_optional_action_format_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &text(" | "),
                "join",
                Args::new([world.get(&this, "option_strings").await?]),
            )
            .await
    })
}

/// `argparse:_StoreAction.__init__`
fn store_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let nargs = locals.take("nargs");
        let const_ = locals.take("const");
        let default = locals.take("default");
        let type_ = locals.take("type");
        let choices = locals.take("choices");
        let required = locals.take("required");
        let help = locals.take("help");
        let metavar = locals.take("metavar");
        let deprecated = locals.take("deprecated");
        if equal(world, &nargs, &Val::Int(0)).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("nargs for store actions must be != 0; if you have nothing to store, actions such as store true or store const may be more appropriate")])).await?).await);
        }
        if !const_.is_none()
            && (!equal(world, &nargs, &world.look_up("argparse:OPTIONAL").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("nargs must be %r to supply const"),
                        &world.look_up("argparse:OPTIONAL").await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.look_up("argparse:_StoreAction").await?, this.clone()]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", nargs.clone())
                    .with("const", const_.clone())
                    .with("default", default.clone())
                    .with("type", type_.clone())
                    .with("choices", choices.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("metavar", metavar.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_StoreAction.__call__`
fn store_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let values = locals.take("values");
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                values.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:_StoreConstAction.__init__`
fn store_const_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let const_ = locals.take("const");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_StoreConstAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", Val::Int(0))
                    .with("const", const_.clone())
                    .with("default", default.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_StoreConstAction.__call__`
fn store_const_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                world.get(&this, "const").await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:_StoreTrueAction.__init__`
fn store_true_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_StoreTrueAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("const", Val::Bool(true))
                    .with("deprecated", deprecated.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("default", default.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_StoreFalseAction.__init__`
fn store_false_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_StoreFalseAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("const", Val::Bool(false))
                    .with("default", default.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_AppendAction.__init__`
fn append_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let nargs = locals.take("nargs");
        let const_ = locals.take("const");
        let default = locals.take("default");
        let type_ = locals.take("type");
        let choices = locals.take("choices");
        let required = locals.take("required");
        let help = locals.take("help");
        let metavar = locals.take("metavar");
        let deprecated = locals.take("deprecated");
        if equal(world, &nargs, &Val::Int(0)).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("nargs for append actions must be != 0; if arg strings are not supplying the value to append, the append const action may be more appropriate")])).await?).await);
        }
        if !const_.is_none()
            && (!equal(world, &nargs, &world.look_up("argparse:OPTIONAL").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("nargs must be %r to supply const"),
                        &world.look_up("argparse:OPTIONAL").await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.look_up("argparse:_AppendAction").await?, this.clone()]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", nargs.clone())
                    .with("const", const_.clone())
                    .with("default", default.clone())
                    .with("type", type_.clone())
                    .with("choices", choices.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("metavar", metavar.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_AppendAction.__call__`
fn append_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let values = locals.take("values");
        let mut items = call(
            world,
            "builtins:getattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                Val::None,
            ]),
        )
        .await?;
        items = call(world, "argparse:_copy_items", Args::new([items.clone()])).await?;
        world
            .call(&items, "append", Args::new([values.clone()]))
            .await?;
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                items.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:_AppendConstAction.__init__`
fn append_const_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let const_ = locals.take("const");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let metavar = locals.take("metavar");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_AppendConstAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", Val::Int(0))
                    .with("const", const_.clone())
                    .with("default", default.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("metavar", metavar.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_AppendConstAction.__call__`
fn append_const_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let mut items = call(
            world,
            "builtins:getattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                Val::None,
            ]),
        )
        .await?;
        items = call(world, "argparse:_copy_items", Args::new([items.clone()])).await?;
        world
            .call(
                &items,
                "append",
                Args::new([world.get(&this, "const").await?]),
            )
            .await?;
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                items.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:_CountAction.__init__`
fn count_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let required = locals.take("required");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.look_up("argparse:_CountAction").await?, this.clone()]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", Val::Int(0))
                    .with("default", default.clone())
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_CountAction.__call__`
fn count_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let mut count = call(
            world,
            "builtins:getattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                Val::None,
            ]),
        )
        .await?;
        if count.is_none() {
            count = Val::Int(0);
        }
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                op(world, Op::Add, &count, &Val::Int(1)).await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:_HelpAction.__init__`
fn help_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let help = locals.take("help");
        let deprecated = locals.take("deprecated");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.look_up("argparse:_HelpAction").await?, this.clone()]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("default", default.clone())
                    .with("nargs", Val::Int(0))
                    .with("help", help.clone())
                    .with("deprecated", deprecated.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_HelpAction.__call__`
fn help_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parser = locals.take("parser");
        world.call(&parser, "print_help", Args::default()).await?;
        world.call(&parser, "exit", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `argparse:_VersionAction.__init__`
fn version_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let version = locals.take("version");
        let dest = locals.take("dest");
        let default = locals.take("default");
        let mut help = locals.take("help");
        if help.is_none() {
            help = call(
                world,
                "argparse:_",
                Args::new([text("show program's version number and exit")]),
            )
            .await?;
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_VersionAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("default", default.clone())
                    .with("nargs", Val::Int(0))
                    .with("help", help.clone()),
            )
            .await?;
        world.set(&this, "version", version.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:_VersionAction.__call__`
fn version_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parser = locals.take("parser");
        let mut version = world.get(&this, "version").await?;
        if version.is_none() {
            version = world.get(&parser, "version").await?;
        }
        let formatter = world
            .call(&parser, "_get_formatter", Args::default())
            .await?;
        world
            .call(&formatter, "add_text", Args::new([version.clone()]))
            .await?;
        world
            .call(
                &parser,
                "_print_message",
                Args::new([
                    world
                        .call(&formatter, "format_help", Args::default())
                        .await?,
                    world.look_up("sys:stdout").await?,
                ]),
            )
            .await?;
        world.call(&parser, "exit", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `argparse:_SubParsersAction._ChoicesPseudoAction.__init__`
fn sub_parsers_action_choices_pseudo_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let aliases = locals.take("aliases");
        let help = locals.take("help");
        let value_1 = name.clone();
        let mut metavar = value_1.clone();
        let dest = value_1.clone();
        if world.is_true(&aliases).await? {
            metavar = change(
                world,
                Op::Add,
                &metavar,
                &op(
                    world,
                    Op::Mod,
                    &text(" (%s)"),
                    &world
                        .call(&text(", "), "join", Args::new([aliases.clone()]))
                        .await?,
                )
                .await?,
            )
            .await?;
        }
        let sup = call(
            world,
            "builtins:super",
            Args::new([
                world
                    .get(
                        &world.look_up("argparse:_SubParsersAction").await?,
                        "_ChoicesPseudoAction",
                    )
                    .await?,
                this.clone(),
            ]),
        )
        .await?;
        world
            .call(
                &sup,
                "__init__",
                Args::default()
                    .with("option_strings", list(vec![]))
                    .with("dest", dest.clone())
                    .with("help", help.clone())
                    .with("metavar", metavar.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_SubParsersAction.__init__`
fn sub_parsers_action_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let option_strings = locals.take("option_strings");
        let prog = locals.take("prog");
        let parser_class = locals.take("parser_class");
        let dest = locals.take("dest");
        let required = locals.take("required");
        let help = locals.take("help");
        let metavar = locals.take("metavar");
        world.set(&this, "_prog_prefix", prog.clone()).await?;
        world
            .set(&this, "_parser_class", parser_class.clone())
            .await?;
        world
            .set(&this, "_name_parser_map", NewDict::default().done())
            .await?;
        world.set(&this, "_choices_actions", list(vec![])).await?;
        world
            .set(
                &this,
                "_deprecated",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_color", Val::Bool(true)).await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_SubParsersAction").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .with("option_strings", option_strings.clone())
                    .with("dest", dest.clone())
                    .with("nargs", world.look_up("argparse:PARSER").await?)
                    .with("choices", world.get(&this, "_name_parser_map").await?)
                    .with("required", required.clone())
                    .with("help", help.clone())
                    .with("metavar", metavar.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_SubParsersAction.add_parser`
fn sub_parsers_action_add_parser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let deprecated = locals.take("deprecated");
        let kwargs = locals.take("kwargs");
        if world
            .call(&kwargs, "get", Args::new([text("prog")]))
            .await?
            .is_none()
        {
            put_item(
                world,
                &kwargs,
                &text("prog"),
                op(
                    world,
                    Op::Mod,
                    &text("%s %s"),
                    &Val::tuple([world.get(&this, "_prog_prefix").await?, name.clone()]),
                )
                .await?,
            )
            .await?;
        }
        if world
            .call(&kwargs, "get", Args::new([text("color")]))
            .await?
            .is_none()
        {
            put_item(
                world,
                &kwargs,
                &text("color"),
                world.get(&this, "_color").await?,
            )
            .await?;
        }
        let aliases = world
            .call(&kwargs, "pop", Args::new([text("aliases"), Val::tuple([])]))
            .await?;
        if contains(world, &world.get(&this, "_name_parser_map").await?, &name).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("conflicting subparser: ");
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut alias = Val::None;
        let mut each_2 = Each::of(world, &aliases).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            alias = thing_3;
            if contains(world, &world.get(&this, "_name_parser_map").await?, &alias).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("conflicting subparser alias: ");
                            shown_4 += &shown(world, &alias, ' ', "").await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let mut choice_action = Val::None;
        if contains(world, &kwargs, &text("help")).await? {
            let help = world
                .call(&kwargs, "pop", Args::new([text("help")]))
                .await?;
            choice_action = world
                .call(
                    &this,
                    "_ChoicesPseudoAction",
                    Args::new([name.clone(), aliases.clone(), help.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_choices_actions").await?,
                    "append",
                    Args::new([choice_action.clone()]),
                )
                .await?;
        } else {
            choice_action = Val::None;
        }
        let parser = world
            .call(
                &this,
                "_parser_class",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await?;
        if !choice_action.is_none() {
            world
                .call(&parser, "_check_help", Args::new([choice_action.clone()]))
                .await?;
        }
        let new_5 = parser.clone();
        put_item(
            world,
            &world.get(&this, "_name_parser_map").await?,
            &name,
            new_5,
        )
        .await?;
        let mut each_6 = Each::of(world, &aliases).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            alias = thing_7;
            let new_8 = parser.clone();
            put_item(
                world,
                &world.get(&this, "_name_parser_map").await?,
                &alias,
                new_8,
            )
            .await?;
        }
        if world.is_true(&deprecated).await? {
            world
                .call(
                    &world.get(&this, "_deprecated").await?,
                    "add",
                    Args::new([name.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_deprecated").await?,
                    "update",
                    Args::new([aliases.clone()]),
                )
                .await?;
        }
        Ok(parser.clone())
    })
}

/// `argparse:_SubParsersAction._get_subactions`
fn sub_parsers_action_get_subactions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_choices_actions").await
    })
}

/// `argparse:_SubParsersAction.__call__`
fn sub_parsers_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let parser = locals.take("parser");
        let namespace = locals.take("namespace");
        let values = locals.take("values");
        let parser_name = item(world, &values, &Val::Int(0)).await?;
        let mut arg_strings = item(
            world,
            &values,
            &slice(world, Val::Int(1), Val::None, Val::None).await?,
        )
        .await?;
        if !is_same(
            &world.get(&this, "dest").await?,
            &world.look_up("argparse:SUPPRESS").await?,
        ) {
            call(
                world,
                "builtins:setattr",
                Args::new([
                    namespace.clone(),
                    world.get(&this, "dest").await?,
                    parser_name.clone(),
                ]),
            )
            .await?;
        }
        let mut subparser = Val::None;
        let mut done_1 = block(async {
            subparser = item(
                world,
                &world.get(&this, "_name_parser_map").await?,
                &parser_name,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    let args_ = {
                        let new_3 = NewDict::default();
                        new_3.put(text("parser_name"), parser_name.clone());
                        new_3.put(
                            text("choices"),
                            world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world.get(&this, "_name_parser_map").await?]),
                                )
                                .await?,
                        );
                        new_3.done()
                    };
                    let msg = op(
                        world,
                        Op::Mod,
                        &call(
                            world,
                            "argparse:_",
                            Args::new([text(
                                "unknown parser %(parser_name)r (choices: %(choices)s)",
                            )]),
                        )
                        .await?,
                        &args_,
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([this.clone(), msg.clone()]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if contains(world, &world.get(&this, "_deprecated").await?, &parser_name).await? {
            world
                .call(
                    &parser,
                    "_warning",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &call(
                            world,
                            "argparse:_",
                            Args::new([text("command '%(parser_name)s' is deprecated")]),
                        )
                        .await?,
                        &{
                            let new_4 = NewDict::default();
                            new_4.put(text("parser_name"), parser_name.clone());
                            new_4.done()
                        },
                    )
                    .await?]),
                )
                .await?;
        }
        let [part_5, part_6] = unpack(
            world,
            &world
                .call(
                    &subparser,
                    "parse_known_args",
                    Args::new([arg_strings.clone(), Val::None]),
                )
                .await?,
        )
        .await?;
        let subnamespace = part_5;
        arg_strings = part_6;
        let mut each_7 = Each::of(
            world,
            &world
                .call(
                    &call(world, "builtins:vars", Args::new([subnamespace.clone()])).await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let key = part_9;
            let value = part_10;
            call(
                world,
                "builtins:setattr",
                Args::new([namespace.clone(), key.clone(), value.clone()]),
            )
            .await?;
        }
        if world.is_true(&arg_strings).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([
                            namespace.clone(),
                            world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        namespace.clone(),
                        world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                        list(vec![]),
                    ]),
                )
                .await?;
            }
            world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            namespace.clone(),
                            world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                        ]),
                    )
                    .await?,
                    "extend",
                    Args::new([arg_strings.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:_ExtendAction.__call__`
fn extend_action_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let namespace = locals.take("namespace");
        let values = locals.take("values");
        let mut items = call(
            world,
            "builtins:getattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                Val::None,
            ]),
        )
        .await?;
        items = call(world, "argparse:_copy_items", Args::new([items.clone()])).await?;
        world
            .call(&items, "extend", Args::new([values.clone()]))
            .await?;
        call(
            world,
            "builtins:setattr",
            Args::new([
                namespace.clone(),
                world.get(&this, "dest").await?,
                items.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `argparse:FileType.__init__`
fn file_type_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mode = locals.take("mode");
        let bufsize = locals.take("bufsize");
        let encoding = locals.take("encoding");
        let errors = locals.take("errors");
        let warnings = world.look_up("warnings").await?;
        world
            .call(
                &warnings,
                "warn",
                Args::new([text(
                    "FileType is deprecated. Simply open files after parsing arguments.",
                )])
                .with(
                    "category",
                    world.name("builtins:PendingDeprecationWarning")?,
                )
                .with("stacklevel", Val::Int(2)),
            )
            .await?;
        world.set(&this, "_mode", mode.clone()).await?;
        world.set(&this, "_bufsize", bufsize.clone()).await?;
        world.set(&this, "_encoding", encoding.clone()).await?;
        world.set(&this, "_errors", errors.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:FileType.__call__`
fn file_type_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let string = locals.take("string");
        if equal(world, &string, &text("-")).await? {
            if contains(world, &world.get(&this, "_mode").await?, &text("r")).await? {
                return Ok(
                    if contains(world, &world.get(&this, "_mode").await?, &text("b")).await? {
                        world.look_up("sys:stdin.buffer").await?
                    } else {
                        world.look_up("sys:stdin").await?
                    },
                );
            } else if {
                let mut found_1 = false;
                let mut each_3 = Each::of(world, &text("wax")).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let c = thing_4;
                    if contains(world, &world.get(&this, "_mode").await?, &c).await? {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            } {
                return Ok(
                    if contains(world, &world.get(&this, "_mode").await?, &text("b")).await? {
                        world.look_up("sys:stdout.buffer").await?
                    } else {
                        world.look_up("sys:stdout").await?
                    },
                );
            } else {
                let msg = op(
                    world,
                    Op::Mod,
                    &call(
                        world,
                        "argparse:_",
                        Args::new([text("argument \"-\" with mode %r")]),
                    )
                    .await?,
                    &world.get(&this, "_mode").await?,
                )
                .await?;
                return Err(raised(
                    world,
                    &call(world, "builtins:ValueError", Args::new([msg.clone()])).await?,
                )
                .await);
            }
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:open",
                    Args::new([
                        string.clone(),
                        world.get(&this, "_mode").await?,
                        world.get(&this, "_bufsize").await?,
                        world.get(&this, "_encoding").await?,
                        world.get(&this, "_errors").await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_6.clone());
                done_5 = block(async {
                    let args_ = {
                        let new_7 = NewDict::default();
                        new_7.put(text("filename"), string.clone());
                        new_7.put(text("error"), e.clone());
                        new_7.done()
                    };
                    let message = call(
                        world,
                        "argparse:_",
                        Args::new([text("can't open '%(filename)s': %(error)s")]),
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentTypeError",
                            Args::new([op(world, Op::Mod, &message, &args_).await?]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `argparse:FileType.__repr__`
fn file_type_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = Val::tuple([
            world.get(&this, "_mode").await?,
            world.get(&this, "_bufsize").await?,
        ]);
        let kwargs = list(vec![
            Val::tuple([text("encoding"), world.get(&this, "_encoding").await?]),
            Val::tuple([text("errors"), world.get(&this, "_errors").await?]),
        ]);
        let args_str = world
            .call(
                &text(", "),
                "join",
                Args::new([op(
                    world,
                    Op::Add,
                    &list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &args_).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let arg = thing_3;
                            if !(!equal(world, &arg, &Val::Int(-1)).await?) {
                                continue;
                            }
                            all_1.push(
                                call(world, "builtins:repr", Args::new([arg.clone()])).await?,
                            );
                        }
                        all_1
                    }),
                    &list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &kwargs).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let [part_7, part_8] = unpack(world, &thing_6).await?;
                            let kw = part_7;
                            let arg = part_8;
                            if !!arg.is_none() {
                                continue;
                            }
                            all_4.push(
                                op(
                                    world,
                                    Op::Mod,
                                    &text("%s=%r"),
                                    &Val::tuple([kw.clone(), arg.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_4
                    }),
                )
                .await?]),
            )
            .await?;
        op(
            world,
            Op::Mod,
            &text("%s(%s)"),
            &Val::tuple([
                world
                    .get(
                        &call(world, "builtins:type", Args::new([this.clone()])).await?,
                        "__name__",
                    )
                    .await?,
                args_str.clone(),
            ]),
        )
        .await
    })
}

/// `argparse:Namespace.__init__`
fn namespace_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        let mut each_1 = Each::of(world, &kwargs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            call(
                world,
                "builtins:setattr",
                Args::new([
                    this.clone(),
                    name.clone(),
                    item(world, &kwargs, &name).await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:Namespace.__eq__`
fn namespace_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if !(world
            .is_instance(&other, &world.look_up("argparse:Namespace").await?)
            .await?)
        {
            return Ok(world.name("builtins:NotImplemented")?);
        }
        Ok(Val::Bool(
            equal(
                world,
                &call(world, "builtins:vars", Args::new([this.clone()])).await?,
                &call(world, "builtins:vars", Args::new([other.clone()])).await?,
            )
            .await?,
        ))
    })
}

/// `argparse:Namespace.__contains__`
fn namespace_contains(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        Ok(Val::Bool(
            contains(world, &world.get(&this, "__dict__").await?, &key).await?,
        ))
    })
}

/// `argparse:_ActionsContainer.__init__`
fn actions_container_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let description = locals.take("description");
        let prefix_chars = locals.take("prefix_chars");
        let argument_default = locals.take("argument_default");
        let conflict_handler = locals.take("conflict_handler");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_ActionsContainer").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default(),
            )
            .await?;
        world.set(&this, "description", description.clone()).await?;
        world
            .set(&this, "argument_default", argument_default.clone())
            .await?;
        world
            .set(&this, "prefix_chars", prefix_chars.clone())
            .await?;
        world
            .set(&this, "conflict_handler", conflict_handler.clone())
            .await?;
        world
            .set(&this, "_registries", NewDict::default().done())
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    Val::None,
                    world.look_up("argparse:_StoreAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("store"),
                    world.look_up("argparse:_StoreAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("store_const"),
                    world.look_up("argparse:_StoreConstAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("store_true"),
                    world.look_up("argparse:_StoreTrueAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("store_false"),
                    world.look_up("argparse:_StoreFalseAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("append"),
                    world.look_up("argparse:_AppendAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("append_const"),
                    world.look_up("argparse:_AppendConstAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("count"),
                    world.look_up("argparse:_CountAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("help"),
                    world.look_up("argparse:_HelpAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("version"),
                    world.look_up("argparse:_VersionAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("parsers"),
                    world.look_up("argparse:_SubParsersAction").await?,
                ]),
            )
            .await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("action"),
                    text("extend"),
                    world.look_up("argparse:_ExtendAction").await?,
                ]),
            )
            .await?;
        world.call(&this, "_get_handler", Args::default()).await?;
        world.set(&this, "_actions", list(vec![])).await?;
        world
            .set(&this, "_option_string_actions", NewDict::default().done())
            .await?;
        world.set(&this, "_action_groups", list(vec![])).await?;
        world
            .set(&this, "_mutually_exclusive_groups", list(vec![]))
            .await?;
        world
            .set(&this, "_defaults", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_negative_number_matcher",
                call(world, "re:compile", Args::new([text("-\\.?\\d")])).await?,
            )
            .await?;
        world
            .set(&this, "_has_negative_number_optionals", list(vec![]))
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer.register`
fn actions_container_register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let registry_name = locals.take("registry_name");
        let value = locals.take("value");
        let object = locals.take("object");
        let registry = world
            .call(
                &world.get(&this, "_registries").await?,
                "setdefault",
                Args::new([registry_name.clone(), NewDict::default().done()]),
            )
            .await?;
        put_item(world, &registry, &value, object.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._registry_get`
fn actions_container_registry_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let registry_name = locals.take("registry_name");
        let value = locals.take("value");
        let default = locals.take("default");
        world
            .call(
                &item(
                    world,
                    &world.get(&this, "_registries").await?,
                    &registry_name,
                )
                .await?,
                "get",
                Args::new([value.clone(), default.clone()]),
            )
            .await
    })
}

/// `argparse:_ActionsContainer.set_defaults`
fn actions_container_set_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &world.get(&this, "_defaults").await?,
                "update",
                Args::new([kwargs.clone()]),
            )
            .await?;
        let mut each_1 = Each::of(world, &world.get(&this, "_actions").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let action = thing_2;
            if contains(world, &kwargs, &world.get(&action, "dest").await?).await? {
                world
                    .set(
                        &action,
                        "default",
                        item(world, &kwargs, &world.get(&action, "dest").await?).await?,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer.get_default`
fn actions_container_get_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let dest = locals.take("dest");
        let mut each_1 = Each::of(world, &world.get(&this, "_actions").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let action = thing_2;
            if (equal(world, &world.get(&action, "dest").await?, &dest).await?)
                && (!world.get(&action, "default").await?.is_none())
            {
                return world.get(&action, "default").await;
            }
        }
        world
            .call(
                &world.get(&this, "_defaults").await?,
                "get",
                Args::new([dest.clone(), Val::None]),
            )
            .await
    })
}

/// `argparse:_ActionsContainer.add_argument`
fn actions_container_add_argument(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let mut kwargs = locals.take("kwargs");
        let chars = world.get(&this, "prefix_chars").await?;
        if !world.is_true(&args_).await?
            || ((equal(
                world,
                &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
                && (!contains(
                    world,
                    &chars,
                    &item(
                        world,
                        &item(world, &args_, &Val::Int(0)).await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?))
        {
            if world.is_true(&args_).await? && (contains(world, &kwargs, &text("dest")).await?) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([text(
                            "dest supplied twice for positional argument, did you mean metavar?",
                        )]),
                    )
                    .await?,
                )
                .await);
            }
            kwargs = world
                .call(
                    &this,
                    "_get_positional_kwargs",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
        } else {
            kwargs = world
                .call(
                    &this,
                    "_get_optional_kwargs",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
        }
        if !contains(world, &kwargs, &text("default")).await? {
            let dest = item(world, &kwargs, &text("dest")).await?;
            if contains(world, &world.get(&this, "_defaults").await?, &dest).await? {
                put_item(
                    world,
                    &kwargs,
                    &text("default"),
                    item(world, &world.get(&this, "_defaults").await?, &dest).await?,
                )
                .await?;
            } else if !world.get(&this, "argument_default").await?.is_none() {
                put_item(
                    world,
                    &kwargs,
                    &text("default"),
                    world.get(&this, "argument_default").await?,
                )
                .await?;
            }
        }
        let action_name = world
            .call(&kwargs, "get", Args::new([text("action")]))
            .await?;
        let action_class = world
            .call(&this, "_pop_action_class", Args::new([kwargs.clone()]))
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([action_class.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown action ");
                        shown_1 += &shown(world, &action_class, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let action = world
            .call(
                &action_class,
                "__call__",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await?;
        if !(world
            .is_true(&world.get(&action, "option_strings").await?)
            .await?)
            && (equal(world, &world.get(&action, "nargs").await?, &Val::Int(0)).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("action ");
                        shown_2 += &shown(world, &action_name, 'r', "").await?;
                        shown_2.push_str(" is not valid for positional arguments");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let type_func = world
            .call(
                &this,
                "_registry_get",
                Args::new([
                    text("type"),
                    world.get(&action, "type").await?,
                    world.get(&action, "type").await?,
                ]),
            )
            .await?;
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([type_func.clone()])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &type_func, 'r', "").await?;
                        shown_3.push_str(" is not callable");
                        Val::from(shown_3)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if is_same(&type_func, &world.look_up("argparse:FileType").await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4 += &shown(world, &type_func, 'r', "").await?;
                        shown_4
                            .push_str(" is a FileType class object, instance of it must be passed");
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([this.clone(), text("_get_validation_formatter")]),
                )
                .await?,
            )
            .await?
        {
            let formatter = world
                .call(&this, "_get_validation_formatter", Args::default())
                .await?;
            let mut done_5 = block(async {
                world
                    .call(
                        &formatter,
                        "_format_args",
                        Args::new([action.clone(), Val::None]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:TypeError")?).await? {
                    done_5 = block(async {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([text("length of metavar tuple does not match nargs")]),
                            )
                            .await?,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(&this, "_check_help", Args::new([action.clone()]))
            .await?;
        world
            .call(&this, "_add_action", Args::new([action.clone()]))
            .await
    })
}

/// `argparse:_ActionsContainer.add_argument_group`
fn actions_container_add_argument_group(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let group = call(
            world,
            "argparse:_ArgumentGroup",
            Args::new([this.clone()])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        world
            .call(
                &world.get(&this, "_action_groups").await?,
                "append",
                Args::new([group.clone()]),
            )
            .await?;
        Ok(group.clone())
    })
}

/// `argparse:_ActionsContainer.add_mutually_exclusive_group`
fn actions_container_add_mutually_exclusive_group(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        let group = call(
            world,
            "argparse:_MutuallyExclusiveGroup",
            Args::new([this.clone()]).all_named(&kwargs, world).await?,
        )
        .await?;
        world
            .call(
                &world.get(&this, "_mutually_exclusive_groups").await?,
                "append",
                Args::new([group.clone()]),
            )
            .await?;
        Ok(group.clone())
    })
}

/// `argparse:_ActionsContainer._add_action`
fn actions_container_add_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        world
            .call(&this, "_check_conflict", Args::new([action.clone()]))
            .await?;
        world
            .call(
                &world.get(&this, "_actions").await?,
                "append",
                Args::new([action.clone()]),
            )
            .await?;
        world.set(&action, "container", this.clone()).await?;
        let mut option_string = Val::None;
        let mut each_1 = Each::of(world, &world.get(&action, "option_strings").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            option_string = thing_2;
            let new_3 = action.clone();
            put_item(
                world,
                &world.get(&this, "_option_string_actions").await?,
                &option_string,
                new_3,
            )
            .await?;
        }
        let mut each_4 = Each::of(world, &world.get(&action, "option_strings").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            option_string = thing_5;
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_negative_number_matcher").await?,
                            "match",
                            Args::new([option_string.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                if !(world
                    .is_true(&world.get(&this, "_has_negative_number_optionals").await?)
                    .await?)
                {
                    world
                        .call(
                            &world.get(&this, "_has_negative_number_optionals").await?,
                            "append",
                            Args::new([Val::Bool(true)]),
                        )
                        .await?;
                }
            }
        }
        Ok(action.clone())
    })
}

/// `argparse:_ActionsContainer._remove_action`
fn actions_container_remove_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        world
            .call(
                &world.get(&this, "_actions").await?,
                "remove",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._add_container_actions`
fn actions_container_add_container_actions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let container = locals.take("container");
        let title_group_map = NewDict::default().done();
        let mut group = Val::None;
        let mut msg = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "_action_groups").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            group = thing_2;
            if contains(world, &title_group_map, &world.get(&group, "title").await?).await? {
                msg = {
                    let mut shown_3 = String::new();
                    shown_3.push_str("cannot merge actions - two groups are named ");
                    shown_3 += &shown(world, &world.get(&group, "title").await?, 'r', "").await?;
                    Val::from(shown_3)
                };
                return Err(raised(
                    world,
                    &call(world, "builtins:ValueError", Args::new([msg.clone()])).await?,
                )
                .await);
            }
            let new_4 = group.clone();
            put_item(
                world,
                &title_group_map,
                &world.get(&group, "title").await?,
                new_4,
            )
            .await?;
        }
        let group_map = NewDict::default().done();
        let mut action = Val::None;
        let mut each_5 = Each::of(world, &world.get(&container, "_action_groups").await?).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            group = thing_6;
            if !contains(world, &title_group_map, &world.get(&group, "title").await?).await? {
                let new_7 = world
                    .call(
                        &this,
                        "add_argument_group",
                        Args::default()
                            .with("title", world.get(&group, "title").await?)
                            .with("description", world.get(&group, "description").await?)
                            .with(
                                "conflict_handler",
                                world.get(&group, "conflict_handler").await?,
                            ),
                    )
                    .await?;
                put_item(
                    world,
                    &title_group_map,
                    &world.get(&group, "title").await?,
                    new_7,
                )
                .await?;
            }
            let mut each_8 = Each::of(world, &world.get(&group, "_group_actions").await?).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                action = thing_9;
                put_item(
                    world,
                    &group_map,
                    &action,
                    item(world, &title_group_map, &world.get(&group, "title").await?).await?,
                )
                .await?;
            }
        }
        let mut cont = Val::None;
        let mut each_10 = Each::of(
            world,
            &world.get(&container, "_mutually_exclusive_groups").await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            group = thing_11;
            if is_same(&world.get(&group, "_container").await?, &container) {
                cont = this.clone();
            } else {
                cont = item(
                    world,
                    &title_group_map,
                    &world.get(&group, "_container.title").await?,
                )
                .await?;
            }
            let mutex_group = world
                .call(
                    &cont,
                    "add_mutually_exclusive_group",
                    Args::default().with("required", world.get(&group, "required").await?),
                )
                .await?;
            let mut each_12 = Each::of(world, &world.get(&group, "_group_actions").await?).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                action = thing_13;
                put_item(world, &group_map, &action, mutex_group.clone()).await?;
            }
        }
        let mut each_14 = Each::of(world, &world.get(&container, "_actions").await?).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            action = thing_15;
            world
                .call(
                    &world
                        .call(&group_map, "get", Args::new([action.clone(), this.clone()]))
                        .await?,
                    "_add_action",
                    Args::new([action.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._get_positional_kwargs`
fn actions_container_get_positional_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let kwargs = locals.take("kwargs");
        if contains(world, &kwargs, &text("required")).await? {
            let msg = text("'required' is an invalid argument for positionals");
            return Err(raised(
                world,
                &call(world, "builtins:TypeError", Args::new([msg.clone()])).await?,
            )
            .await);
        }
        let nargs = world
            .call(&kwargs, "get", Args::new([text("nargs")]))
            .await?;
        if equal(world, &nargs, &Val::Int(0)).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("nargs for positionals must be != 0")]),
                )
                .await?,
            )
            .await);
        }
        if !contains(
            world,
            &list(vec![
                world.look_up("argparse:OPTIONAL").await?,
                world.look_up("argparse:ZERO_OR_MORE").await?,
                world.look_up("argparse:REMAINDER").await?,
                world.look_up("argparse:SUPPRESS").await?,
            ]),
            &nargs,
        )
        .await?
        {
            put_item(world, &kwargs, &text("required"), Val::Bool(true)).await?;
        }
        call(
            world,
            "builtins:dict",
            Args::new([kwargs.clone()])
                .with("dest", dest.clone())
                .with("option_strings", list(vec![])),
        )
        .await
    })
}

/// `argparse:_ActionsContainer._get_optional_kwargs`
fn actions_container_get_optional_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let option_strings = list(vec![]);
        let long_option_strings = list(vec![]);
        let mut option_string = Val::None;
        let mut each_1 = Each::of(world, &args_).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            option_string = thing_2;
            if !(contains(
                world,
                &world.get(&this, "prefix_chars").await?,
                &item(world, &option_string, &Val::Int(0)).await?,
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("invalid option string ");
                            shown_3 += &shown(world, &option_string, 'r', "").await?;
                            shown_3.push_str(": must start with a character ");
                            shown_3 +=
                                &shown(world, &world.get(&this, "prefix_chars").await?, 'r', "")
                                    .await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(
                    &option_strings,
                    "append",
                    Args::new([option_string.clone()]),
                )
                .await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([option_string.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (contains(
                    world,
                    &world.get(&this, "prefix_chars").await?,
                    &item(world, &option_string, &Val::Int(1)).await?,
                )
                .await?)
            {
                world
                    .call(
                        &long_option_strings,
                        "append",
                        Args::new([option_string.clone()]),
                    )
                    .await?;
            }
        }
        let mut dest = world
            .call(&kwargs, "pop", Args::new([text("dest"), Val::None]))
            .await?;
        if dest.is_none() {
            let mut dest_option_string = Val::None;
            if world.is_true(&long_option_strings).await? {
                dest_option_string = item(world, &long_option_strings, &Val::Int(0)).await?;
            } else {
                dest_option_string = item(world, &option_strings, &Val::Int(0)).await?;
            }
            dest = world
                .call(
                    &dest_option_string,
                    "lstrip",
                    Args::new([world.get(&this, "prefix_chars").await?]),
                )
                .await?;
            if !world.is_true(&dest).await? {
                let msg = {
                    let mut shown_4 = String::new();
                    shown_4.push_str("dest= is required for options like ");
                    shown_4 += &shown(world, &option_string, 'r', "").await?;
                    Val::from(shown_4)
                };
                return Err(raised(
                    world,
                    &call(world, "builtins:TypeError", Args::new([msg.clone()])).await?,
                )
                .await);
            }
            dest = world
                .call(&dest, "replace", Args::new([text("-"), text("_")]))
                .await?;
        }
        call(
            world,
            "builtins:dict",
            Args::new([kwargs.clone()])
                .with("dest", dest.clone())
                .with("option_strings", option_strings.clone()),
        )
        .await
    })
}

/// `argparse:_ActionsContainer._pop_action_class`
fn actions_container_pop_action_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        let default = locals.take("default");
        let action = world
            .call(&kwargs, "pop", Args::new([text("action"), default.clone()]))
            .await?;
        world
            .call(
                &this,
                "_registry_get",
                Args::new([text("action"), action.clone(), action.clone()]),
            )
            .await
    })
}

/// `argparse:_ActionsContainer._get_handler`
fn actions_container_get_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handler_func_name = op(
            world,
            Op::Mod,
            &text("_handle_conflict_%s"),
            &world.get(&this, "conflict_handler").await?,
        )
        .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), handler_func_name.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:AttributeError")?).await? {
                done_1 = block(async {
                    let msg = {
                        let mut shown_3 = String::new();
                        shown_3.push_str("invalid conflict_resolution value: ");
                        shown_3 +=
                            &shown(world, &world.get(&this, "conflict_handler").await?, 'r', "")
                                .await?;
                        Val::from(shown_3)
                    };
                    return Err(raised(
                        world,
                        &call(world, "builtins:ValueError", Args::new([msg.clone()])).await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._check_conflict`
fn actions_container_check_conflict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let confl_optionals = list(vec![]);
        let mut confl_optional = Val::None;
        let mut each_1 = Each::of(world, &world.get(&action, "option_strings").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let option_string = thing_2;
            if contains(
                world,
                &world.get(&this, "_option_string_actions").await?,
                &option_string,
            )
            .await?
            {
                confl_optional = item(
                    world,
                    &world.get(&this, "_option_string_actions").await?,
                    &option_string,
                )
                .await?;
                world
                    .call(
                        &confl_optionals,
                        "append",
                        Args::new([Val::tuple([option_string.clone(), confl_optional.clone()])]),
                    )
                    .await?;
            }
        }
        if world.is_true(&confl_optionals).await? {
            let conflict_handler = world.call(&this, "_get_handler", Args::default()).await?;
            world
                .call(
                    &conflict_handler,
                    "__call__",
                    Args::new([action.clone(), confl_optionals.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._handle_conflict_error`
fn actions_container_handle_conflict_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let conflicting_actions = locals.take("conflicting_actions");
        let message = call(
            world,
            "argparse:ngettext",
            Args::new([
                text("conflicting option string: %s"),
                text("conflicting option strings: %s"),
                call(
                    world,
                    "builtins:len",
                    Args::new([conflicting_actions.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let conflict_string = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &conflicting_actions).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let option_string = part_4;
                        let _action_2 = part_5;
                        all_1.push(option_string.clone());
                    }
                    all_1
                })]),
            )
            .await?;
        return Err(raised(
            world,
            &call(
                world,
                "argparse:ArgumentError",
                Args::new([
                    action.clone(),
                    op(world, Op::Mod, &message, &conflict_string).await?,
                ]),
            )
            .await?,
        )
        .await);
    })
}

/// `argparse:_ActionsContainer._handle_conflict_resolve`
fn actions_container_handle_conflict_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut action = locals.take("action");
        let conflicting_actions = locals.take("conflicting_actions");
        let mut each_1 = Each::of(world, &conflicting_actions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let option_string = part_3;
            action = part_4;
            world
                .call(
                    &world.get(&action, "option_strings").await?,
                    "remove",
                    Args::new([option_string.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_option_string_actions").await?,
                    "pop",
                    Args::new([option_string.clone(), Val::None]),
                )
                .await?;
            if !(world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?)
            {
                world
                    .call(
                        &world.get(&action, "container").await?,
                        "_remove_action",
                        Args::new([action.clone()]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `argparse:_ActionsContainer._check_help`
fn actions_container_check_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        if world.is_true(&world.get(&action, "help").await?).await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([this.clone(), text("_get_validation_formatter")]),
                    )
                    .await?,
                )
                .await?
        {
            let formatter = world
                .call(&this, "_get_validation_formatter", Args::default())
                .await?;
            let mut done_1 = block(async {
                world
                    .call(&formatter, "_expand_help", Args::new([action.clone()]))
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
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:KeyError")?,
                    ]),
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([text("badly formed help string")]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `argparse:_ArgumentGroup.__init__`
fn argument_group_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let container = locals.take("container");
        let title = locals.take("title");
        let description = locals.take("description");
        let kwargs = locals.take("kwargs");
        if contains(world, &kwargs, &text("prefix_chars")).await? {
            let warnings = world.look_up("warnings").await?;
            let depr_msg = text(
                "The use of the undocumented 'prefix_chars' parameter in ArgumentParser.add_argument_group() is deprecated.",
            );
            world
                .call(
                    &warnings,
                    "warn",
                    Args::new([depr_msg.clone(), world.name("builtins:DeprecationWarning")?])
                        .with("stacklevel", Val::Int(3)),
                )
                .await?;
        }
        let update = world.get(&kwargs, "setdefault").await?;
        world
            .call(
                &update,
                "__call__",
                Args::new([
                    text("conflict_handler"),
                    world.get(&container, "conflict_handler").await?,
                ]),
            )
            .await?;
        world
            .call(
                &update,
                "__call__",
                Args::new([
                    text("prefix_chars"),
                    world.get(&container, "prefix_chars").await?,
                ]),
            )
            .await?;
        world
            .call(
                &update,
                "__call__",
                Args::new([
                    text("argument_default"),
                    world.get(&container, "argument_default").await?,
                ]),
            )
            .await?;
        let super_init = world
            .get(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_ArgumentGroup").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
            )
            .await?;
        world
            .call(
                &super_init,
                "__call__",
                Args::default()
                    .with("description", description.clone())
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        world.set(&this, "title", title.clone()).await?;
        world.set(&this, "_group_actions", list(vec![])).await?;
        world
            .set(
                &this,
                "_registries",
                world.get(&container, "_registries").await?,
            )
            .await?;
        world
            .set(&this, "_actions", world.get(&container, "_actions").await?)
            .await?;
        world
            .set(
                &this,
                "_option_string_actions",
                world.get(&container, "_option_string_actions").await?,
            )
            .await?;
        world
            .set(
                &this,
                "_defaults",
                world.get(&container, "_defaults").await?,
            )
            .await?;
        world
            .set(
                &this,
                "_has_negative_number_optionals",
                world
                    .get(&container, "_has_negative_number_optionals")
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_mutually_exclusive_groups",
                world.get(&container, "_mutually_exclusive_groups").await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_ArgumentGroup._add_action`
fn argument_group_add_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut action = locals.take("action");
        action = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_ArgumentGroup").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "_add_action",
                Args::new([action.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_group_actions").await?,
                "append",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(action.clone())
    })
}

/// `argparse:_ArgumentGroup._remove_action`
fn argument_group_remove_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_ArgumentGroup").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "_remove_action",
                Args::new([action.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_group_actions").await?,
                "remove",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_ArgumentGroup.add_argument_group`
fn argument_group_add_argument_group(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text("argument groups cannot be nested")]),
            )
            .await?,
        )
        .await);
    })
}

/// `argparse:_MutuallyExclusiveGroup.__init__`
fn mutually_exclusive_group_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let container = locals.take("container");
        let required = locals.take("required");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:_MutuallyExclusiveGroup").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([container.clone()]),
            )
            .await?;
        world.set(&this, "required", required.clone()).await?;
        world.set(&this, "_container", container.clone()).await?;
        Ok(Val::None)
    })
}

/// `argparse:_MutuallyExclusiveGroup._add_action`
fn mutually_exclusive_group_add_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut action = locals.take("action");
        if world
            .is_true(&world.get(&action, "required").await?)
            .await?
        {
            let msg = text("mutually exclusive arguments must be optional");
            return Err(raised(
                world,
                &call(world, "builtins:ValueError", Args::new([msg.clone()])).await?,
            )
            .await);
        }
        action = world
            .call(
                &world.get(&this, "_container").await?,
                "_add_action",
                Args::new([action.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_group_actions").await?,
                "append",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(action.clone())
    })
}

/// `argparse:_MutuallyExclusiveGroup._remove_action`
fn mutually_exclusive_group_remove_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        world
            .call(
                &world.get(&this, "_container").await?,
                "_remove_action",
                Args::new([action.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_group_actions").await?,
                "remove",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:_MutuallyExclusiveGroup.add_mutually_exclusive_group`
fn mutually_exclusive_group_add_mutually_exclusive_group(
    locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:ValueError",
                Args::new([text("mutually exclusive groups cannot be nested")]),
            )
            .await?,
        )
        .await);
    })
}

/// `argparse:_prog_name`
fn prog_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prog = locals.take("prog");
        if !prog.is_none() {
            return Ok(prog.clone());
        }
        let arg0 = item(world, &world.look_up("sys:argv").await?, &Val::Int(0)).await?;
        let mut modspec = Val::None;
        let mut done_1 = block(async {
            modspec = world
                .get(
                    &item(
                        world,
                        &world.look_up("sys:modules").await?,
                        &text("__main__"),
                    )
                    .await?,
                    "__spec__",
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
                    world.name("builtins:KeyError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    modspec = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if modspec.is_none() {
            return call(world, "posixpath:basename", Args::new([arg0.clone()])).await;
        }
        let py = call(
            world,
            "posixpath:basename",
            Args::new([world.look_up("sys:executable").await?]),
        )
        .await?;
        if !equal(
            world,
            &world.get(&modspec, "name").await?,
            &text("__main__"),
        )
        .await?
        {
            let modname = world
                .call(
                    &world.get(&modspec, "name").await?,
                    "removesuffix",
                    Args::new([text(".__main__")]),
                )
                .await?;
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &py, ' ', "").await?;
                shown_3.push_str(" -m ");
                shown_3 += &shown(world, &modname, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &py, ' ', "").await?;
            shown_4.push_str(" ");
            shown_4 += &shown(world, &arg0, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `argparse:ArgumentParser.__init__`
fn argument_parser_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prog = locals.take("prog");
        let usage = locals.take("usage");
        let description = locals.take("description");
        let epilog = locals.take("epilog");
        let parents = locals.take("parents");
        let formatter_class = locals.take("formatter_class");
        let prefix_chars = locals.take("prefix_chars");
        let fromfile_prefix_chars = locals.take("fromfile_prefix_chars");
        let argument_default = locals.take("argument_default");
        let conflict_handler = locals.take("conflict_handler");
        let add_help = locals.take("add_help");
        let allow_abbrev = locals.take("allow_abbrev");
        let exit_on_error = locals.take("exit_on_error");
        let suggest_on_error = locals.take("suggest_on_error");
        let color = locals.take("color");
        let superinit = world
            .get(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.look_up("argparse:ArgumentParser").await?,
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
            )
            .await?;
        world
            .call(
                &superinit,
                "__call__",
                Args::default()
                    .with("description", description.clone())
                    .with("prefix_chars", prefix_chars.clone())
                    .with("argument_default", argument_default.clone())
                    .with("conflict_handler", conflict_handler.clone()),
            )
            .await?;
        world
            .set(
                &this,
                "prog",
                call(world, "argparse:_prog_name", Args::new([prog.clone()])).await?,
            )
            .await?;
        world.set(&this, "usage", usage.clone()).await?;
        world.set(&this, "epilog", epilog.clone()).await?;
        world
            .set(&this, "formatter_class", formatter_class.clone())
            .await?;
        world
            .set(
                &this,
                "fromfile_prefix_chars",
                fromfile_prefix_chars.clone(),
            )
            .await?;
        world.set(&this, "add_help", add_help.clone()).await?;
        world
            .set(&this, "allow_abbrev", allow_abbrev.clone())
            .await?;
        world
            .set(&this, "exit_on_error", exit_on_error.clone())
            .await?;
        world
            .set(&this, "suggest_on_error", suggest_on_error.clone())
            .await?;
        world.set(&this, "color", color.clone()).await?;
        world.set(&this, "_cached_formatter", Val::None).await?;
        let add_group = world.get(&this, "add_argument_group").await?;
        world
            .set(
                &this,
                "_positionals",
                world
                    .call(
                        &add_group,
                        "__call__",
                        Args::new([call(
                            world,
                            "argparse:_",
                            Args::new([text("positional arguments")]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_optionals",
                world
                    .call(
                        &add_group,
                        "__call__",
                        Args::new([call(world, "argparse:_", Args::new([text("options")])).await?]),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "_subparsers", Val::None).await?;
        world
            .call(
                &this,
                "register",
                Args::new([
                    text("type"),
                    Val::None,
                    world.look_up("argparse:_identity").await?,
                ]),
            )
            .await?;
        let default_prefix = if contains(world, &prefix_chars, &text("-")).await? {
            text("-")
        } else {
            item(world, &prefix_chars, &Val::Int(0)).await?
        };
        if world.is_true(&world.get(&this, "add_help").await?).await? {
            world
                .call(
                    &this,
                    "add_argument",
                    Args::new([
                        op(world, Op::Add, &default_prefix, &text("h")).await?,
                        op(
                            world,
                            Op::Add,
                            &op(world, Op::Mul, &default_prefix, &Val::Int(2)).await?,
                            &text("help"),
                        )
                        .await?,
                    ])
                    .with("action", text("help"))
                    .with("default", world.look_up("argparse:SUPPRESS").await?)
                    .with(
                        "help",
                        call(
                            world,
                            "argparse:_",
                            Args::new([text("show this help message and exit")]),
                        )
                        .await?,
                    ),
                )
                .await?;
        }
        let mut each_1 = Each::of(world, &parents).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let parent = thing_2;
            if !(world
                .is_instance(&parent, &world.look_up("argparse:ArgumentParser").await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([text("parents must be a list of ArgumentParser")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(&this, "_add_container_actions", Args::new([parent.clone()]))
                .await?;
            let defaults = world.get(&parent, "_defaults").await?;
            world
                .call(
                    &world.get(&this, "_defaults").await?,
                    "update",
                    Args::new([defaults.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser._get_kwargs`
fn argument_parser_get_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let names = list(vec![
            text("prog"),
            text("usage"),
            text("description"),
            text("formatter_class"),
            text("conflict_handler"),
            text("add_help"),
        ]);
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &names).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let name = thing_3;
                all_1.push(Val::tuple([
                    name.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), name.clone()]),
                    )
                    .await?,
                ]));
            }
            all_1
        }))
    })
}

/// `argparse:ArgumentParser.add_subparsers`
fn argument_parser_add_subparsers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        if !world.get(&this, "_subparsers").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("cannot have multiple subparser arguments")]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &kwargs,
                "setdefault",
                Args::new([
                    text("parser_class"),
                    call(world, "builtins:type", Args::new([this.clone()])).await?,
                ]),
            )
            .await?;
        if (contains(world, &kwargs, &text("title")).await?)
            || (contains(world, &kwargs, &text("description")).await?)
        {
            let title = world
                .call(
                    &kwargs,
                    "pop",
                    Args::new([
                        text("title"),
                        call(world, "argparse:_", Args::new([text("subcommands")])).await?,
                    ]),
                )
                .await?;
            let description = world
                .call(&kwargs, "pop", Args::new([text("description"), Val::None]))
                .await?;
            world
                .set(
                    &this,
                    "_subparsers",
                    world
                        .call(
                            &this,
                            "add_argument_group",
                            Args::new([title.clone(), description.clone()]),
                        )
                        .await?,
                )
                .await?;
        } else {
            world
                .set(
                    &this,
                    "_subparsers",
                    world.get(&this, "_positionals").await?,
                )
                .await?;
        }
        if world
            .call(&kwargs, "get", Args::new([text("prog")]))
            .await?
            .is_none()
        {
            let formatter = world
                .call(
                    &this,
                    "formatter_class",
                    Args::default().with("prog", world.get(&this, "prog").await?),
                )
                .await?;
            world
                .call(&formatter, "_set_color", Args::new([Val::Bool(false)]))
                .await?;
            let positionals = world
                .call(&this, "_get_positional_actions", Args::default())
                .await?;
            let groups = world.get(&this, "_mutually_exclusive_groups").await?;
            world
                .call(
                    &formatter,
                    "add_usage",
                    Args::new([Val::None, positionals.clone(), groups.clone(), text("")]),
                )
                .await?;
            put_item(
                world,
                &kwargs,
                &text("prog"),
                world
                    .call(
                        &world
                            .call(&formatter, "format_help", Args::default())
                            .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        }
        let parsers_class = world
            .call(
                &this,
                "_pop_action_class",
                Args::new([kwargs.clone(), text("parsers")]),
            )
            .await?;
        let action = world
            .call(
                &parsers_class,
                "__call__",
                Args::default()
                    .with("option_strings", list(vec![]))
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        world
            .set(&action, "_color", world.get(&this, "color").await?)
            .await?;
        world
            .call(&this, "_check_help", Args::new([action.clone()]))
            .await?;
        world
            .call(
                &world.get(&this, "_subparsers").await?,
                "_add_action",
                Args::new([action.clone()]),
            )
            .await?;
        Ok(action.clone())
    })
}

/// `argparse:ArgumentParser._add_action`
fn argument_parser_add_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        if world
            .is_true(&world.get(&action, "option_strings").await?)
            .await?
        {
            world
                .call(
                    &world.get(&this, "_optionals").await?,
                    "_add_action",
                    Args::new([action.clone()]),
                )
                .await?;
        } else {
            world
                .call(
                    &world.get(&this, "_positionals").await?,
                    "_add_action",
                    Args::new([action.clone()]),
                )
                .await?;
        }
        Ok(action.clone())
    })
}

/// `argparse:ArgumentParser._get_optional_actions`
fn argument_parser_get_optional_actions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "_actions").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let action = thing_3;
                if !(world
                    .is_true(&world.get(&action, "option_strings").await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(action.clone());
            }
            all_1
        }))
    })
}

/// `argparse:ArgumentParser._get_positional_actions`
fn argument_parser_get_positional_actions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&this, "_actions").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let action = thing_3;
                if !(!(world
                    .is_true(&world.get(&action, "option_strings").await?)
                    .await?))
                {
                    continue;
                }
                all_1.push(action.clone());
            }
            all_1
        }))
    })
}

/// `argparse:ArgumentParser.parse_args`
fn argument_parser_parse_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut args_ = locals.take("args");
        let namespace = locals.take("namespace");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "parse_known_args",
                    Args::new([args_.clone(), namespace.clone()]),
                )
                .await?,
        )
        .await?;
        args_ = part_1;
        let argv = part_2;
        if world.is_true(&argv).await? {
            let msg = op(
                world,
                Op::Mod,
                &call(
                    world,
                    "argparse:_",
                    Args::new([text("unrecognized arguments: %s")]),
                )
                .await?,
                &world
                    .call(&text(" "), "join", Args::new([argv.clone()]))
                    .await?,
            )
            .await?;
            if world
                .is_true(&world.get(&this, "exit_on_error").await?)
                .await?
            {
                world.call(&this, "error", Args::new([msg.clone()])).await?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "argparse:ArgumentError",
                        Args::new([Val::None, msg.clone()]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(args_.clone())
    })
}

/// `argparse:ArgumentParser.parse_known_args`
fn argument_parser_parse_known_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let namespace = locals.take("namespace");
        world
            .call(
                &this,
                "_parse_known_args2",
                Args::new([args_.clone(), namespace.clone()]).with("intermixed", Val::Bool(false)),
            )
            .await
    })
}

/// `argparse:ArgumentParser._parse_known_args2`
fn argument_parser_parse_known_args2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut args_ = locals.take("args");
        let mut namespace = locals.take("namespace");
        let intermixed = locals.take("intermixed");
        if args_.is_none() {
            args_ = item(
                world,
                &world.look_up("sys:argv").await?,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?;
        } else {
            args_ = call(world, "builtins:list", Args::new([args_.clone()])).await?;
        }
        if namespace.is_none() {
            namespace = call(world, "argparse:Namespace", Args::default()).await?;
        }
        let mut each_1 = Each::of(world, &world.get(&this, "_actions").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let action = thing_2;
            if !is_same(
                &world.get(&action, "dest").await?,
                &world.look_up("argparse:SUPPRESS").await?,
            ) {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([namespace.clone(), world.get(&action, "dest").await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    if !is_same(
                        &world.get(&action, "default").await?,
                        &world.look_up("argparse:SUPPRESS").await?,
                    ) {
                        call(
                            world,
                            "builtins:setattr",
                            Args::new([
                                namespace.clone(),
                                world.get(&action, "dest").await?,
                                world.get(&action, "default").await?,
                            ]),
                        )
                        .await?;
                    }
                }
            }
        }
        let mut each_3 = Each::of(world, &world.get(&this, "_defaults").await?).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let dest = thing_4;
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([namespace.clone(), dest.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        namespace.clone(),
                        dest.clone(),
                        item(world, &world.get(&this, "_defaults").await?, &dest).await?,
                    ]),
                )
                .await?;
            }
        }
        if world
            .is_true(&world.get(&this, "exit_on_error").await?)
            .await?
        {
            let mut done_5 = block(async {
                let [part_6, part_7] = unpack(
                    world,
                    &world
                        .call(
                            &this,
                            "_parse_known_args",
                            Args::new([args_.clone(), namespace.clone(), intermixed.clone()]),
                        )
                        .await?,
                )
                .await?;
                namespace = part_6;
                args_ = part_7;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_8) = &done_5 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &world.look_up("argparse:ArgumentError").await?,
                )
                .await?
                {
                    let err = Val::from(error_8.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &this,
                                "error",
                                Args::new([
                                    call(world, "builtins:str", Args::new([err.clone()])).await?
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            let [part_9, part_10] = unpack(
                world,
                &world
                    .call(
                        &this,
                        "_parse_known_args",
                        Args::new([args_.clone(), namespace.clone(), intermixed.clone()]),
                    )
                    .await?,
            )
            .await?;
            namespace = part_9;
            args_ = part_10;
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([
                        namespace.clone(),
                        world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                    ]),
                )
                .await?,
            )
            .await?
        {
            world
                .call(
                    &args_,
                    "extend",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            namespace.clone(),
                            world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            call(
                world,
                "builtins:delattr",
                Args::new([
                    namespace.clone(),
                    world.look_up("argparse:_UNRECOGNIZED_ARGS_ATTR").await?,
                ]),
            )
            .await?;
        }
        Ok(Val::tuple([namespace.clone(), args_.clone()]))
    })
}

/// `argparse:ArgumentParser._parse_known_args`
fn argument_parser_parse_known_args_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let arg_strings = locals.shared("arg_strings");
        let namespace = locals.shared("namespace");
        let intermixed = locals.take("intermixed");
        if !world
            .get(&this.get(), "fromfile_prefix_chars")
            .await?
            .is_none()
        {
            arg_strings.set(
                world
                    .call(
                        &this.get(),
                        "_read_args_from_files",
                        Args::new([arg_strings.get()]),
                    )
                    .await?,
            );
        }
        let action_conflicts = Shared::of(NewDict::default().done());
        let mut i = Val::None;
        let mut mutex_action = Val::None;
        let mut conflicts = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.get(&this.get(), "_mutually_exclusive_groups").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mutex_group = thing_2;
            let group_actions = world.get(&mutex_group, "_group_actions").await?;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([world.get(&mutex_group, "_group_actions").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                i = part_5;
                mutex_action = part_6;
                conflicts = world
                    .call(
                        &action_conflicts.get(),
                        "setdefault",
                        Args::new([mutex_action.clone(), list(vec![])]),
                    )
                    .await?;
                world
                    .call(
                        &conflicts,
                        "extend",
                        Args::new([item(
                            world,
                            &group_actions,
                            &slice(world, Val::None, i.clone(), Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?;
                world
                    .call(
                        &conflicts,
                        "extend",
                        Args::new([item(
                            world,
                            &group_actions,
                            &slice(
                                world,
                                op(world, Op::Add, &i, &Val::Int(1)).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        let option_string_indices = Shared::of(NewDict::default().done());
        let arg_string_pattern_parts = list(vec![]);
        let arg_strings_iter = call(world, "builtins:iter", Args::new([arg_strings.get()])).await?;
        let mut option_tuples = Val::None;
        let mut pattern = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([arg_strings_iter.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            i = part_9;
            let mut arg_string = part_10;
            if equal(world, &arg_string, &text("--")).await? {
                world
                    .call(&arg_string_pattern_parts, "append", Args::new([text("-")]))
                    .await?;
                let mut each_11 = Each::of(world, &arg_strings_iter).await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    arg_string = thing_12;
                    world
                        .call(&arg_string_pattern_parts, "append", Args::new([text("A")]))
                        .await?;
                }
            } else {
                option_tuples = world
                    .call(
                        &this.get(),
                        "_parse_optional",
                        Args::new([arg_string.clone()]),
                    )
                    .await?;
                if option_tuples.is_none() {
                    pattern = text("A");
                } else {
                    let new_13 = option_tuples.clone();
                    put_item(world, &option_string_indices.get(), &i, new_13).await?;
                    pattern = text("O");
                }
                world
                    .call(
                        &arg_string_pattern_parts,
                        "append",
                        Args::new([pattern.clone()]),
                    )
                    .await?;
            }
        }
        let arg_strings_pattern = Shared::of(
            world
                .call(
                    &text(""),
                    "join",
                    Args::new([arg_string_pattern_parts.clone()]),
                )
                .await?,
        );
        let seen_actions = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let seen_non_default_actions =
            Shared::of(call(world, "builtins:set", Args::default()).await?);
        let warned = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let take_action = Shared::of(world.closure(
            "argparse:ArgumentParser._parse_known_args.<locals>.take_action",
            &[],
            argument_parser_parse_known_args_take_action,
            vec![
                Param {
                    name: "action",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "argument_strings",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "option_string",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[
                ("action_conflicts", &action_conflicts),
                ("namespace", &namespace),
                ("seen_actions", &seen_actions),
                ("seen_non_default_actions", &seen_non_default_actions),
                ("self", &this),
            ],
        ));
        let extras = Shared::of(Val::None);
        let extras_pattern = Shared::of(Val::None);
        let consume_optional = world.closure(
            "argparse:ArgumentParser._parse_known_args.<locals>.consume_optional",
            &[],
            argument_parser_parse_known_args_consume_optional,
            vec![Param {
                name: "start_index",
                kind: "",
                default: None,
            }],
            &[
                ("arg_strings", &arg_strings),
                ("arg_strings_pattern", &arg_strings_pattern),
                ("extras", &extras),
                ("extras_pattern", &extras_pattern),
                ("option_string_indices", &option_string_indices),
                ("self", &this),
                ("take_action", &take_action),
                ("warned", &warned),
            ],
        );
        let positionals = Shared::of(
            world
                .call(&this.get(), "_get_positional_actions", Args::default())
                .await?,
        );
        let consume_positionals = world.closure(
            "argparse:ArgumentParser._parse_known_args.<locals>.consume_positionals",
            &[],
            argument_parser_parse_known_args_consume_positionals,
            vec![Param {
                name: "start_index",
                kind: "",
                default: None,
            }],
            &[
                ("arg_strings", &arg_strings),
                ("arg_strings_pattern", &arg_strings_pattern),
                ("positionals", &positionals),
                ("self", &this),
                ("take_action", &take_action),
                ("warned", &warned),
            ],
        );
        extras.set(list(vec![]));
        extras_pattern.set(list(vec![]));
        let mut start_index = Val::Int(0);
        let mut max_option_string_index = Val::None;
        if world.is_true(&option_string_indices.get()).await? {
            max_option_string_index = call(
                world,
                "builtins:max",
                Args::new([option_string_indices.get()]),
            )
            .await?;
        } else {
            max_option_string_index = Val::Int(-1);
        }
        let mut positionals_end_index = Val::None;
        let mut strings = Val::None;
        while ordered(
            world,
            &start_index,
            &max_option_string_index,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            let mut next_option_string_index = start_index.clone();
            while ordered(
                world,
                &next_option_string_index,
                &max_option_string_index,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                if contains(
                    world,
                    &option_string_indices.get(),
                    &next_option_string_index,
                )
                .await?
                {
                    break;
                }
                next_option_string_index =
                    change(world, Op::Add, &next_option_string_index, &Val::Int(1)).await?;
            }
            if !world.is_true(&intermixed).await?
                && (!equal(world, &start_index, &next_option_string_index).await?)
            {
                positionals_end_index = world
                    .call(
                        &consume_positionals,
                        "__call__",
                        Args::new([start_index.clone()]),
                    )
                    .await?;
                if ordered(
                    world,
                    &positionals_end_index,
                    &start_index,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    start_index = positionals_end_index.clone();
                    continue;
                } else {
                    start_index = positionals_end_index.clone();
                }
            }
            if !contains(world, &option_string_indices.get(), &start_index).await? {
                strings = item(
                    world,
                    &arg_strings.get(),
                    &slice(
                        world,
                        start_index.clone(),
                        next_option_string_index.clone(),
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                world
                    .call(&extras.get(), "extend", Args::new([strings.clone()]))
                    .await?;
                world
                    .call(
                        &extras_pattern.get(),
                        "extend",
                        Args::new([item(
                            world,
                            &arg_strings_pattern.get(),
                            &slice(
                                world,
                                start_index.clone(),
                                next_option_string_index.clone(),
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
                start_index = next_option_string_index.clone();
            }
            start_index = world
                .call(
                    &consume_optional,
                    "__call__",
                    Args::new([start_index.clone()]),
                )
                .await?;
        }
        if !world.is_true(&intermixed).await? {
            let stop_index = world
                .call(
                    &consume_positionals,
                    "__call__",
                    Args::new([start_index.clone()]),
                )
                .await?;
            world
                .call(
                    &extras.get(),
                    "extend",
                    Args::new([item(
                        world,
                        &arg_strings.get(),
                        &slice(world, stop_index.clone(), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
        } else {
            world
                .call(
                    &extras.get(),
                    "extend",
                    Args::new([item(
                        world,
                        &arg_strings.get(),
                        &slice(world, start_index.clone(), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &extras_pattern.get(),
                    "extend",
                    Args::new([item(
                        world,
                        &arg_strings_pattern.get(),
                        &slice(world, start_index.clone(), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            extras_pattern.set(
                world
                    .call(&text(""), "join", Args::new([extras_pattern.get()]))
                    .await?,
            );
            if !(equal(
                world,
                &call(world, "builtins:len", Args::new([extras_pattern.get()])).await?,
                &call(world, "builtins:len", Args::new([extras.get()])).await?,
            )
            .await?)
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            arg_strings.set(list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:zip",
                        Args::new([extras.get(), extras_pattern.get()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let [part_17, part_18] = unpack(world, &thing_16).await?;
                    let s = part_17;
                    let c_2 = part_18;
                    if !(!equal(world, &c_2, &text("O")).await?) {
                        continue;
                    }
                    all_14.push(s.clone());
                }
                all_14
            }));
            arg_strings_pattern.set(
                world
                    .call(
                        &extras_pattern.get(),
                        "replace",
                        Args::new([text("O"), text("")]),
                    )
                    .await?,
            );
            let mut stop_index = world
                .call(&consume_positionals, "__call__", Args::new([Val::Int(0)]))
                .await?;
            let mut each_19 = Each::of(
                world,
                &call(
                    world,
                    "builtins:enumerate",
                    Args::new([extras_pattern.get()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let [part_21, part_22] = unpack(world, &thing_20).await?;
                i = part_21;
                let c = part_22;
                if !world.is_true(&stop_index).await? {
                    break;
                }
                if !equal(world, &c, &text("O")).await? {
                    stop_index = change(world, Op::Sub, &stop_index, &Val::Int(1)).await?;
                    let new_23 = Val::None;
                    put_item(world, &extras.get(), &i, new_23).await?;
                }
            }
            extras.set(list({
                let mut all_24 = Vec::new();
                let mut each_25 = Each::of(world, &extras.get()).await?;
                while let Some(thing_26) = each_25.next(world).await? {
                    let s = thing_26;
                    if !!s.is_none() {
                        continue;
                    }
                    all_24.push(s.clone());
                }
                all_24
            }));
        }
        let required_actions = list(vec![]);
        let mut action = Val::None;
        let mut each_27 = Each::of(world, &world.get(&this.get(), "_actions").await?).await?;
        while let Some(thing_28) = each_27.next(world).await? {
            action = thing_28;
            if !contains(world, &seen_actions.get(), &action).await? {
                if world
                    .is_true(&world.get(&action, "required").await?)
                    .await?
                {
                    world
                        .call(
                            &required_actions,
                            "append",
                            Args::new([call(
                                world,
                                "argparse:_get_action_name",
                                Args::new([action.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                } else if (!world.get(&action, "default").await?.is_none())
                    && world
                        .is_instance(
                            &world.get(&action, "default").await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "builtins:hasattr",
                                Args::new([namespace.get(), world.get(&action, "dest").await?]),
                            )
                            .await?,
                        )
                        .await?
                    && (is_same(
                        &world.get(&action, "default").await?,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([namespace.get(), world.get(&action, "dest").await?]),
                        )
                        .await?,
                    ))
                {
                    call(
                        world,
                        "builtins:setattr",
                        Args::new([
                            namespace.get(),
                            world.get(&action, "dest").await?,
                            world
                                .call(
                                    &this.get(),
                                    "_get_value",
                                    Args::new([
                                        action.clone(),
                                        world.get(&action, "default").await?,
                                    ]),
                                )
                                .await?,
                        ]),
                    )
                    .await?;
                }
            }
        }
        if world.is_true(&required_actions).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentError",
                    Args::new([
                        Val::None,
                        op(
                            world,
                            Op::Mod,
                            &call(
                                world,
                                "argparse:_",
                                Args::new([text("the following arguments are required: %s")]),
                            )
                            .await?,
                            &world
                                .call(&text(", "), "join", Args::new([required_actions.clone()]))
                                .await?,
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut names = Val::None;
        let mut msg = Val::None;
        let mut each_29 = Each::of(
            world,
            &world.get(&this.get(), "_mutually_exclusive_groups").await?,
        )
        .await?;
        while let Some(thing_30) = each_29.next(world).await? {
            let group = thing_30;
            if world.is_true(&world.get(&group, "required").await?).await? {
                let mut each_31 =
                    Each::of(world, &world.get(&group, "_group_actions").await?).await?;
                let is_ended_37 = 'whole_33: {
                    while let Some(thing_32) = each_31.next(world).await? {
                        action = thing_32;
                        if contains(world, &seen_non_default_actions.get(), &action).await? {
                            break 'whole_33 false;
                        }
                    }
                    true
                };
                if is_ended_37 {
                    names = list({
                        let mut all_34 = Vec::new();
                        let mut each_35 =
                            Each::of(world, &world.get(&group, "_group_actions").await?).await?;
                        while let Some(thing_36) = each_35.next(world).await? {
                            let action_2 = thing_36;
                            if !(!is_same(
                                &world.get(&action_2, "help").await?,
                                &world.look_up("argparse:SUPPRESS").await?,
                            )) {
                                continue;
                            }
                            all_34.push(
                                call(
                                    world,
                                    "argparse:_get_action_name",
                                    Args::new([action_2.clone()]),
                                )
                                .await?,
                            );
                        }
                        all_34
                    });
                    msg = call(
                        world,
                        "argparse:_",
                        Args::new([text("one of the arguments %s is required")]),
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([
                                Val::None,
                                op(
                                    world,
                                    Op::Mod,
                                    &msg,
                                    &world
                                        .call(&text(" "), "join", Args::new([names.clone()]))
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        Ok(Val::tuple([namespace.get(), extras.get()]))
    })
}

/// `argparse:ArgumentParser._parse_known_args.<locals>.take_action`
fn argument_parser_parse_known_args_take_action(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let argument_strings = locals.take("argument_strings");
        let option_string = locals.take("option_string");
        let action_conflicts = locals.shared("action_conflicts");
        let namespace = locals.shared("namespace");
        let seen_actions = locals.shared("seen_actions");
        let seen_non_default_actions = locals.shared("seen_non_default_actions");
        let this = locals.shared("self");
        world
            .call(&seen_actions.get(), "add", Args::new([action.clone()]))
            .await?;
        let argument_values = world
            .call(
                &this.get(),
                "_get_values",
                Args::new([action.clone(), argument_strings.clone()]),
            )
            .await?;
        if world
            .is_true(&world.get(&action, "option_strings").await?)
            .await?
            || world.is_true(&argument_strings).await?
        {
            world
                .call(
                    &seen_non_default_actions.get(),
                    "add",
                    Args::new([action.clone()]),
                )
                .await?;
            let mut msg = Val::None;
            let mut action_name = Val::None;
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &action_conflicts.get(),
                        "get",
                        Args::new([action.clone(), list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let conflict_action = thing_2;
                if contains(world, &seen_non_default_actions.get(), &conflict_action).await? {
                    msg = call(
                        world,
                        "argparse:_",
                        Args::new([text("not allowed with argument %s")]),
                    )
                    .await?;
                    action_name = call(
                        world,
                        "argparse:_get_action_name",
                        Args::new([conflict_action.clone()]),
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([
                                action.clone(),
                                op(world, Op::Mod, &msg, &action_name).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
        }
        if !is_same(&argument_values, &world.look_up("argparse:SUPPRESS").await?) {
            world
                .call(
                    &action,
                    "__call__",
                    Args::new([
                        this.get(),
                        namespace.get(),
                        argument_values.clone(),
                        option_string.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser._parse_known_args.<locals>.consume_optional`
fn argument_parser_parse_known_args_consume_optional(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let start_index = locals.take("start_index");
        let arg_strings = locals.shared("arg_strings");
        let arg_strings_pattern = locals.shared("arg_strings_pattern");
        let extras = locals.shared("extras");
        let extras_pattern = locals.shared("extras_pattern");
        let option_string_indices = locals.shared("option_string_indices");
        let this = locals.shared("self");
        let take_action = locals.shared("take_action");
        let warned = locals.shared("warned");
        let option_tuples = item(world, &option_string_indices.get(), &start_index).await?;
        let mut args_ = Val::None;
        let mut msg = Val::None;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([option_tuples.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let options = world
                .call(
                    &text(", "),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &option_tuples).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
                            let _action_2 = part_4;
                            let option_string_2 = part_5;
                            let _sep_2 = part_6;
                            let _explicit_arg_2 = part_7;
                            all_1.push(option_string_2.clone());
                        }
                        all_1
                    })]),
                )
                .await?;
            args_ = {
                let new_8 = NewDict::default();
                new_8.put(
                    text("option"),
                    item(world, &arg_strings.get(), &start_index).await?,
                );
                new_8.put(text("matches"), options.clone());
                new_8.done()
            };
            msg = call(
                world,
                "argparse:_",
                Args::new([text("ambiguous option: %(option)s could match %(matches)s")]),
            )
            .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentError",
                    Args::new([Val::None, op(world, Op::Mod, &msg, &args_).await?]),
                )
                .await?,
            )
            .await);
        }
        let [part_9, part_10, part_11, part_12] =
            unpack(world, &item(world, &option_tuples, &Val::Int(0)).await?).await?;
        let mut action = part_9;
        let mut option_string = part_10;
        let mut sep = part_11;
        let mut explicit_arg = part_12;
        let match_argument = world.get(&this.get(), "_match_argument").await?;
        let action_tuples = list(vec![]);
        let mut arg_count = Val::None;
        let mut chars = Val::None;
        let mut char = Val::None;
        let mut optionals_map = Val::None;
        let mut stop = Val::None;
        let mut start = Val::None;
        let mut selected_patterns = Val::None;
        loop {
            if action.is_none() {
                world
                    .call(
                        &extras.get(),
                        "append",
                        Args::new([item(world, &arg_strings.get(), &start_index).await?]),
                    )
                    .await?;
                world
                    .call(&extras_pattern.get(), "append", Args::new([text("O")]))
                    .await?;
                return op(world, Op::Add, &start_index, &Val::Int(1)).await;
            }
            if !explicit_arg.is_none() {
                arg_count = world
                    .call(
                        &match_argument,
                        "__call__",
                        Args::new([action.clone(), text("A")]),
                    )
                    .await?;
                chars = world.get(&this.get(), "prefix_chars").await?;
                if (equal(world, &arg_count, &Val::Int(0)).await?)
                    && (!contains(
                        world,
                        &chars,
                        &item(world, &option_string, &Val::Int(1)).await?,
                    )
                    .await?)
                    && (!equal(world, &explicit_arg, &text("")).await?)
                {
                    if world.is_true(&sep).await?
                        || (contains(
                            world,
                            &chars,
                            &item(world, &explicit_arg, &Val::Int(0)).await?,
                        )
                        .await?)
                    {
                        msg = call(
                            world,
                            "argparse:_",
                            Args::new([text("ignored explicit argument %r")]),
                        )
                        .await?;
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "argparse:ArgumentError",
                                Args::new([
                                    action.clone(),
                                    op(world, Op::Mod, &msg, &explicit_arg).await?,
                                ]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    world
                        .call(
                            &action_tuples,
                            "append",
                            Args::new([Val::tuple([
                                action.clone(),
                                list(vec![]),
                                option_string.clone(),
                            ])]),
                        )
                        .await?;
                    char = item(world, &option_string, &Val::Int(0)).await?;
                    option_string = op(
                        world,
                        Op::Add,
                        &char,
                        &item(world, &explicit_arg, &Val::Int(0)).await?,
                    )
                    .await?;
                    optionals_map = world.get(&this.get(), "_option_string_actions").await?;
                    if contains(world, &optionals_map, &option_string).await? {
                        action = item(world, &optionals_map, &option_string).await?;
                        explicit_arg = item(
                            world,
                            &explicit_arg,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?;
                        if !world.is_true(&explicit_arg).await? {
                            let value_13 = Val::None;
                            sep = value_13.clone();
                            explicit_arg = value_13.clone();
                        } else if equal(
                            world,
                            &item(world, &explicit_arg, &Val::Int(0)).await?,
                            &text("="),
                        )
                        .await?
                        {
                            sep = text("=");
                            explicit_arg = item(
                                world,
                                &explicit_arg,
                                &slice(world, Val::Int(1), Val::None, Val::None).await?,
                            )
                            .await?;
                        } else {
                            sep = text("");
                        }
                    } else {
                        world
                            .call(
                                &extras.get(),
                                "append",
                                Args::new([op(world, Op::Add, &char, &explicit_arg).await?]),
                            )
                            .await?;
                        world
                            .call(&extras_pattern.get(), "append", Args::new([text("O")]))
                            .await?;
                        stop = op(world, Op::Add, &start_index, &Val::Int(1)).await?;
                        break;
                    }
                } else if equal(world, &arg_count, &Val::Int(1)).await? {
                    stop = op(world, Op::Add, &start_index, &Val::Int(1)).await?;
                    args_ = list(vec![explicit_arg.clone()]);
                    world
                        .call(
                            &action_tuples,
                            "append",
                            Args::new([Val::tuple([
                                action.clone(),
                                args_.clone(),
                                option_string.clone(),
                            ])]),
                        )
                        .await?;
                    break;
                } else {
                    msg = call(
                        world,
                        "argparse:_",
                        Args::new([text("ignored explicit argument %r")]),
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([
                                action.clone(),
                                op(world, Op::Mod, &msg, &explicit_arg).await?,
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            } else {
                start = op(world, Op::Add, &start_index, &Val::Int(1)).await?;
                selected_patterns = item(
                    world,
                    &arg_strings_pattern.get(),
                    &slice(world, start.clone(), Val::None, Val::None).await?,
                )
                .await?;
                arg_count = world
                    .call(
                        &match_argument,
                        "__call__",
                        Args::new([action.clone(), selected_patterns.clone()]),
                    )
                    .await?;
                stop = op(world, Op::Add, &start, &arg_count).await?;
                args_ = item(
                    world,
                    &arg_strings.get(),
                    &slice(world, start.clone(), stop.clone(), Val::None).await?,
                )
                .await?;
                world
                    .call(
                        &action_tuples,
                        "append",
                        Args::new([Val::tuple([
                            action.clone(),
                            args_.clone(),
                            option_string.clone(),
                        ])]),
                    )
                    .await?;
                break;
            }
        }
        if !world.is_true(&action_tuples).await? {
            return Err(raised(
                world,
                &call(world, "builtins:AssertionError", Args::default()).await?,
            )
            .await);
        }
        let mut each_14 = Each::of(world, &action_tuples).await?;
        while let Some(thing_15) = each_14.next(world).await? {
            let [part_16, part_17, part_18] = unpack(world, &thing_15).await?;
            action = part_16;
            args_ = part_17;
            option_string = part_18;
            if world
                .is_true(&world.get(&action, "deprecated").await?)
                .await?
                && (!contains(world, &warned.get(), &option_string).await?)
            {
                world
                    .call(
                        &this.get(),
                        "_warning",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &call(
                                world,
                                "argparse:_",
                                Args::new([text("option '%(option)s' is deprecated")]),
                            )
                            .await?,
                            &{
                                let new_19 = NewDict::default();
                                new_19.put(text("option"), option_string.clone());
                                new_19.done()
                            },
                        )
                        .await?]),
                    )
                    .await?;
                world
                    .call(&warned.get(), "add", Args::new([option_string.clone()]))
                    .await?;
            }
            world
                .call(
                    &take_action.get(),
                    "__call__",
                    Args::new([action.clone(), args_.clone(), option_string.clone()]),
                )
                .await?;
        }
        Ok(stop.clone())
    })
}

/// `argparse:ArgumentParser._parse_known_args.<locals>.consume_positionals`
fn argument_parser_parse_known_args_consume_positionals(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut start_index = locals.take("start_index");
        let arg_strings = locals.shared("arg_strings");
        let arg_strings_pattern = locals.shared("arg_strings_pattern");
        let positionals = locals.shared("positionals");
        let this = locals.shared("self");
        let take_action = locals.shared("take_action");
        let warned = locals.shared("warned");
        let match_partial = world.get(&this.get(), "_match_arguments_partial").await?;
        let selected_pattern = item(
            world,
            &arg_strings_pattern.get(),
            &slice(world, start_index.clone(), Val::None, Val::None).await?,
        )
        .await?;
        let arg_counts = world
            .call(
                &match_partial,
                "__call__",
                Args::new([positionals.get(), selected_pattern.clone()]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:zip",
                Args::new([positionals.get(), arg_counts.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let action = part_3;
            let arg_count = part_4;
            let args_ = item(
                world,
                &arg_strings.get(),
                &slice(
                    world,
                    start_index.clone(),
                    op(world, Op::Add, &start_index, &arg_count).await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            if equal(
                world,
                &world.get(&action, "nargs").await?,
                &world.look_up("argparse:PARSER").await?,
            )
            .await?
            {
                if equal(
                    world,
                    &item(world, &arg_strings_pattern.get(), &start_index).await?,
                    &text("-"),
                )
                .await?
                {
                    if !(equal(
                        world,
                        &item(world, &args_, &Val::Int(0)).await?,
                        &text("--"),
                    )
                    .await?)
                    {
                        return Err(raised(
                            world,
                            &call(world, "builtins:AssertionError", Args::default()).await?,
                        )
                        .await);
                    }
                    world
                        .call(&args_, "remove", Args::new([text("--")]))
                        .await?;
                }
            } else if !equal(
                world,
                &world.get(&action, "nargs").await?,
                &world.look_up("argparse:REMAINDER").await?,
            )
            .await?
            {
                if ordered(
                    world,
                    &world
                        .call(
                            &arg_strings_pattern.get(),
                            "find",
                            Args::new([
                                text("-"),
                                start_index.clone(),
                                op(world, Op::Add, &start_index, &arg_count).await?,
                            ]),
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    world
                        .call(&args_, "remove", Args::new([text("--")]))
                        .await?;
                }
            }
            start_index = change(world, Op::Add, &start_index, &arg_count).await?;
            if world.is_true(&args_).await?
                && world
                    .is_true(&world.get(&action, "deprecated").await?)
                    .await?
                && (!contains(world, &warned.get(), &world.get(&action, "dest").await?).await?)
            {
                world
                    .call(
                        &this.get(),
                        "_warning",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &call(
                                world,
                                "argparse:_",
                                Args::new([text("argument '%(argument_name)s' is deprecated")]),
                            )
                            .await?,
                            &{
                                let new_5 = NewDict::default();
                                new_5.put(text("argument_name"), world.get(&action, "dest").await?);
                                new_5.done()
                            },
                        )
                        .await?]),
                    )
                    .await?;
                world
                    .call(
                        &warned.get(),
                        "add",
                        Args::new([world.get(&action, "dest").await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &take_action.get(),
                    "__call__",
                    Args::new([action.clone(), args_.clone()]),
                )
                .await?;
        }
        let new_6 = item(
            world,
            &positionals.get(),
            &slice(
                world,
                call(world, "builtins:len", Args::new([arg_counts.clone()])).await?,
                Val::None,
                Val::None,
            )
            .await?,
        )
        .await?;
        put_item(
            world,
            &positionals.get(),
            &slice(world, Val::None, Val::None, Val::None).await?,
            new_6,
        )
        .await?;
        Ok(start_index.clone())
    })
}

/// `argparse:ArgumentParser._read_args_from_files`
fn argument_parser_read_args_from_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut arg_strings = locals.take("arg_strings");
        let new_arg_strings = list(vec![]);
        let mut args_file = Val::None;
        let mut arg_line = Val::None;
        let mut arg = Val::None;
        let mut err = Val::None;
        let mut each_1 = Each::of(world, &arg_strings).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let arg_string = thing_2;
            if !world.is_true(&arg_string).await?
                || (!contains(
                    world,
                    &world.get(&this, "fromfile_prefix_chars").await?,
                    &item(world, &arg_string, &Val::Int(0)).await?,
                )
                .await?)
            {
                world
                    .call(&new_arg_strings, "append", Args::new([arg_string.clone()]))
                    .await?;
            } else {
                let mut done_3 = block(async {
                    let scope_4 = call(
                        world,
                        "builtins:open",
                        Args::new([item(
                            world,
                            &arg_string,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?])
                        .with(
                            "encoding",
                            call(world, "sys:getfilesystemencoding", Args::default()).await?,
                        )
                        .with(
                            "errors",
                            call(world, "sys:getfilesystemencodeerrors", Args::default()).await?,
                        ),
                    )
                    .await?;
                    let entered_6 = enter(world, &scope_4).await?;
                    let done_5 = block(async {
                        args_file = entered_6;
                        arg_strings = list(vec![]);
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.call(&args_file, "read", Args::default()).await?,
                                    "splitlines",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            arg_line = thing_8;
                            let mut each_9 = Each::of(
                                world,
                                &world
                                    .call(
                                        &this,
                                        "convert_arg_line_to_args",
                                        Args::new([arg_line.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                arg = thing_10;
                                world
                                    .call(&arg_strings, "append", Args::new([arg.clone()]))
                                    .await?;
                            }
                        }
                        arg_strings = world
                            .call(
                                &this,
                                "_read_args_from_files",
                                Args::new([arg_strings.clone()]),
                            )
                            .await?;
                        world
                            .call(&new_arg_strings, "extend", Args::new([arg_strings.clone()]))
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_4, done_5).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_11) = &done_3 {
                    let error_11 = error_11.clone();
                    if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                        err = Val::from(error_11.clone());
                        done_3 = block(async {
                            return Err(raised(
                                world,
                                &call(
                                    world,
                                    "argparse:ArgumentError",
                                    Args::new([
                                        Val::None,
                                        call(world, "builtins:str", Args::new([err.clone()]))
                                            .await?,
                                    ]),
                                )
                                .await?,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(new_arg_strings.clone())
    })
}

/// `argparse:ArgumentParser.convert_arg_line_to_args`
fn argument_parser_convert_arg_line_to_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let arg_line = locals.take("arg_line");
        Ok(list(vec![arg_line.clone()]))
    })
}

/// `argparse:ArgumentParser._match_argument`
fn argument_parser_match_argument(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let arg_strings_pattern = locals.take("arg_strings_pattern");
        let nargs_pattern = world
            .call(&this, "_get_nargs_pattern", Args::new([action.clone()]))
            .await?;
        let match_ = call(
            world,
            "re:match",
            Args::new([nargs_pattern.clone(), arg_strings_pattern.clone()]),
        )
        .await?;
        if match_.is_none() {
            let nargs_errors = {
                let new_1 = NewDict::default();
                new_1.put(
                    Val::None,
                    call(
                        world,
                        "argparse:_",
                        Args::new([text("expected one argument")]),
                    )
                    .await?,
                );
                new_1.put(
                    world.look_up("argparse:OPTIONAL").await?,
                    call(
                        world,
                        "argparse:_",
                        Args::new([text("expected at most one argument")]),
                    )
                    .await?,
                );
                new_1.put(
                    world.look_up("argparse:ONE_OR_MORE").await?,
                    call(
                        world,
                        "argparse:_",
                        Args::new([text("expected at least one argument")]),
                    )
                    .await?,
                );
                new_1.done()
            };
            let mut msg = world
                .call(
                    &nargs_errors,
                    "get",
                    Args::new([world.get(&action, "nargs").await?]),
                )
                .await?;
            if msg.is_none() {
                msg = op(
                    world,
                    Op::Mod,
                    &call(
                        world,
                        "argparse:ngettext",
                        Args::new([
                            text("expected %s argument"),
                            text("expected %s arguments"),
                            world.get(&action, "nargs").await?,
                        ]),
                    )
                    .await?,
                    &world.get(&action, "nargs").await?,
                )
                .await?;
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentError",
                    Args::new([action.clone(), msg.clone()]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "builtins:len",
            Args::new([world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?]),
        )
        .await
    })
}

/// `argparse:ArgumentParser._match_arguments_partial`
fn argument_parser_match_arguments_partial(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let actions = locals.take("actions");
        let arg_strings_pattern = locals.take("arg_strings_pattern");
        let mut result = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    call(world, "builtins:len", Args::new([actions.clone()])).await?,
                    Val::Int(0),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let i = thing_2;
            let actions_slice = item(
                world,
                &actions,
                &slice(world, Val::None, i.clone(), Val::None).await?,
            )
            .await?;
            let pattern = world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &actions_slice).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let action = thing_5;
                            all_3.push(
                                world
                                    .call(&this, "_get_nargs_pattern", Args::new([action.clone()]))
                                    .await?,
                            );
                        }
                        all_3
                    })]),
                )
                .await?;
            let match_ = call(
                world,
                "re:match",
                Args::new([pattern.clone(), arg_strings_pattern.clone()]),
            )
            .await?;
            if !match_.is_none() {
                result = list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world.call(&match_, "groups", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let string = thing_8;
                        all_6.push(call(world, "builtins:len", Args::new([string.clone()])).await?);
                    }
                    all_6
                });
                if (ordered(
                    world,
                    &world.call(&match_, "end", Args::default()).await?,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([arg_strings_pattern.clone()]),
                    )
                    .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (equal(
                        world,
                        &item(
                            world,
                            &arg_strings_pattern,
                            &world.call(&match_, "end", Args::default()).await?,
                        )
                        .await?,
                        &text("O"),
                    )
                    .await?)
                {
                    while world.is_true(&result).await?
                        && !(world
                            .is_true(&item(world, &result, &Val::Int(-1)).await?)
                            .await?)
                    {
                        remove_item(world, &result, &Val::Int(-1)).await?;
                    }
                }
                return Ok(result.clone());
            }
        }
        Ok(list(vec![]))
    })
}

/// `argparse:ArgumentParser._parse_optional`
fn argument_parser_parse_optional(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let arg_string = locals.take("arg_string");
        if !world.is_true(&arg_string).await? {
            return Ok(Val::None);
        }
        if !(contains(
            world,
            &world.get(&this, "prefix_chars").await?,
            &item(world, &arg_string, &Val::Int(0)).await?,
        )
        .await?)
        {
            return Ok(Val::None);
        }
        let mut action = Val::None;
        if contains(
            world,
            &world.get(&this, "_option_string_actions").await?,
            &arg_string,
        )
        .await?
        {
            action = item(
                world,
                &world.get(&this, "_option_string_actions").await?,
                &arg_string,
            )
            .await?;
            return Ok(list(vec![Val::tuple([
                action.clone(),
                arg_string.clone(),
                Val::None,
                Val::None,
            ])]));
        }
        if equal(
            world,
            &call(world, "builtins:len", Args::new([arg_string.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(&arg_string, "partition", Args::new([text("=")]))
                .await?,
        )
        .await?;
        let option_string = part_1;
        let sep = part_2;
        let explicit_arg = part_3;
        if world.is_true(&sep).await?
            && (contains(
                world,
                &world.get(&this, "_option_string_actions").await?,
                &option_string,
            )
            .await?)
        {
            action = item(
                world,
                &world.get(&this, "_option_string_actions").await?,
                &option_string,
            )
            .await?;
            return Ok(list(vec![Val::tuple([
                action.clone(),
                option_string.clone(),
                sep.clone(),
                explicit_arg.clone(),
            ])]));
        }
        let option_tuples = world
            .call(&this, "_get_option_tuples", Args::new([arg_string.clone()]))
            .await?;
        if world.is_true(&option_tuples).await? {
            return Ok(option_tuples.clone());
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_negative_number_matcher").await?,
                        "match",
                        Args::new([arg_string.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            if !(world
                .is_true(&world.get(&this, "_has_negative_number_optionals").await?)
                .await?)
            {
                return Ok(Val::None);
            }
        }
        if contains(world, &arg_string, &text(" ")).await? {
            return Ok(Val::None);
        }
        Ok(list(vec![Val::tuple([
            Val::None,
            arg_string.clone(),
            Val::None,
            Val::None,
        ])]))
    })
}

/// `argparse:ArgumentParser._get_option_tuples`
fn argument_parser_get_option_tuples(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut option_string = locals.take("option_string");
        let result = list(vec![]);
        let chars = world.get(&this, "prefix_chars").await?;
        if (contains(
            world,
            &chars,
            &item(world, &option_string, &Val::Int(0)).await?,
        )
        .await?)
            && (contains(
                world,
                &chars,
                &item(world, &option_string, &Val::Int(1)).await?,
            )
            .await?)
        {
            if world
                .is_true(&world.get(&this, "allow_abbrev").await?)
                .await?
            {
                let [part_1, part_2, part_3] = unpack(
                    world,
                    &world
                        .call(&option_string, "partition", Args::new([text("=")]))
                        .await?,
                )
                .await?;
                let option_prefix = part_1;
                let mut sep = part_2;
                let mut explicit_arg = part_3;
                if !world.is_true(&sep).await? {
                    let value_4 = Val::None;
                    sep = value_4.clone();
                    explicit_arg = value_4.clone();
                }
                let mut action = Val::None;
                let mut tup = Val::None;
                let mut each_5 =
                    Each::of(world, &world.get(&this, "_option_string_actions").await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    option_string = thing_6;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &option_string,
                                    "startswith",
                                    Args::new([option_prefix.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        action = item(
                            world,
                            &world.get(&this, "_option_string_actions").await?,
                            &option_string,
                        )
                        .await?;
                        tup = Val::tuple([
                            action.clone(),
                            option_string.clone(),
                            sep.clone(),
                            explicit_arg.clone(),
                        ]);
                        world
                            .call(&result, "append", Args::new([tup.clone()]))
                            .await?;
                    }
                }
            }
        } else if (contains(
            world,
            &chars,
            &item(world, &option_string, &Val::Int(0)).await?,
        )
        .await?)
            && (!contains(
                world,
                &chars,
                &item(world, &option_string, &Val::Int(1)).await?,
            )
            .await?)
        {
            let [part_7, part_8, part_9] = unpack(
                world,
                &world
                    .call(&option_string, "partition", Args::new([text("=")]))
                    .await?,
            )
            .await?;
            let option_prefix = part_7;
            let mut sep = part_8;
            let mut explicit_arg = part_9;
            if !world.is_true(&sep).await? {
                let value_10 = Val::None;
                sep = value_10.clone();
                explicit_arg = value_10.clone();
            }
            let short_option_prefix = item(
                world,
                &option_string,
                &slice(world, Val::None, Val::Int(2), Val::None).await?,
            )
            .await?;
            let short_explicit_arg = item(
                world,
                &option_string,
                &slice(world, Val::Int(2), Val::None, Val::None).await?,
            )
            .await?;
            let mut action = Val::None;
            let mut tup = Val::None;
            let mut each_11 =
                Each::of(world, &world.get(&this, "_option_string_actions").await?).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                option_string = thing_12;
                if equal(world, &option_string, &short_option_prefix).await? {
                    action = item(
                        world,
                        &world.get(&this, "_option_string_actions").await?,
                        &option_string,
                    )
                    .await?;
                    tup = Val::tuple([
                        action.clone(),
                        option_string.clone(),
                        text(""),
                        short_explicit_arg.clone(),
                    ]);
                    world
                        .call(&result, "append", Args::new([tup.clone()]))
                        .await?;
                } else if world
                    .is_true(&world.get(&this, "allow_abbrev").await?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &option_string,
                                    "startswith",
                                    Args::new([option_prefix.clone()]),
                                )
                                .await?,
                        )
                        .await?
                {
                    action = item(
                        world,
                        &world.get(&this, "_option_string_actions").await?,
                        &option_string,
                    )
                    .await?;
                    tup = Val::tuple([
                        action.clone(),
                        option_string.clone(),
                        sep.clone(),
                        explicit_arg.clone(),
                    ]);
                    world
                        .call(&result, "append", Args::new([tup.clone()]))
                        .await?;
                }
            }
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentError",
                    Args::new([
                        Val::None,
                        op(
                            world,
                            Op::Mod,
                            &call(
                                world,
                                "argparse:_",
                                Args::new([text("unexpected option string: %s")]),
                            )
                            .await?,
                            &option_string,
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        Ok(result.clone())
    })
}

/// `argparse:ArgumentParser._get_nargs_pattern`
fn argument_parser_get_nargs_pattern(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let action = locals.take("action");
        let nargs = world.get(&action, "nargs").await?;
        let option = world.get(&action, "option_strings").await?;
        let mut nargs_pattern = Val::None;
        if nargs.is_none() {
            nargs_pattern = if world.is_true(&option).await? {
                text("([A])")
            } else {
                text("(-*A-*)")
            };
        } else if equal(world, &nargs, &world.look_up("argparse:OPTIONAL").await?).await? {
            nargs_pattern = if world.is_true(&option).await? {
                text("(A?)")
            } else {
                text("(-*A?-*)")
            };
        } else if equal(
            world,
            &nargs,
            &world.look_up("argparse:ZERO_OR_MORE").await?,
        )
        .await?
        {
            nargs_pattern = if world.is_true(&option).await? {
                text("(A*)")
            } else {
                text("(-*[A-]*)")
            };
        } else if equal(world, &nargs, &world.look_up("argparse:ONE_OR_MORE").await?).await? {
            nargs_pattern = if world.is_true(&option).await? {
                text("(A+)")
            } else {
                text("(-*A[A-]*)")
            };
        } else if equal(world, &nargs, &world.look_up("argparse:REMAINDER").await?).await? {
            nargs_pattern = if world.is_true(&option).await? {
                text("([AO]*)")
            } else {
                text("(.*)")
            };
        } else if equal(world, &nargs, &world.look_up("argparse:PARSER").await?).await? {
            nargs_pattern = if world.is_true(&option).await? {
                text("(A[AO]*)")
            } else {
                text("(-*A[-AO]*)")
            };
        } else if equal(world, &nargs, &world.look_up("argparse:SUPPRESS").await?).await? {
            nargs_pattern = if world.is_true(&option).await? {
                text("()")
            } else {
                text("(-*)")
            };
        } else {
            nargs_pattern = if world.is_true(&option).await? {
                op(world, Op::Mod, &text("([AO]{%d})"), &nargs).await?
            } else {
                op(world, Op::Mod, &text("((?:-*A){%d}-*)"), &nargs).await?
            };
        }
        Ok(nargs_pattern.clone())
    })
}

/// `argparse:ArgumentParser.parse_intermixed_args`
fn argument_parser_parse_intermixed_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut args_ = locals.take("args");
        let namespace = locals.take("namespace");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "parse_known_intermixed_args",
                    Args::new([args_.clone(), namespace.clone()]),
                )
                .await?,
        )
        .await?;
        args_ = part_1;
        let argv = part_2;
        if world.is_true(&argv).await? {
            let msg = op(
                world,
                Op::Mod,
                &call(
                    world,
                    "argparse:_",
                    Args::new([text("unrecognized arguments: %s")]),
                )
                .await?,
                &world
                    .call(&text(" "), "join", Args::new([argv.clone()]))
                    .await?,
            )
            .await?;
            if world
                .is_true(&world.get(&this, "exit_on_error").await?)
                .await?
            {
                world.call(&this, "error", Args::new([msg.clone()])).await?;
            } else {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "argparse:ArgumentError",
                        Args::new([Val::None, msg.clone()]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(args_.clone())
    })
}

/// `argparse:ArgumentParser.parse_known_intermixed_args`
fn argument_parser_parse_known_intermixed_args(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let namespace = locals.take("namespace");
        let positionals = world
            .call(&this, "_get_positional_actions", Args::default())
            .await?;
        let a = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &positionals).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let action = thing_3;
                if !(contains(
                    world,
                    &list(vec![
                        world.look_up("argparse:PARSER").await?,
                        world.look_up("argparse:REMAINDER").await?,
                    ]),
                    &world.get(&action, "nargs").await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(action.clone());
            }
            all_1
        });
        if world.is_true(&a).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("parse_intermixed_args: positional arg with nargs=%s"),
                        &world
                            .get(&item(world, &a, &Val::Int(0)).await?, "nargs")
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .call(
                &this,
                "_parse_known_args2",
                Args::new([args_.clone(), namespace.clone()]).with("intermixed", Val::Bool(true)),
            )
            .await
    })
}

/// `argparse:ArgumentParser._get_values`
fn argument_parser_get_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let arg_strings = locals.take("arg_strings");
        let mut value = Val::None;
        if !world.is_true(&arg_strings).await?
            && (equal(
                world,
                &world.get(&action, "nargs").await?,
                &world.look_up("argparse:OPTIONAL").await?,
            )
            .await?)
        {
            if world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?
            {
                value = world.get(&action, "const").await?;
            } else {
                value = world.get(&action, "default").await?;
            }
            if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
                && (!is_same(&value, &world.look_up("argparse:SUPPRESS").await?))
            {
                value = world
                    .call(
                        &this,
                        "_get_value",
                        Args::new([action.clone(), value.clone()]),
                    )
                    .await?;
            }
        } else if !world.is_true(&arg_strings).await?
            && (equal(
                world,
                &world.get(&action, "nargs").await?,
                &world.look_up("argparse:ZERO_OR_MORE").await?,
            )
            .await?)
            && !(world
                .is_true(&world.get(&action, "option_strings").await?)
                .await?)
        {
            if !world.get(&action, "default").await?.is_none() {
                value = world.get(&action, "default").await?;
            } else {
                value = list(vec![]);
            }
        } else if (equal(
            world,
            &call(world, "builtins:len", Args::new([arg_strings.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && (contains(
                world,
                &list(vec![Val::None, world.look_up("argparse:OPTIONAL").await?]),
                &world.get(&action, "nargs").await?,
            )
            .await?)
        {
            let [part_1] = unpack(world, &arg_strings).await?;
            let arg_string = part_1;
            value = world
                .call(
                    &this,
                    "_get_value",
                    Args::new([action.clone(), arg_string.clone()]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_check_value",
                    Args::new([action.clone(), value.clone()]),
                )
                .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:REMAINDER").await?,
        )
        .await?
        {
            value = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &arg_strings).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let v_2 = thing_4;
                    all_2.push(
                        world
                            .call(
                                &this,
                                "_get_value",
                                Args::new([action.clone(), v_2.clone()]),
                            )
                            .await?,
                    );
                }
                all_2
            });
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:PARSER").await?,
        )
        .await?
        {
            value = list({
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &arg_strings).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let v_2 = thing_7;
                    all_5.push(
                        world
                            .call(
                                &this,
                                "_get_value",
                                Args::new([action.clone(), v_2.clone()]),
                            )
                            .await?,
                    );
                }
                all_5
            });
            world
                .call(
                    &this,
                    "_check_value",
                    Args::new([action.clone(), item(world, &value, &Val::Int(0)).await?]),
                )
                .await?;
        } else if equal(
            world,
            &world.get(&action, "nargs").await?,
            &world.look_up("argparse:SUPPRESS").await?,
        )
        .await?
        {
            value = world.look_up("argparse:SUPPRESS").await?;
        } else {
            value = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &arg_strings).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let v_2 = thing_10;
                    all_8.push(
                        world
                            .call(
                                &this,
                                "_get_value",
                                Args::new([action.clone(), v_2.clone()]),
                            )
                            .await?,
                    );
                }
                all_8
            });
            let mut each_11 = Each::of(world, &value).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let v = thing_12;
                world
                    .call(
                        &this,
                        "_check_value",
                        Args::new([action.clone(), v.clone()]),
                    )
                    .await?;
            }
        }
        Ok(value.clone())
    })
}

/// `argparse:ArgumentParser._get_value`
fn argument_parser_get_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let arg_string = locals.take("arg_string");
        let type_func = world
            .call(
                &this,
                "_registry_get",
                Args::new([
                    text("type"),
                    world.get(&action, "type").await?,
                    world.get(&action, "type").await?,
                ]),
            )
            .await?;
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([type_func.clone()])).await?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &type_func, 'r', "").await?;
                        shown_1.push_str(" is not callable");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut result = Val::None;
        let mut done_2 = block(async {
            result = world
                .call(&type_func, "__call__", Args::new([arg_string.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("argparse:ArgumentTypeError").await?,
            )
            .await?
            {
                let err = Val::from(error_3.clone());
                done_2 = block(async {
                    let msg = call(world, "builtins:str", Args::new([err.clone()])).await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([action.clone(), msg.clone()]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            } else if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    let name = call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world.get(&action, "type").await?,
                            text("__name__"),
                            call(
                                world,
                                "builtins:repr",
                                Args::new([world.get(&action, "type").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    let args_ = {
                        let new_4 = NewDict::default();
                        new_4.put(text("type"), name.clone());
                        new_4.put(text("value"), arg_string.clone());
                        new_4.done()
                    };
                    let msg = call(
                        world,
                        "argparse:_",
                        Args::new([text("invalid %(type)s value: %(value)r")]),
                    )
                    .await?;
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "argparse:ArgumentError",
                            Args::new([action.clone(), op(world, Op::Mod, &msg, &args_).await?]),
                        )
                        .await?,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(result.clone())
    })
}

/// `argparse:ArgumentParser._check_value`
fn argument_parser_check_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let action = locals.take("action");
        let value = locals.take("value");
        let mut choices = world.get(&action, "choices").await?;
        if choices.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&choices, &world.name("builtins:str")?)
            .await?
        {
            choices = call(world, "builtins:iter", Args::new([choices.clone()])).await?;
        }
        if !contains(world, &choices, &value).await? {
            let args_ = {
                let new_1 = NewDict::default();
                new_1.put(
                    text("value"),
                    call(world, "builtins:str", Args::new([value.clone()])).await?,
                );
                new_1.put(
                    text("choices"),
                    world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([list({
                                let mut all_2 = Vec::new();
                                let mut each_3 =
                                    Each::of(world, &world.get(&action, "choices").await?).await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let choice = thing_4;
                                    all_2.push(
                                        call(
                                            world,
                                            "builtins:repr",
                                            Args::new([call(
                                                world,
                                                "builtins:str",
                                                Args::new([choice.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    );
                                }
                                all_2
                            })]),
                        )
                        .await?,
                );
                new_1.done()
            };
            let mut msg = call(
                world,
                "argparse:_",
                Args::new([text("invalid choice: %(value)r (choose from %(choices)s)")]),
            )
            .await?;
            if world
                .is_true(&world.get(&this, "suggest_on_error").await?)
                .await?
                && world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?
            {
                if {
                    let mut found_5 = true;
                    let mut each_7 = Each::of(world, &world.get(&action, "choices").await?).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let choice = thing_8;
                        if !(world
                            .is_instance(&choice, &world.name("builtins:str")?)
                            .await?)
                        {
                            found_5 = false;
                            break 'search_6;
                        }
                    }
                    found_5
                } {
                    let difflib = world.look_up("difflib").await?;
                    let suggestions = world
                        .call(
                            &difflib,
                            "get_close_matches",
                            Args::new([
                                value.clone(),
                                world.get(&action, "choices").await?,
                                Val::Int(1),
                            ]),
                        )
                        .await?;
                    if world.is_true(&suggestions).await? {
                        put_item(
                            world,
                            &args_,
                            &text("closest"),
                            item(world, &suggestions, &Val::Int(0)).await?,
                        )
                        .await?;
                        msg = call(world, "argparse:_", Args::new([text("invalid choice: %(value)r, maybe you meant %(closest)r? (choose from %(choices)s)")])).await?;
                    }
                }
            }
            return Err(raised(
                world,
                &call(
                    world,
                    "argparse:ArgumentError",
                    Args::new([action.clone(), op(world, Op::Mod, &msg, &args_).await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser.format_usage`
fn argument_parser_format_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let formatter = world.call(&this, "_get_formatter", Args::default()).await?;
        world
            .call(
                &formatter,
                "add_usage",
                Args::new([
                    world.get(&this, "usage").await?,
                    world.get(&this, "_actions").await?,
                    world.get(&this, "_mutually_exclusive_groups").await?,
                ]),
            )
            .await?;
        world.call(&formatter, "format_help", Args::default()).await
    })
}

/// `argparse:ArgumentParser.format_help`
fn argument_parser_format_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let formatter = world.call(&this, "_get_formatter", Args::default()).await?;
        world
            .call(
                &formatter,
                "add_usage",
                Args::new([
                    world.get(&this, "usage").await?,
                    world.get(&this, "_actions").await?,
                    world.get(&this, "_mutually_exclusive_groups").await?,
                ]),
            )
            .await?;
        world
            .call(
                &formatter,
                "add_text",
                Args::new([world.get(&this, "description").await?]),
            )
            .await?;
        let mut each_1 = Each::of(world, &world.get(&this, "_action_groups").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let action_group = thing_2;
            world
                .call(
                    &formatter,
                    "start_section",
                    Args::new([world.get(&action_group, "title").await?]),
                )
                .await?;
            world
                .call(
                    &formatter,
                    "add_text",
                    Args::new([world.get(&action_group, "description").await?]),
                )
                .await?;
            world
                .call(
                    &formatter,
                    "add_arguments",
                    Args::new([world.get(&action_group, "_group_actions").await?]),
                )
                .await?;
            world
                .call(&formatter, "end_section", Args::default())
                .await?;
        }
        world
            .call(
                &formatter,
                "add_text",
                Args::new([world.get(&this, "epilog").await?]),
            )
            .await?;
        world.call(&formatter, "format_help", Args::default()).await
    })
}

/// `argparse:ArgumentParser._get_formatter`
fn argument_parser_get_formatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let formatter = world
            .call(
                &this,
                "formatter_class",
                Args::default().with("prog", world.get(&this, "prog").await?),
            )
            .await?;
        world
            .call(
                &formatter,
                "_set_color",
                Args::new([world.get(&this, "color").await?]),
            )
            .await?;
        Ok(formatter.clone())
    })
}

/// `argparse:ArgumentParser._get_validation_formatter`
fn argument_parser_get_validation_formatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "_cached_formatter").await?.is_none() {
            world
                .set(
                    &this,
                    "_cached_formatter",
                    world.call(&this, "_get_formatter", Args::default()).await?,
                )
                .await?;
        }
        world.get(&this, "_cached_formatter").await
    })
}

/// `argparse:ArgumentParser.print_usage`
fn argument_parser_print_usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut file = locals.take("file");
        if file.is_none() {
            file = world.look_up("sys:stdout").await?;
        }
        world
            .call(
                &this,
                "_print_message",
                Args::new([
                    world.call(&this, "format_usage", Args::default()).await?,
                    file.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser.print_help`
fn argument_parser_print_help(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut file = locals.take("file");
        if file.is_none() {
            file = world.look_up("sys:stdout").await?;
        }
        world
            .call(
                &this,
                "_print_message",
                Args::new([
                    world.call(&this, "format_help", Args::default()).await?,
                    file.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser._print_message`
fn argument_parser_print_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let mut file = locals.take("file");
        if world.is_true(&message).await? {
            file = {
                let first_1 = file.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.look_up("sys:stderr").await?
                }
            };
            let mut done_2 = block(async {
                world
                    .call(&file, "write", Args::new([message.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(
                    world,
                    &error_3,
                    &Val::tuple([
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser.exit`
fn argument_parser_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let status = locals.take("status");
        let message = locals.take("message");
        if world.is_true(&message).await? {
            world
                .call(
                    &this,
                    "_print_message",
                    Args::new([message.clone(), world.look_up("sys:stderr").await?]),
                )
                .await?;
        }
        call(world, "sys:exit", Args::new([status.clone()])).await?;
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser.error`
fn argument_parser_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        world
            .call(
                &this,
                "print_usage",
                Args::new([world.look_up("sys:stderr").await?]),
            )
            .await?;
        let args_ = {
            let new_1 = NewDict::default();
            new_1.put(text("prog"), world.get(&this, "prog").await?);
            new_1.put(text("message"), message.clone());
            new_1.done()
        };
        world
            .call(
                &this,
                "exit",
                Args::new([
                    Val::Int(2),
                    op(
                        world,
                        Op::Mod,
                        &call(
                            world,
                            "argparse:_",
                            Args::new([text("%(prog)s: error: %(message)s\n")]),
                        )
                        .await?,
                        &args_,
                    )
                    .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `argparse:ArgumentParser._warning`
fn argument_parser_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let args_ = {
            let new_1 = NewDict::default();
            new_1.put(text("prog"), world.get(&this, "prog").await?);
            new_1.put(text("message"), message.clone());
            new_1.done()
        };
        world
            .call(
                &this,
                "_print_message",
                Args::new([
                    op(
                        world,
                        Op::Mod,
                        &call(
                            world,
                            "argparse:_",
                            Args::new([text("%(prog)s: warning: %(message)s\n")]),
                        )
                        .await?,
                        &args_,
                    )
                    .await?,
                    world.look_up("sys:stderr").await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("argparse:_AttributeHolder.__repr__", attribute_holder_repr),
    code!(
        "argparse:_AttributeHolder._get_kwargs",
        attribute_holder_get_kwargs
    ),
    code!(
        "argparse:_AttributeHolder._get_args",
        attribute_holder_get_args
    ),
    code!("argparse:_copy_items", copy_items),
    code!("argparse:_identity", identity),
    code!("argparse:HelpFormatter.__init__", help_formatter_init),
    code!(
        "argparse:HelpFormatter._set_color",
        help_formatter_set_color
    ),
    code!("argparse:HelpFormatter._indent", help_formatter_indent),
    code!("argparse:HelpFormatter._dedent", help_formatter_dedent),
    code!(
        "argparse:HelpFormatter._Section.__init__",
        help_formatter_section_init
    ),
    code!(
        "argparse:HelpFormatter._Section.format_help",
        help_formatter_section_format_help
    ),
    code!("argparse:HelpFormatter._add_item", help_formatter_add_item),
    code!(
        "argparse:HelpFormatter.start_section",
        help_formatter_start_section
    ),
    code!(
        "argparse:HelpFormatter.end_section",
        help_formatter_end_section
    ),
    code!("argparse:HelpFormatter.add_text", help_formatter_add_text),
    code!("argparse:HelpFormatter.add_usage", help_formatter_add_usage),
    code!(
        "argparse:HelpFormatter.add_argument",
        help_formatter_add_argument
    ),
    code!(
        "argparse:HelpFormatter.add_arguments",
        help_formatter_add_arguments
    ),
    code!(
        "argparse:HelpFormatter.format_help",
        help_formatter_format_help
    ),
    code!(
        "argparse:HelpFormatter._join_parts",
        help_formatter_join_parts
    ),
    code!(
        "argparse:HelpFormatter._format_usage",
        help_formatter_format_usage
    ),
    code!(
        "argparse:HelpFormatter._is_long_option",
        help_formatter_is_long_option
    ),
    code!(
        "argparse:HelpFormatter._get_actions_usage_parts",
        help_formatter_get_actions_usage_parts
    ),
    code!(
        "argparse:HelpFormatter._format_text",
        help_formatter_format_text
    ),
    code!(
        "argparse:HelpFormatter._format_action",
        help_formatter_format_action
    ),
    code!(
        "argparse:HelpFormatter._format_action_invocation",
        help_formatter_format_action_invocation
    ),
    code!(
        "argparse:HelpFormatter._metavar_formatter",
        help_formatter_metavar_formatter
    ),
    code!(
        "argparse:HelpFormatter._format_args",
        help_formatter_format_args
    ),
    code!(
        "argparse:HelpFormatter._expand_help",
        help_formatter_expand_help
    ),
    code!(
        "argparse:HelpFormatter._iter_indented_subactions",
        help_formatter_iter_indented_subactions
    ),
    code!(
        "argparse:HelpFormatter._split_lines",
        help_formatter_split_lines
    ),
    code!(
        "argparse:HelpFormatter._fill_text",
        help_formatter_fill_text
    ),
    code!(
        "argparse:HelpFormatter._get_help_string",
        help_formatter_get_help_string
    ),
    code!(
        "argparse:HelpFormatter._get_default_metavar_for_optional",
        help_formatter_get_default_metavar_for_optional
    ),
    code!(
        "argparse:HelpFormatter._get_default_metavar_for_positional",
        help_formatter_get_default_metavar_for_positional
    ),
    code!(
        "argparse:RawDescriptionHelpFormatter._fill_text",
        raw_description_help_formatter_fill_text
    ),
    code!(
        "argparse:RawTextHelpFormatter._split_lines",
        raw_text_help_formatter_split_lines
    ),
    code!(
        "argparse:ArgumentDefaultsHelpFormatter._get_help_string",
        argument_defaults_help_formatter_get_help_string
    ),
    code!(
        "argparse:MetavarTypeHelpFormatter._get_default_metavar_for_optional",
        metavar_type_help_formatter_get_default_metavar_for_optional
    ),
    code!(
        "argparse:MetavarTypeHelpFormatter._get_default_metavar_for_positional",
        metavar_type_help_formatter_get_default_metavar_for_positional
    ),
    code!("argparse:_get_action_name", get_action_name),
    code!("argparse:ArgumentError.__init__", argument_error_init),
    code!("argparse:ArgumentError.__str__", argument_error_str),
    code!("argparse:Action.__init__", action_init),
    code!("argparse:Action._get_kwargs", action_get_kwargs),
    code!("argparse:Action.format_usage", action_format_usage),
    code!("argparse:Action.__call__", action_call),
    code!(
        "argparse:BooleanOptionalAction.__init__",
        boolean_optional_action_init
    ),
    code!(
        "argparse:BooleanOptionalAction.__call__",
        boolean_optional_action_call
    ),
    code!(
        "argparse:BooleanOptionalAction.format_usage",
        boolean_optional_action_format_usage
    ),
    code!("argparse:_StoreAction.__init__", store_action_init),
    code!("argparse:_StoreAction.__call__", store_action_call),
    code!(
        "argparse:_StoreConstAction.__init__",
        store_const_action_init
    ),
    code!(
        "argparse:_StoreConstAction.__call__",
        store_const_action_call
    ),
    code!("argparse:_StoreTrueAction.__init__", store_true_action_init),
    code!(
        "argparse:_StoreFalseAction.__init__",
        store_false_action_init
    ),
    code!("argparse:_AppendAction.__init__", append_action_init),
    code!("argparse:_AppendAction.__call__", append_action_call),
    code!(
        "argparse:_AppendConstAction.__init__",
        append_const_action_init
    ),
    code!(
        "argparse:_AppendConstAction.__call__",
        append_const_action_call
    ),
    code!("argparse:_CountAction.__init__", count_action_init),
    code!("argparse:_CountAction.__call__", count_action_call),
    code!("argparse:_HelpAction.__init__", help_action_init),
    code!("argparse:_HelpAction.__call__", help_action_call),
    code!("argparse:_VersionAction.__init__", version_action_init),
    code!("argparse:_VersionAction.__call__", version_action_call),
    code!(
        "argparse:_SubParsersAction._ChoicesPseudoAction.__init__",
        sub_parsers_action_choices_pseudo_action_init
    ),
    code!(
        "argparse:_SubParsersAction.__init__",
        sub_parsers_action_init
    ),
    code!(
        "argparse:_SubParsersAction.add_parser",
        sub_parsers_action_add_parser
    ),
    code!(
        "argparse:_SubParsersAction._get_subactions",
        sub_parsers_action_get_subactions
    ),
    code!(
        "argparse:_SubParsersAction.__call__",
        sub_parsers_action_call
    ),
    code!("argparse:_ExtendAction.__call__", extend_action_call),
    code!("argparse:FileType.__init__", file_type_init),
    code!("argparse:FileType.__call__", file_type_call),
    code!("argparse:FileType.__repr__", file_type_repr),
    code!("argparse:Namespace.__init__", namespace_init),
    code!("argparse:Namespace.__eq__", namespace_eq),
    code!("argparse:Namespace.__contains__", namespace_contains),
    code!(
        "argparse:_ActionsContainer.__init__",
        actions_container_init
    ),
    code!(
        "argparse:_ActionsContainer.register",
        actions_container_register
    ),
    code!(
        "argparse:_ActionsContainer._registry_get",
        actions_container_registry_get
    ),
    code!(
        "argparse:_ActionsContainer.set_defaults",
        actions_container_set_defaults
    ),
    code!(
        "argparse:_ActionsContainer.get_default",
        actions_container_get_default
    ),
    code!(
        "argparse:_ActionsContainer.add_argument",
        actions_container_add_argument
    ),
    code!(
        "argparse:_ActionsContainer.add_argument_group",
        actions_container_add_argument_group
    ),
    code!(
        "argparse:_ActionsContainer.add_mutually_exclusive_group",
        actions_container_add_mutually_exclusive_group
    ),
    code!(
        "argparse:_ActionsContainer._add_action",
        actions_container_add_action
    ),
    code!(
        "argparse:_ActionsContainer._remove_action",
        actions_container_remove_action
    ),
    code!(
        "argparse:_ActionsContainer._add_container_actions",
        actions_container_add_container_actions
    ),
    code!(
        "argparse:_ActionsContainer._get_positional_kwargs",
        actions_container_get_positional_kwargs
    ),
    code!(
        "argparse:_ActionsContainer._get_optional_kwargs",
        actions_container_get_optional_kwargs
    ),
    code!(
        "argparse:_ActionsContainer._pop_action_class",
        actions_container_pop_action_class
    ),
    code!(
        "argparse:_ActionsContainer._get_handler",
        actions_container_get_handler
    ),
    code!(
        "argparse:_ActionsContainer._check_conflict",
        actions_container_check_conflict
    ),
    code!(
        "argparse:_ActionsContainer._handle_conflict_error",
        actions_container_handle_conflict_error
    ),
    code!(
        "argparse:_ActionsContainer._handle_conflict_resolve",
        actions_container_handle_conflict_resolve
    ),
    code!(
        "argparse:_ActionsContainer._check_help",
        actions_container_check_help
    ),
    code!("argparse:_ArgumentGroup.__init__", argument_group_init),
    code!(
        "argparse:_ArgumentGroup._add_action",
        argument_group_add_action
    ),
    code!(
        "argparse:_ArgumentGroup._remove_action",
        argument_group_remove_action
    ),
    code!(
        "argparse:_ArgumentGroup.add_argument_group",
        argument_group_add_argument_group
    ),
    code!(
        "argparse:_MutuallyExclusiveGroup.__init__",
        mutually_exclusive_group_init
    ),
    code!(
        "argparse:_MutuallyExclusiveGroup._add_action",
        mutually_exclusive_group_add_action
    ),
    code!(
        "argparse:_MutuallyExclusiveGroup._remove_action",
        mutually_exclusive_group_remove_action
    ),
    code!(
        "argparse:_MutuallyExclusiveGroup.add_mutually_exclusive_group",
        mutually_exclusive_group_add_mutually_exclusive_group
    ),
    code!("argparse:_prog_name", prog_name),
    code!("argparse:ArgumentParser.__init__", argument_parser_init),
    code!(
        "argparse:ArgumentParser._get_kwargs",
        argument_parser_get_kwargs
    ),
    code!(
        "argparse:ArgumentParser.add_subparsers",
        argument_parser_add_subparsers
    ),
    code!(
        "argparse:ArgumentParser._add_action",
        argument_parser_add_action
    ),
    code!(
        "argparse:ArgumentParser._get_optional_actions",
        argument_parser_get_optional_actions
    ),
    code!(
        "argparse:ArgumentParser._get_positional_actions",
        argument_parser_get_positional_actions
    ),
    code!(
        "argparse:ArgumentParser.parse_args",
        argument_parser_parse_args
    ),
    code!(
        "argparse:ArgumentParser.parse_known_args",
        argument_parser_parse_known_args
    ),
    code!(
        "argparse:ArgumentParser._parse_known_args2",
        argument_parser_parse_known_args2
    ),
    code!(
        "argparse:ArgumentParser._parse_known_args",
        argument_parser_parse_known_args_2
    ),
    code!(
        "argparse:ArgumentParser._read_args_from_files",
        argument_parser_read_args_from_files
    ),
    code!(
        "argparse:ArgumentParser.convert_arg_line_to_args",
        argument_parser_convert_arg_line_to_args
    ),
    code!(
        "argparse:ArgumentParser._match_argument",
        argument_parser_match_argument
    ),
    code!(
        "argparse:ArgumentParser._match_arguments_partial",
        argument_parser_match_arguments_partial
    ),
    code!(
        "argparse:ArgumentParser._parse_optional",
        argument_parser_parse_optional
    ),
    code!(
        "argparse:ArgumentParser._get_option_tuples",
        argument_parser_get_option_tuples
    ),
    code!(
        "argparse:ArgumentParser._get_nargs_pattern",
        argument_parser_get_nargs_pattern
    ),
    code!(
        "argparse:ArgumentParser.parse_intermixed_args",
        argument_parser_parse_intermixed_args
    ),
    code!(
        "argparse:ArgumentParser.parse_known_intermixed_args",
        argument_parser_parse_known_intermixed_args
    ),
    code!(
        "argparse:ArgumentParser._get_values",
        argument_parser_get_values
    ),
    code!(
        "argparse:ArgumentParser._get_value",
        argument_parser_get_value
    ),
    code!(
        "argparse:ArgumentParser._check_value",
        argument_parser_check_value
    ),
    code!(
        "argparse:ArgumentParser.format_usage",
        argument_parser_format_usage
    ),
    code!(
        "argparse:ArgumentParser.format_help",
        argument_parser_format_help
    ),
    code!(
        "argparse:ArgumentParser._get_formatter",
        argument_parser_get_formatter
    ),
    code!(
        "argparse:ArgumentParser._get_validation_formatter",
        argument_parser_get_validation_formatter
    ),
    code!(
        "argparse:ArgumentParser.print_usage",
        argument_parser_print_usage
    ),
    code!(
        "argparse:ArgumentParser.print_help",
        argument_parser_print_help
    ),
    code!(
        "argparse:ArgumentParser._print_message",
        argument_parser_print_message
    ),
    code!("argparse:ArgumentParser.exit", argument_parser_exit),
    code!("argparse:ArgumentParser.error", argument_parser_error),
    code!("argparse:ArgumentParser._warning", argument_parser_warning),
];
