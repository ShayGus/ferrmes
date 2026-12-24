//! `ruamel.yaml.error` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.error:StreamMark.__init__`
fn stream_mark_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let index = locals.take("index");
        let line = locals.take("line");
        let column = locals.take("column");
        world.set(&this, "name", name.clone()).await?;
        world.set(&this, "index", index.clone()).await?;
        world.set(&this, "line", line.clone()).await?;
        world.set(&this, "column", column.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:StreamMark.__str__`
fn stream_mark_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let where_ = {
            let mut shown_1 = String::new();
            shown_1.push_str("  in \"");
            shown_1 += &shown(world, &world.get(&this, "name").await?, 's', "").await?;
            shown_1.push_str("\", line ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "line").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            shown_1.push_str(", column ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "column").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            Val::from(shown_1)
        };
        Ok(where_.clone())
    })
}

/// `ruamel.yaml.error:StreamMark.__eq__`
fn stream_mark_eq(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        if (!equal(
            world,
            &world.get(&this, "line").await?,
            &world.get(&other, "line").await?,
        )
        .await?)
            || (!equal(
                world,
                &world.get(&this, "column").await?,
                &world.get(&other, "column").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if (!equal(
            world,
            &world.get(&this, "name").await?,
            &world.get(&other, "name").await?,
        )
        .await?)
            || (!equal(
                world,
                &world.get(&this, "index").await?,
                &world.get(&other, "index").await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `ruamel.yaml.error:StreamMark.__ne__`
fn stream_mark_ne(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&this, "__eq__", Args::new([other.clone()]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `ruamel.yaml.error:StringMark.__init__`
fn string_mark_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let index = locals.take("index");
        let line = locals.take("line");
        let column = locals.take("column");
        let buffer = locals.take("buffer");
        let pointer = locals.take("pointer");
        world
            .call(
                &world.look_up("ruamel.yaml.error:StreamMark").await?,
                "__init__",
                Args::new([
                    this.clone(),
                    name.clone(),
                    index.clone(),
                    line.clone(),
                    column.clone(),
                ]),
            )
            .await?;
        world.set(&this, "buffer", buffer.clone()).await?;
        world.set(&this, "pointer", pointer.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:StringMark.get_snippet`
fn string_mark_get_snippet(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let indent = locals.take("indent");
        let max_length = locals.take("max_length");
        if world.get(&this, "buffer").await?.is_none() {
            return Ok(Val::None);
        }
        let mut head = text("");
        let mut start = world.get(&this, "pointer").await?;
        while (ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (!contains(
                world,
                &text("\u{0}\r\n\u{85}\u{2028}\u{2029}"),
                &item(
                    world,
                    &world.get(&this, "buffer").await?,
                    &op(world, Op::Sub, &start, &Val::Int(1)).await?,
                )
                .await?,
            )
            .await?)
        {
            start = change(world, Op::Sub, &start, &Val::Int(1)).await?;
            if ordered(
                world,
                &op(world, Op::Sub, &world.get(&this, "pointer").await?, &start).await?,
                &op(
                    world,
                    Op::Sub,
                    &op(world, Op::Div, &max_length, &Val::Int(2)).await?,
                    &Val::Int(1),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                head = text(" ... ");
                start = change(world, Op::Add, &start, &Val::Int(5)).await?;
                break;
            }
        }
        let mut tail = text("");
        let mut end = world.get(&this, "pointer").await?;
        while (ordered(
            world,
            &end,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "buffer").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (!contains(
                world,
                &text("\u{0}\r\n\u{85}\u{2028}\u{2029}"),
                &item(world, &world.get(&this, "buffer").await?, &end).await?,
            )
            .await?)
        {
            end = change(world, Op::Add, &end, &Val::Int(1)).await?;
            if ordered(
                world,
                &op(world, Op::Sub, &end, &world.get(&this, "pointer").await?).await?,
                &op(
                    world,
                    Op::Sub,
                    &op(world, Op::Div, &max_length, &Val::Int(2)).await?,
                    &Val::Int(1),
                )
                .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                tail = text(" ... ");
                end = change(world, Op::Sub, &end, &Val::Int(5)).await?;
                break;
            }
        }
        let snippet = item(
            world,
            &world.get(&this, "buffer").await?,
            &slice(world, start.clone(), end.clone(), Val::None).await?,
        )
        .await?;
        let mut caret = text("^");
        caret = {
            let mut shown_1 = String::new();
            shown_1.push_str("^ (line: ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "line").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        };
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &op(world, Op::Mul, &text(" "), &indent).await?,
                                &head,
                            )
                            .await?,
                            &snippet,
                        )
                        .await?,
                        &tail,
                    )
                    .await?,
                    &text("\n"),
                )
                .await?,
                &op(
                    world,
                    Op::Mul,
                    &text(" "),
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Sub,
                            &op(world, Op::Add, &indent, &world.get(&this, "pointer").await?)
                                .await?,
                            &start,
                        )
                        .await?,
                        &call(world, "builtins:len", Args::new([head.clone()])).await?,
                    )
                    .await?,
                )
                .await?,
            )
            .await?,
            &caret,
        )
        .await
    })
}

