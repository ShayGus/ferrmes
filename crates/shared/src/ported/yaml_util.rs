//! `ruamel.yaml.util` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.util:LazyEval.__init__`
fn lazy_eval_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let func = locals.shared("func");
        let args_ = locals.shared("args");
        let kwargs = locals.shared("kwargs");
        let lazy_self = world.closure(
            "ruamel.yaml.util:LazyEval.__init__.<locals>.lazy_self",
            &[],
            lazy_eval_init_lazy_self,
            vec![],
            &[
                ("args", &args_),
                ("func", &func),
                ("kwargs", &kwargs),
                ("self", &this),
            ],
        );
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([this.get(), text("lazy_self"), lazy_self.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.util:LazyEval.__init__.<locals>.lazy_self`
fn lazy_eval_init_lazy_self(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let func = locals.shared("func");
        let kwargs = locals.shared("kwargs");
        let this = locals.shared("self");
        let return_value = Shared::of(
            world
                .call(
                    &func.get(),
                    "__call__",
                    Args::default()
                        .all(&args_.get(), world)
                        .await?
                        .all_named(&kwargs.get(), world)
                        .await?,
                )
                .await?,
        );
        call(
            world,
            "builtins:object.__setattr__",
            Args::new([
                this.get(),
                text("lazy_self"),
                world.closure(
                    "ruamel.yaml.util:LazyEval.__init__.<locals>.lazy_self.<locals>.<lambda>",
                    &[],
                    lazy_eval_init_lazy_self_lambda,
                    vec![],
                    &[("return_value", &return_value)],
                ),
            ]),
        )
        .await?;
        Ok(return_value.get())
    })
}

/// `ruamel.yaml.util:LazyEval.__init__.<locals>.lazy_self.<locals>.<lambda>`
fn lazy_eval_init_lazy_self_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let return_value = locals.shared("return_value");
        Ok(return_value.get())
    })
}

/// `ruamel.yaml.util:LazyEval.__getattribute__`
fn lazy_eval_getattribute(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let lazy_self = call(
            world,
            "builtins:object.__getattribute__",
            Args::new([this.clone(), text("lazy_self")]),
        )
        .await?;
        if equal(world, &name, &text("lazy_self")).await? {
            return Ok(lazy_self.clone());
        }
        call(
            world,
            "builtins:getattr",
            Args::new([
                world.call(&lazy_self, "__call__", Args::default()).await?,
                name.clone(),
            ]),
        )
        .await
    })
}

/// `ruamel.yaml.util:LazyEval.__setattr__`
fn lazy_eval_setattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let value = locals.take("value");
        call(
            world,
            "builtins:setattr",
            Args::new([
                world.call(&this, "lazy_self", Args::default()).await?,
                name.clone(),
                value.clone(),
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.util:create_timestamp`
fn create_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut year = locals.take("year");
        let mut month = locals.take("month");
        let mut day = locals.take("day");
        let mut hour = locals.take("hour");
        let mut minute = locals.take("minute");
        let mut second = locals.take("second");
        let mut fraction = locals.take("fraction");
        let tz = locals.take("tz");
        let tz_sign = locals.take("tz_sign");
        let mut tz_hour = locals.take("tz_hour");
        let mut tz_minute = locals.take("tz_minute");
        let max_frac = Val::Int(999_999);
        year = call(world, "builtins:int", Args::new([year.clone()])).await?;
        month = call(world, "builtins:int", Args::new([month.clone()])).await?;
        day = call(world, "builtins:int", Args::new([day.clone()])).await?;
        if hour.is_none() {
            return call(
                world,
                "datetime:date",
                Args::new([year.clone(), month.clone(), day.clone()]),
            )
            .await;
        }
        hour = call(world, "builtins:int", Args::new([hour.clone()])).await?;
        minute = call(world, "builtins:int", Args::new([minute.clone()])).await?;
        second = call(world, "builtins:int", Args::new([second.clone()])).await?;
        let mut frac = Val::Int(0);
        if world.is_true(&fraction).await? {
            let mut frac_s = item(
                world,
                &fraction,
                &slice(world, Val::None, Val::Int(6), Val::None).await?,
            )
            .await?;
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([frac_s.clone()])).await?,
                &Val::Int(6),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                frac_s = change(world, Op::Add, &frac_s, &text("0")).await?;
            }
            frac = call(world, "builtins:int", Args::new([frac_s.clone()])).await?;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([fraction.clone()])).await?,
                &Val::Int(6),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &fraction, &Val::Int(6)).await?]),
                    )
                    .await?,
                    &Val::Int(4),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                frac = change(world, Op::Add, &frac, &Val::Int(1)).await?;
            }
            if ordered(world, &frac, &max_frac, std::cmp::Ordering::is_gt).await? {
                fraction = Val::Int(0);
            } else {
                fraction = frac.clone();
            }
        } else {
            fraction = Val::Int(0);
        }
        let mut tzinfo = Val::None;
        let mut delta = Val::None;
        if world.is_true(&tz_sign).await? {
            tz_hour = call(world, "builtins:int", Args::new([tz_hour.clone()])).await?;
            tz_minute = if world.is_true(&tz_minute).await? {
                call(world, "builtins:int", Args::new([tz_minute.clone()])).await?
            } else {
                Val::Int(0)
            };
            let mut td = call(
                world,
                "datetime:timedelta",
                Args::default()
                    .with("hours", tz_hour.clone())
                    .with("minutes", tz_minute.clone()),
            )
            .await?;
            if equal(world, &tz_sign, &text("-")).await? {
                td = negative(world, &td).await?;
            }
            tzinfo = call(
                world,
                "datetime:timezone",
                Args::new([td.clone()]).with("name", tz.clone()),
            )
            .await?;
        } else if equal(world, &tz, &text("Z")).await? {
            tzinfo = call(
                world,
                "datetime:timezone",
                Args::new([call(
                    world,
                    "datetime:timedelta",
                    Args::default().with("hours", Val::Int(0)),
                )
                .await?])
                .with("name", tz.clone()),
            )
            .await?;
        }
        if ordered(world, &frac, &max_frac, std::cmp::Ordering::is_gt).await? {
            delta = negative(
                world,
                &call(
                    world,
                    "datetime:timedelta",
                    Args::default().with("seconds", Val::Int(1)),
                )
                .await?,
            )
            .await?;
        }
        let mut data = call(
            world,
            "datetime:datetime",
            Args::new([
                year.clone(),
                month.clone(),
                day.clone(),
                hour.clone(),
                minute.clone(),
                second.clone(),
                fraction.clone(),
                tzinfo.clone(),
            ]),
        )
        .await?;
        if world.is_true(&delta).await? {
            data = change(world, Op::Sub, &data, &delta).await?;
        }
        Ok(data.clone())
    })
}

