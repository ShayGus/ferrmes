//! `email.utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.utils:_has_surrogates`
fn has_surrogates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let mut done_1 = block(async {
            world.call(&s, "encode", Args::default()).await?;
            return Ok(Flow::Return(Val::Bool(false)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:UnicodeEncodeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `email.utils:_iter_escaped_chars`
fn iter_escaped_chars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let addr = locals.take("addr");
        let mut pos = Val::Int(0);
        let mut escape = Val::Bool(false);
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([addr.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            pos = part_3;
            let ch = part_4;
            if world.is_true(&escape).await? {
                locals
                    .give(Val::tuple([
                        pos.clone(),
                        op(world, Op::Add, &text("\\"), &ch).await?,
                    ]))
                    .await?;
                escape = Val::Bool(false);
            } else if equal(world, &ch, &text("\\")).await? {
                escape = Val::Bool(true);
            } else {
                locals.give(Val::tuple([pos.clone(), ch.clone()])).await?;
            }
        }
        if world.is_true(&escape).await? {
            locals.give(Val::tuple([pos.clone(), text("\\")])).await?;
        }
        Ok(Val::None)
    })
}

/// `email.utils:_strip_quoted_realnames`
fn strip_quoted_realnames(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let addr = locals.take("addr");
        if !contains(world, &addr, &text("\"")).await? {
            return Ok(addr.clone());
        }
        let mut start = Val::Int(0);
        let mut open_pos = Val::None;
        let result = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "email.utils:_iter_escaped_chars",
                Args::new([addr.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let pos = part_3;
            let ch = part_4;
            if equal(world, &ch, &text("\"")).await? {
                if open_pos.is_none() {
                    open_pos = pos.clone();
                } else {
                    if !equal(world, &start, &open_pos).await? {
                        world
                            .call(
                                &result,
                                "append",
                                Args::new([item(
                                    world,
                                    &addr,
                                    &slice(world, start.clone(), open_pos.clone(), Val::None)
                                        .await?,
                                )
                                .await?]),
                            )
                            .await?;
                    }
                    start = op(world, Op::Add, &pos, &Val::Int(1)).await?;
                    open_pos = Val::None;
                }
            }
        }
        if ordered(
            world,
            &start,
            &call(world, "builtins:len", Args::new([addr.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            world
                .call(
                    &result,
                    "append",
                    Args::new([item(
                        world,
                        &addr,
                        &slice(world, start.clone(), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
        }
        world
            .call(&text(""), "join", Args::new([result.clone()]))
            .await
    })
}

/// `email.utils:getaddresses`
fn getaddresses(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut fieldvalues = locals.take("fieldvalues");
        let strict = locals.take("strict");
        let mut a = Val::None;
        if !world.is_true(&strict).await? {
            let all = world
                .call(
                    &world.look_up("email.utils:COMMASPACE").await?,
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(world, &fieldvalues).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let v_2 = thing_3;
                            all_1
                                .push(call(world, "builtins:str", Args::new([v_2.clone()])).await?);
                        }
                        all_1
                    })]),
                )
                .await?;
            a = call(world, "email.utils:_AddressList", Args::new([all.clone()])).await?;
            return world.get(&a, "addresslist").await;
        }
        fieldvalues = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &fieldvalues).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let v_2 = thing_6;
                all_4.push(call(world, "builtins:str", Args::new([v_2.clone()])).await?);
            }
            all_4
        });
        fieldvalues = call(
            world,
            "email.utils:_pre_parse_validation",
            Args::new([fieldvalues.clone()]),
        )
        .await?;
        let addr = world
            .call(
                &world.look_up("email.utils:COMMASPACE").await?,
                "join",
                Args::new([fieldvalues.clone()]),
            )
            .await?;
        a = call(world, "email.utils:_AddressList", Args::new([addr.clone()])).await?;
        let result = call(
            world,
            "email.utils:_post_parse_validation",
            Args::new([world.get(&a, "addresslist").await?]),
        )
        .await?;
        let mut n = Val::Int(0);
        let mut each_7 = Each::of(world, &fieldvalues).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let mut v = thing_8;
            v = call(
                world,
                "email.utils:_strip_quoted_realnames",
                Args::new([v.clone()]),
            )
            .await?;
            n = change(
                world,
                Op::Add,
                &n,
                &op(
                    world,
                    Op::Add,
                    &Val::Int(1),
                    &world.call(&v, "count", Args::new([text(",")])).await?,
                )
                .await?,
            )
            .await?;
        }
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([result.clone()])).await?,
            &n,
        )
        .await?
        {
            return Ok(list(vec![Val::tuple([text(""), text("")])]));
        }
        Ok(result.clone())
    })
}