/// `ruamel.yaml.error:StringMark.__str__`
fn string_mark_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let snippet = world.call(&this, "get_snippet", Args::default()).await?;
        let mut where_ = {
            let mut shown_1 = String::new();
            shown_1.push_str("  in \"");
            shown_1 += &shown(world, &world.get(&this, "name").await?, 's', "").await?;
            shown_1.push_str("\", line ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "line").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            shown_1.push_str(", column ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "column").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            Val::from(shown_1)
        };
        if !snippet.is_none() {
            where_ = change(
                world,
                Op::Add,
                &where_,
                &op(world, Op::Add, &text(":\n"), &snippet).await?,
            )
            .await?;
        }
        Ok(where_.clone())
    })
}

/// `ruamel.yaml.error:StringMark.__repr__`
fn string_mark_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let snippet = world.call(&this, "get_snippet", Args::default()).await?;
        let mut where_ = {
            let mut shown_1 = String::new();
            shown_1.push_str("  in \"");
            shown_1 += &shown(world, &world.get(&this, "name").await?, 's', "").await?;
            shown_1.push_str("\", line ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "line").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            shown_1.push_str(", column ");
            shown_1 += &shown(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "column").await?,
                    &Val::Int(1),
                )
                .await?,
                ' ',
                "d",
            )
            .await?;
            Val::from(shown_1)
        };
        if !snippet.is_none() {
            where_ = change(
                world,
                Op::Add,
                &where_,
                &op(world, Op::Add, &text(":\n"), &snippet).await?,
            )
            .await?;
        }
        Ok(where_.clone())
    })
}

/// `ruamel.yaml.error:CommentMark.__init__`
fn comment_mark_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let column = locals.take("column");
        world.set(&this, "column", column.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MarkedYAMLError.__init__`
fn marked_yamlerror_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let context = locals.take("context");
        let context_mark = locals.take("context_mark");
        let problem = locals.take("problem");
        let problem_mark = locals.take("problem_mark");
        let note = locals.take("note");
        world.set(&this, "context", context.clone()).await?;
        world
            .set(&this, "context_mark", context_mark.clone())
            .await?;
        world.set(&this, "problem", problem.clone()).await?;
        world
            .set(&this, "problem_mark", problem_mark.clone())
            .await?;
        world.set(&this, "note", note.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MarkedYAMLError.__str__`
fn marked_yamlerror_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = list(vec![]);
        if !world.get(&this, "context").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "context").await?]),
                )
                .await?;
        }
        if (!world.get(&this, "context_mark").await?.is_none())
            && ((world.get(&this, "problem").await?.is_none())
                || (world.get(&this, "problem_mark").await?.is_none())
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.name").await?,
                    &world.get(&this, "problem_mark.name").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.line").await?,
                    &world.get(&this, "problem_mark.line").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.column").await?,
                    &world.get(&this, "problem_mark.column").await?,
                )
                .await?))
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "context_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "problem").await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem_mark").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "problem_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "check_append",
                Args::new([lines.clone(), world.get(&this, "note").await?]),
            )
            .await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `ruamel.yaml.error:MarkedYAMLError.check_append`