/// `ruamel.yaml.util:load_yaml_guess_indent`
fn load_yaml_guess_indent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stream = locals.take("stream");
        let kw = locals.take("kw");
        let yaml = world.look_up("ruamel.yaml.main:YAML").await?;
        let leading_spaces = world.closure(
            "ruamel.yaml.util:load_yaml_guess_indent.<locals>.leading_spaces",
            &[],
            load_yaml_guess_indent_leading_spaces,
            vec![Param {
                name: "line",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut yaml_str = Val::None;
        if world
            .is_instance(&stream, &world.name("builtins:str")?)
            .await?
        {
            yaml_str = stream.clone();
        } else if world
            .is_instance(&stream, &world.name("builtins:bytes")?)
            .await?
        {
            yaml_str = world
                .call(&stream, "decode", Args::new([text("utf-8")]))
                .await?;
        } else {
            yaml_str = world.call(&stream, "read", Args::default()).await?;
        }
        let mut map_indent = Val::None;
        let mut indent = Val::None;
        let mut block_seq_indent = Val::None;
        let mut prev_line_key_only = Val::None;
        let mut key_indent = Val::Int(0);
        let mut l_s = Val::None;
        let mut idx = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&yaml_str, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let line = thing_2;
            let rline = world.call(&line, "rstrip", Args::default()).await?;
            let lline = world.call(&rline, "lstrip", Args::default()).await?;
            if world
                .is_true(
                    &world
                        .call(&lline, "startswith", Args::new([text("- ")]))
                        .await?,
                )
                .await?
            {
                l_s = world
                    .call(&leading_spaces, "__call__", Args::new([line.clone()]))
                    .await?;
                block_seq_indent = op(world, Op::Sub, &l_s, &key_indent).await?;
                idx = op(world, Op::Add, &l_s, &Val::Int(1)).await?;
                while equal(world, &item(world, &line, &idx).await?, &text(" ")).await? {
                    idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
                }
                if equal(world, &item(world, &line, &idx).await?, &text("#")).await? {
                    continue;
                }
                indent = op(world, Op::Sub, &idx, &key_indent).await?;
                break;
            }
            if map_indent.is_none()
                && !prev_line_key_only.is_none()
                && world.is_true(&rline).await?
            {
                idx = Val::Int(0);
                while contains(world, &text(" -"), &item(world, &line, &idx).await?).await? {
                    idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
                }
                if ordered(world, &idx, &prev_line_key_only, std::cmp::Ordering::is_gt).await? {
                    map_indent = op(world, Op::Sub, &idx, &prev_line_key_only).await?;
                }
            }
            if world
                .is_true(
                    &world
                        .call(&rline, "endswith", Args::new([text(":")]))
                        .await?,
                )
                .await?
            {
                key_indent = world
                    .call(&leading_spaces, "__call__", Args::new([line.clone()]))
                    .await?;
                idx = Val::Int(0);
                while equal(world, &item(world, &line, &idx).await?, &text(" ")).await? {
                    idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
                }
                prev_line_key_only = idx.clone();
                continue;
            }
            prev_line_key_only = Val::None;
        }
        if indent.is_none() && !map_indent.is_none() {
            indent = map_indent.clone();
        }
        let yaml_2 = if !contains(world, &kw, &text("yaml")).await? {
            world.call(&yaml, "__call__", Args::default()).await?
        } else {
            world.call(&kw, "pop", Args::new([text("yaml")])).await?
        };
        Ok(Val::tuple([
            world
                .call(
                    &yaml_2,
                    "load",
                    Args::new([yaml_str.clone()]).all_named(&kw, world).await?,
                )
                .await?,
            indent.clone(),
            block_seq_indent.clone(),
        ]))
    })
}

/// `ruamel.yaml.util:load_yaml_guess_indent.<locals>.leading_spaces`
fn load_yaml_guess_indent_leading_spaces(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let mut idx = Val::Int(0);
        while (ordered(
            world,
            &idx,
            &call(world, "builtins:len", Args::new([line.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (equal(world, &item(world, &line, &idx).await?, &text(" ")).await?)
        {
            idx = change(world, Op::Add, &idx, &Val::Int(1)).await?;
        }
        Ok(idx.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.util:LazyEval.__init__", lazy_eval_init),
    code!(
        "ruamel.yaml.util:LazyEval.__getattribute__",
        lazy_eval_getattribute
    ),
    code!("ruamel.yaml.util:LazyEval.__setattr__", lazy_eval_setattr),
    code!("ruamel.yaml.util:create_timestamp", create_timestamp),
    code!(
        "ruamel.yaml.util:load_yaml_guess_indent",
        load_yaml_guess_indent
    ),
];