/// `email.utils:_check_parenthesis`
fn check_parenthesis(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut addr = locals.take("addr");
        addr = call(
            world,
            "email.utils:_strip_quoted_realnames",
            Args::new([addr.clone()]),
        )
        .await?;
        let mut opens = Val::Int(0);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "email.utils:_iter_escaped_chars",
                Args::new([addr.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let _pos = part_3;
            let ch = part_4;
            if equal(world, &ch, &text("(")).await? {
                opens = change(world, Op::Add, &opens, &Val::Int(1)).await?;
            } else if equal(world, &ch, &text(")")).await? {
                opens = change(world, Op::Sub, &opens, &Val::Int(1)).await?;
                if ordered(world, &opens, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                    return Ok(Val::Bool(false));
                }
            }
        }
        Ok(Val::Bool(equal(world, &opens, &Val::Int(0)).await?))
    })
}

/// `email.utils:_pre_parse_validation`
fn pre_parse_validation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let email_header_fields = locals.take("email_header_fields");
        let accepted_values = list(vec![]);
        let mut each_1 = Each::of(world, &email_header_fields).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut v = thing_2;
            if !(world
                .is_true(
                    &call(
                        world,
                        "email.utils:_check_parenthesis",
                        Args::new([v.clone()]),
                    )
                    .await?,
                )
                .await?)
            {
                v = text("('', '')");
            }
            world
                .call(&accepted_values, "append", Args::new([v.clone()]))
                .await?;
        }
        Ok(accepted_values.clone())
    })
}

/// `email.utils:_post_parse_validation`
fn post_parse_validation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parsed_email_header_tuples = locals.take("parsed_email_header_tuples");
        let accepted_values = list(vec![]);
        let mut each_1 = Each::of(world, &parsed_email_header_tuples).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut v = thing_2;
            if contains(world, &item(world, &v, &Val::Int(1)).await?, &text("[")).await? {
                v = Val::tuple([text(""), text("")]);
            }
            world
                .call(&accepted_values, "append", Args::new([v.clone()]))
                .await?;
        }
        Ok(accepted_values.clone())
    })
}

/// `email.utils:_format_timetuple_and_zone`
fn format_timetuple_and_zone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timetuple = locals.take("timetuple");
        let zone = locals.take("zone");
        op(
            world,
            Op::Mod,
            &text("%s, %02d %s %04d %02d:%02d:%02d %s"),
            &Val::tuple([
                item(
                    world,
                    &list(vec![
                        text("Mon"),
                        text("Tue"),
                        text("Wed"),
                        text("Thu"),
                        text("Fri"),
                        text("Sat"),
                        text("Sun"),
                    ]),
                    &item(world, &timetuple, &Val::Int(6)).await?,
                )
                .await?,
                item(world, &timetuple, &Val::Int(2)).await?,
                item(
                    world,
                    &list(vec![
                        text("Jan"),
                        text("Feb"),
                        text("Mar"),
                        text("Apr"),
                        text("May"),
                        text("Jun"),
                        text("Jul"),
                        text("Aug"),
                        text("Sep"),
                        text("Oct"),
                        text("Nov"),
                        text("Dec"),
                    ]),
                    &op(
                        world,
                        Op::Sub,
                        &item(world, &timetuple, &Val::Int(1)).await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?,
                item(world, &timetuple, &Val::Int(0)).await?,
                item(world, &timetuple, &Val::Int(3)).await?,
                item(world, &timetuple, &Val::Int(4)).await?,
                item(world, &timetuple, &Val::Int(5)).await?,
                zone.clone(),
            ]),
        )
        .await
    })
}