fn marked_yamlerror_check_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let val = locals.take("val");
        if val.is_none() || !world.is_true(&val).await? {
            return Ok(Val::None);
        }
        let textwrap = world.look_up("textwrap").await?;
        let note = world
            .call(&textwrap, "dedent", Args::new([val.clone()]))
            .await?;
        world
            .call(&lines, "append", Args::new([note.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MarkedYAMLWarning.__init__`
fn marked_yamlwarning_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let context = locals.take("context");
        let context_mark = locals.take("context_mark");
        let problem = locals.take("problem");
        let problem_mark = locals.take("problem_mark");
        let note = locals.take("note");
        let warn = locals.take("warn");
        world.set(&this, "context", context.clone()).await?;
        world
            .set(&this, "context_mark", context_mark.clone())
            .await?;
        world.set(&this, "problem", problem.clone()).await?;
        world
            .set(&this, "problem_mark", problem_mark.clone())
            .await?;
        world.set(&this, "note", note.clone()).await?;
        world.set(&this, "warn", warn.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MarkedYAMLWarning.__str__`
fn marked_yamlwarning_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = list(vec![]);
        if !world.get(&this, "context").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "context").await?]),
                )
                .await?;
        }
        if (!world.get(&this, "context_mark").await?.is_none())
            && ((world.get(&this, "problem").await?.is_none())
                || (world.get(&this, "problem_mark").await?.is_none())
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.name").await?,
                    &world.get(&this, "problem_mark.name").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.line").await?,
                    &world.get(&this, "problem_mark.line").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.column").await?,
                    &world.get(&this, "problem_mark.column").await?,
                )
                .await?))
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "context_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "problem").await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem_mark").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "problem_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "check_append",
                Args::new([lines.clone(), world.get(&this, "note").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "check_append",
                Args::new([lines.clone(), world.get(&this, "warn").await?]),
            )
            .await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `ruamel.yaml.error:MarkedYAMLWarning.check_append`
fn marked_yamlwarning_check_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let val = locals.take("val");
        if val.is_none() || !world.is_true(&val).await? {
            return Ok(Val::None);
        }
        let textwrap = world.look_up("textwrap").await?;
        let note = world
            .call(&textwrap, "dedent", Args::new([val.clone()]))
            .await?;
        world
            .call(&lines, "append", Args::new([note.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MantissaNoDotYAML1_1Warning.__init__`
fn mantissa_no_dot_yaml1_1_warning_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let node = locals.take("node");
        let flt_str = locals.take("flt_str");
        world.set(&this, "node", node.clone()).await?;
        world.set(&this, "flt", flt_str.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MantissaNoDotYAML1_1Warning.__str__`
fn mantissa_no_dot_yaml1_1_warning_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = world.get(&this, "node.start_mark.line").await?;
        let col = world.get(&this, "node.start_mark.column").await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\nIn YAML 1.1 floating point values should have a dot ('.') in their mantissa.\nSee the Floating-Point Language-Independent Type for YAML™ Version 1.1 specification\n( http://yaml.org/type/float.html ). This dot is not required for JSON nor for YAML 1.2\n\nCorrect your float: \"");
            shown_1 += &shown(world, &world.get(&this, "flt").await?, ' ', "").await?;
            shown_1.push_str("\" on line: ");
            shown_1 += &shown(world, &line, ' ', "").await?;
            shown_1.push_str(", column: ");
            shown_1 += &shown(world, &col, ' ', "").await?;
            shown_1.push_str("\n\nor alternatively include the following in your code:\n\n  import warnings\n  warnings.simplefilter('ignore', ruamel.yaml.error.MantissaNoDotYAML1_1Warning)\n\n");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.error:MarkedYAMLFutureWarning.__init__`
fn marked_yamlfuture_warning_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let context = locals.take("context");
        let context_mark = locals.take("context_mark");
        let problem = locals.take("problem");
        let problem_mark = locals.take("problem_mark");
        let note = locals.take("note");
        let warn = locals.take("warn");
        world.set(&this, "context", context.clone()).await?;
        world
            .set(&this, "context_mark", context_mark.clone())
            .await?;
        world.set(&this, "problem", problem.clone()).await?;
        world
            .set(&this, "problem_mark", problem_mark.clone())
            .await?;
        world.set(&this, "note", note.clone()).await?;
        world.set(&this, "warn", warn.clone()).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.error:MarkedYAMLFutureWarning.__str__`
fn marked_yamlfuture_warning_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let lines = list(vec![]);
        if !world.get(&this, "context").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "context").await?]),
                )
                .await?;
        }
        if (!world.get(&this, "context_mark").await?.is_none())
            && ((world.get(&this, "problem").await?.is_none())
                || (world.get(&this, "problem_mark").await?.is_none())
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.name").await?,
                    &world.get(&this, "problem_mark.name").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.line").await?,
                    &world.get(&this, "problem_mark.line").await?,
                )
                .await?)
                || (!equal(
                    world,
                    &world.get(&this, "context_mark.column").await?,
                    &world.get(&this, "problem_mark.column").await?,
                )
                .await?))
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "context_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([world.get(&this, "problem").await?]),
                )
                .await?;
        }
        if !world.get(&this, "problem_mark").await?.is_none() {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([world.get(&this, "problem_mark").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(
                &this,
                "check_append",
                Args::new([lines.clone(), world.get(&this, "note").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "check_append",
                Args::new([lines.clone(), world.get(&this, "warn").await?]),
            )
            .await?;
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `ruamel.yaml.error:MarkedYAMLFutureWarning.check_append`
fn marked_yamlfuture_warning_check_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let val = locals.take("val");
        if val.is_none() || !world.is_true(&val).await? {
            return Ok(Val::None);
        }
        let textwrap = world.look_up("textwrap").await?;
        let note = world
            .call(&textwrap, "dedent", Args::new([val.clone()]))
            .await?;
        world
            .call(&lines, "append", Args::new([note.clone()]))
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.error:StreamMark.__init__", stream_mark_init),
    code!("ruamel.yaml.error:StreamMark.__str__", stream_mark_str),
    code!("ruamel.yaml.error:StreamMark.__eq__", stream_mark_eq),
    code!("ruamel.yaml.error:StreamMark.__ne__", stream_mark_ne),
    code!("ruamel.yaml.error:StringMark.__init__", string_mark_init),
    code!(
        "ruamel.yaml.error:StringMark.get_snippet",
        string_mark_get_snippet
    ),
    code!("ruamel.yaml.error:StringMark.__str__", string_mark_str),
    code!("ruamel.yaml.error:StringMark.__repr__", string_mark_repr),
    code!("ruamel.yaml.error:CommentMark.__init__", comment_mark_init),
    code!(
        "ruamel.yaml.error:MarkedYAMLError.__init__",
        marked_yamlerror_init
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLError.__str__",
        marked_yamlerror_str
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLError.check_append",
        marked_yamlerror_check_append
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLWarning.__init__",
        marked_yamlwarning_init
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLWarning.__str__",
        marked_yamlwarning_str
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLWarning.check_append",
        marked_yamlwarning_check_append
    ),
    code!(
        "ruamel.yaml.error:MantissaNoDotYAML1_1Warning.__init__",
        mantissa_no_dot_yaml1_1_warning_init
    ),
    code!(
        "ruamel.yaml.error:MantissaNoDotYAML1_1Warning.__str__",
        mantissa_no_dot_yaml1_1_warning_str
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLFutureWarning.__init__",
        marked_yamlfuture_warning_init
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLFutureWarning.__str__",
        marked_yamlfuture_warning_str
    ),
    code!(
        "ruamel.yaml.error:MarkedYAMLFutureWarning.check_append",
        marked_yamlfuture_warning_check_append
    ),
];