/// `email.utils:formatdate`
fn formatdate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut timeval = locals.take("timeval");
        let localtime = locals.take("localtime");
        let mut usegmt = locals.take("usegmt");
        if timeval.is_none() {
            timeval = call(world, "time:time", Args::default()).await?;
        }
        let mut dt = call(
            world,
            "datetime:datetime.fromtimestamp",
            Args::new([
                timeval.clone(),
                world.look_up("datetime:timezone.utc").await?,
            ]),
        )
        .await?;
        if world.is_true(&localtime).await? {
            dt = world.call(&dt, "astimezone", Args::default()).await?;
            usegmt = Val::Bool(false);
        } else if !world.is_true(&usegmt).await? {
            dt = world
                .call(&dt, "replace", Args::default().with("tzinfo", Val::None))
                .await?;
        }
        call(
            world,
            "email.utils:format_datetime",
            Args::new([dt.clone(), usegmt.clone()]),
        )
        .await
    })
}

/// `email.utils:format_datetime`
fn format_datetime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dt = locals.take("dt");
        let usegmt = locals.take("usegmt");
        let now = world.call(&dt, "timetuple", Args::default()).await?;
        let mut zone = Val::None;
        if world.is_true(&usegmt).await? {
            if (world.get(&dt, "tzinfo").await?.is_none())
                || (!equal(
                    world,
                    &world.get(&dt, "tzinfo").await?,
                    &world.look_up("datetime:timezone.utc").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("usegmt option requires a UTC datetime")]),
                    )
                    .await?,
                )
                .await);
            }
            zone = text("GMT");
        } else if world.get(&dt, "tzinfo").await?.is_none() {
            zone = text("-0000");
        } else {
            zone = world.call(&dt, "strftime", Args::new([text("%z")])).await?;
        }
        call(
            world,
            "email.utils:_format_timetuple_and_zone",
            Args::new([now.clone(), zone.clone()]),
        )
        .await
    })
}

/// `email.utils:parsedate_to_datetime`
fn parsedate_to_datetime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let parsed_date_tz = call(
            world,
            "email.utils:_parsedate_tz",
            Args::new([data.clone()]),
        )
        .await?;
        if parsed_date_tz.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Invalid date value or format \"%s\""),
                        &call(world, "builtins:str", Args::new([data.clone()])).await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        let [part_1, part_2] = unpack_rest(world, &parsed_date_tz, 0).await?;
        let dtuple = part_1;
        let tz = part_2;
        if tz.is_none() {
            return call(
                world,
                "datetime:datetime",
                Args::default()
                    .all(
                        &item(
                            world,
                            &dtuple,
                            &slice(world, Val::None, Val::Int(6), Val::None).await?,
                        )
                        .await?,
                        world,
                    )
                    .await?,
            )
            .await;
        }
        call(
            world,
            "datetime:datetime",
            Args::default()
                .all(
                    &item(
                        world,
                        &dtuple,
                        &slice(world, Val::None, Val::Int(6), Val::None).await?,
                    )
                    .await?,
                    world,
                )
                .await?
                .with(
                    "tzinfo",
                    call(
                        world,
                        "datetime:timezone",
                        Args::new([call(
                            world,
                            "datetime:timedelta",
                            Args::default().with("seconds", tz.clone()),
                        )
                        .await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `email.utils:parseaddr`
fn parseaddr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut addr = locals.take("addr");
        let strict = locals.take("strict");
        let mut addrs = Val::None;
        if !world.is_true(&strict).await? {
            addrs = world
                .get(
                    &call(world, "email.utils:_AddressList", Args::new([addr.clone()])).await?,
                    "addresslist",
                )
                .await?;
            if !world.is_true(&addrs).await? {
                return Ok(Val::tuple([text(""), text("")]));
            }
            return item(world, &addrs, &Val::Int(0)).await;
        }
        if world
            .is_instance(&addr, &world.name("builtins:list")?)
            .await?
        {
            addr = item(world, &addr, &Val::Int(0)).await?;
        }
        if !(world
            .is_instance(&addr, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::tuple([text(""), text("")]));
        }
        addr = item(
            world,
            &call(
                world,
                "email.utils:_pre_parse_validation",
                Args::new([list(vec![addr.clone()])]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?;
        addrs = call(
            world,
            "email.utils:_post_parse_validation",
            Args::new([world
                .get(
                    &call(world, "email.utils:_AddressList", Args::new([addr.clone()])).await?,
                    "addresslist",
                )
                .await?]),
        )
        .await?;
        if !world.is_true(&addrs).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([addrs.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Ok(Val::tuple([text(""), text("")]));
        }
        item(world, &addrs, &Val::Int(0)).await
    })
}

/// `email.utils:unquote`
fn unquote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let str = locals.take("str");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([str.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            if world
                .is_true(
                    &world
                        .call(&str, "startswith", Args::new([text("\"")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(&str, "endswith", Args::new([text("\"")]))
                            .await?,
                    )
                    .await?
            {
                return world
                    .call(
                        &world
                            .call(
                                &item(
                                    world,
                                    &str,
                                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                                )
                                .await?,
                                "replace",
                                Args::new([text("\\\\"), text("\\")]),
                            )
                            .await?,
                        "replace",
                        Args::new([text("\\\""), text("\"")]),
                    )
                    .await;
            }
            if world
                .is_true(
                    &world
                        .call(&str, "startswith", Args::new([text("<")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(&world.call(&str, "endswith", Args::new([text(">")])).await?)
                    .await?
            {
                return item(
                    world,
                    &str,
                    &slice(world, Val::Int(1), Val::Int(-1), Val::None).await?,
                )
                .await;
            }
        }
        Ok(str.clone())
    })
}

/// `email.utils:decode_rfc2231`
fn decode_rfc2231(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let parts = world
            .call(
                &s,
                "split",
                Args::new([world.look_up("email.utils:TICK").await?, Val::Int(2)]),
            )
            .await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(Val::tuple([Val::None, Val::None, s.clone()]));
        }
        Ok(parts.clone())
    })
}

/// `email.utils:encode_rfc2231`
fn encode_rfc2231(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut s = locals.take("s");
        let charset = locals.take("charset");
        let mut language = locals.take("language");
        s = call(
            world,
            "urllib.parse:quote",
            Args::new([s.clone()])
                .with("safe", text(""))
                .with("encoding", {
                    let first_1 = charset.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("ascii")
                    }
                }),
        )
        .await?;
        if charset.is_none() && language.is_none() {
            return Ok(s.clone());
        }
        if language.is_none() {
            language = text("");
        }
        op(
            world,
            Op::Mod,
            &text("%s'%s'%s"),
            &Val::tuple([charset.clone(), language.clone(), s.clone()]),
        )
        .await
    })
}

/// `email.utils:decode_params`
fn decode_params(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        let new_params = list(vec![item(world, &params, &Val::Int(0)).await?]);
        let rfc2231_params = NewDict::default().done();
        let mut name = Val::None;
        let mut value = Val::None;
        let mut encoded = Val::None;
        let mut num = Val::None;
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &params,
                &slice(world, Val::Int(1), Val::None, Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            name = part_3;
            value = part_4;
            encoded = world
                .call(&name, "endswith", Args::new([text("*")]))
                .await?;
            value = call(world, "email.utils:unquote", Args::new([value.clone()])).await?;
            let mo = world
                .call(
                    &world.look_up("email.utils:rfc2231_continuation").await?,
                    "match",
                    Args::new([name.clone()]),
                )
                .await?;
            if world.is_true(&mo).await? {
                let [part_5, part_6] = unpack(
                    world,
                    &world
                        .call(&mo, "group", Args::new([text("name"), text("num")]))
                        .await?,
                )
                .await?;
                name = part_5;
                num = part_6;
                if !num.is_none() {
                    num = call(world, "builtins:int", Args::new([num.clone()])).await?;
                }
                world
                    .call(
                        &world
                            .call(
                                &rfc2231_params,
                                "setdefault",
                                Args::new([name.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([Val::tuple([num.clone(), value.clone(), encoded.clone()])]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &new_params,
                        "append",
                        Args::new([Val::tuple([
                            name.clone(),
                            op(
                                world,
                                Op::Mod,
                                &text("\"%s\""),
                                &call(world, "email.utils:quote", Args::new([value.clone()]))
                                    .await?,
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
            }
        }
        if world.is_true(&rfc2231_params).await? {
            let mut s = Val::None;
            let mut charset = Val::None;
            let mut language = Val::None;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(&rfc2231_params, "items", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                name = part_9;
                let mut continuations = part_10;
                value = list(vec![]);
                let mut extended = Val::Bool(false);
                let has_zero = Val::Bool({
                    let mut found_11 = false;
                    let mut each_13 = Each::of(world, &continuations).await?;
                    'search_12: while let Some(thing_14) = each_13.next(world).await? {
                        let x = thing_14;
                        if equal(world, &item(world, &x, &Val::Int(0)).await?, &Val::Int(0)).await?
                        {
                            found_11 = true;
                            break 'search_12;
                        }
                    }
                    found_11
                });
                if world.is_true(&has_zero).await? {
                    continuations = list({
                        let mut all_15 = Vec::new();
                        let mut each_16 = Each::of(world, &continuations).await?;
                        while let Some(thing_17) = each_16.next(world).await? {
                            let x = thing_17;
                            if !(!item(world, &x, &Val::Int(0)).await?.is_none()) {
                                continue;
                            }
                            all_15.push(x.clone());
                        }
                        all_15
                    });
                } else {
                    continuations = list({
                        let mut all_18 = Vec::new();
                        let mut each_19 = Each::of(world, &continuations).await?;
                        while let Some(thing_20) = each_19.next(world).await? {
                            let x = thing_20;
                            all_18.push(Val::tuple([
                                {
                                    let first_21 = item(world, &x, &Val::Int(0)).await?;
                                    if world.is_true(&first_21).await? {
                                        first_21
                                    } else {
                                        Val::Int(0)
                                    }
                                },
                                item(world, &x, &Val::Int(1)).await?,
                                item(world, &x, &Val::Int(2)).await?,
                            ]));
                        }
                        all_18
                    });
                }
                world
                    .call(
                        &continuations,
                        "sort",
                        Args::default().with(
                            "key",
                            world.closure(
                                "email.utils:decode_params.<locals>.<lambda>",
                                &[],
                                decode_params_lambda,
                                vec![Param {
                                    name: "x",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                        ),
                    )
                    .await?;
                let mut each_22 = Each::of(world, &continuations).await?;
                while let Some(thing_23) = each_22.next(world).await? {
                    let [part_24, part_25, part_26] = unpack(world, &thing_23).await?;
                    num = part_24;
                    s = part_25;
                    encoded = part_26;
                    if world.is_true(&encoded).await? {
                        s = call(
                            world,
                            "urllib.parse:unquote",
                            Args::new([s.clone()]).with("encoding", text("latin-1")),
                        )
                        .await?;
                        extended = Val::Bool(true);
                    }
                    world.call(&value, "append", Args::new([s.clone()])).await?;
                }
                value = call(
                    world,
                    "email.utils:quote",
                    Args::new([world
                        .call(
                            &world.look_up("email.utils:EMPTYSTRING").await?,
                            "join",
                            Args::new([value.clone()]),
                        )
                        .await?]),
                )
                .await?;
                if world.is_true(&extended).await? {
                    let [part_27, part_28, part_29] = unpack(
                        world,
                        &call(
                            world,
                            "email.utils:decode_rfc2231",
                            Args::new([value.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    charset = part_27;
                    language = part_28;
                    value = part_29;
                    world
                        .call(
                            &new_params,
                            "append",
                            Args::new([Val::tuple([
                                name.clone(),
                                Val::tuple([
                                    charset.clone(),
                                    language.clone(),
                                    op(world, Op::Mod, &text("\"%s\""), &value).await?,
                                ]),
                            ])]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &new_params,
                            "append",
                            Args::new([Val::tuple([
                                name.clone(),
                                op(world, Op::Mod, &text("\"%s\""), &value).await?,
                            ])]),
                        )
                        .await?;
                }
            }
        }
        Ok(new_params.clone())
    })
}

/// `email.utils:decode_params.<locals>.<lambda>`
fn decode_params_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let x = locals.take("x");
        Ok(item(world, &x, &Val::Int(0)).await?)
    })
}

/// `email.utils:collapse_rfc2231_value`
fn collapse_rfc2231_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let errors = locals.take("errors");
        let fallback_charset = locals.take("fallback_charset");
        if !(world
            .is_instance(&value, &world.name("builtins:tuple")?)
            .await?)
            || (!equal(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
        {
            return call(world, "email.utils:unquote", Args::new([value.clone()])).await;
        }
        let [part_1, part_2, part_3] = unpack(world, &value).await?;
        let mut charset = part_1;
        let _language = part_2;
        let text_ = part_3;
        if charset.is_none() {
            charset = fallback_charset.clone();
        }
        let rawbytes = call(
            world,
            "builtins:bytes",
            Args::new([text_.clone(), text("raw-unicode-escape")]),
        )
        .await?;
        let mut done_4 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([rawbytes.clone(), charset.clone(), errors.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:LookupError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(
                        call(world, "email.utils:unquote", Args::new([text_.clone()])).await?,
                    ));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `email.utils:localtime`
fn localtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut dt = locals.take("dt");
        if dt.is_none() {
            dt = call(world, "datetime:datetime.now", Args::default()).await?;
        }
        world.call(&dt, "astimezone", Args::default()).await
    })
}

pub(super) static NAMES: Names = &[
    code!("email.utils:_has_surrogates", has_surrogates),
    code!("email.utils:_iter_escaped_chars", iter_escaped_chars),
    code!(
        "email.utils:_strip_quoted_realnames",
        strip_quoted_realnames
    ),
    code!("email.utils:getaddresses", getaddresses),
    code!("email.utils:_check_parenthesis", check_parenthesis),
    code!("email.utils:_pre_parse_validation", pre_parse_validation),
    code!("email.utils:_post_parse_validation", post_parse_validation),
    code!(
        "email.utils:_format_timetuple_and_zone",
        format_timetuple_and_zone
    ),
    code!("email.utils:formatdate", formatdate),
    code!("email.utils:format_datetime", format_datetime),
    code!("email.utils:parsedate_to_datetime", parsedate_to_datetime),
    code!("email.utils:parseaddr", parseaddr),
    code!("email.utils:unquote", unquote),
    code!("email.utils:decode_rfc2231", decode_rfc2231),
    code!("email.utils:encode_rfc2231", encode_rfc2231),
    code!("email.utils:decode_params", decode_params),
    code!("email.utils:collapse_rfc2231_value", collapse_rfc2231_value),
    code!("email.utils:localtime", localtime),
];
