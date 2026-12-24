//! `email._parseaddr` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email._parseaddr:_parsedate_tz`
fn parsedate_tz_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut data = locals.take("data");
        if !world.is_true(&data).await? {
            return Ok(Val::None);
        }
        data = world.call(&data, "split", Args::default()).await?;
        if !world.is_true(&data).await? {
            return Ok(Val::None);
        }
        let mut i = Val::None;
        if world
            .is_true(
                &world
                    .call(
                        &item(world, &data, &Val::Int(0)).await?,
                        "endswith",
                        Args::new([text(",")]),
                    )
                    .await?,
            )
            .await?
            || (contains(
                world,
                &world.look_up("email._parseaddr:_daynames").await?,
                &world
                    .call(
                        &item(world, &data, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            remove_item(world, &data, &Val::Int(0)).await?;
        } else {
            i = world
                .call(
                    &item(world, &data, &Val::Int(0)).await?,
                    "rfind",
                    Args::new([text(",")]),
                )
                .await?;
            if ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                put_item(
                    world,
                    &data,
                    &Val::Int(0),
                    item(
                        world,
                        &item(world, &data, &Val::Int(0)).await?,
                        &slice(
                            world,
                            op(world, Op::Add, &i, &Val::Int(1)).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
            }
        }
        if equal(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(3),
        )
        .await?
        {
            let stuff = world
                .call(
                    &item(world, &data, &Val::Int(0)).await?,
                    "split",
                    Args::new([text("-")]),
                )
                .await?;
            if equal(
                world,
                &call(world, "builtins:len", Args::new([stuff.clone()])).await?,
                &Val::Int(3),
            )
            .await?
            {
                data = op(
                    world,
                    Op::Add,
                    &stuff,
                    &item(
                        world,
                        &data,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?,
                )
                .await?;
            }
        }
        if equal(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(4),
        )
        .await?
        {
            let s = item(world, &data, &Val::Int(3)).await?;
            i = world.call(&s, "find", Args::new([text("+")])).await?;
            if equal(world, &i, &Val::Int(-1)).await? {
                i = world.call(&s, "find", Args::new([text("-")])).await?;
            }
            if ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                let new_1 = list(vec![
                    item(
                        world,
                        &s,
                        &slice(world, Val::None, i.clone(), Val::None).await?,
                    )
                    .await?,
                    item(
                        world,
                        &s,
                        &slice(world, i.clone(), Val::None, Val::None).await?,
                    )
                    .await?,
                ]);
                put_item(
                    world,
                    &data,
                    &slice(world, Val::Int(3), Val::None, Val::None).await?,
                    new_1,
                )
                .await?;
            } else {
                world.call(&data, "append", Args::new([text("")])).await?;
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(5),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::None);
        }
        data = item(
            world,
            &data,
            &slice(world, Val::None, Val::Int(5), Val::None).await?,
        )
        .await?;
        let [part_2, part_3, part_4, part_5, part_6] = unpack(world, &data).await?;
        let mut dd = part_2;
        let mut mm = part_3;
        let mut yy = part_4;
        let mut tm = part_5;
        let mut tz = part_6;
        if !(world.is_true(&dd).await? && world.is_true(&mm).await? && world.is_true(&yy).await?) {
            return Ok(Val::None);
        }
        mm = world.call(&mm, "lower", Args::default()).await?;
        if !contains(
            world,
            &world.look_up("email._parseaddr:_monthnames").await?,
            &mm,
        )
        .await?
        {
            let [part_7, part_8] = unpack(
                world,
                &Val::tuple([mm.clone(), world.call(&dd, "lower", Args::default()).await?]),
            )
            .await?;
            dd = part_7;
            mm = part_8;
            if !contains(
                world,
                &world.look_up("email._parseaddr:_monthnames").await?,
                &mm,
            )
            .await?
            {
                return Ok(Val::None);
            }
        }
        mm = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("email._parseaddr:_monthnames").await?,
                    "index",
                    Args::new([mm.clone()]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        if ordered(world, &mm, &Val::Int(12), std::cmp::Ordering::is_gt).await? {
            mm = change(world, Op::Sub, &mm, &Val::Int(12)).await?;
        }
        if equal(world, &item(world, &dd, &Val::Int(-1)).await?, &text(",")).await? {
            dd = item(
                world,
                &dd,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        i = world.call(&yy, "find", Args::new([text(":")])).await?;
        if ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            let [part_9, part_10] = unpack(world, &Val::tuple([tm.clone(), yy.clone()])).await?;
            yy = part_9;
            tm = part_10;
        }
        if equal(world, &item(world, &yy, &Val::Int(-1)).await?, &text(",")).await? {
            yy = item(
                world,
                &yy,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
            if !world.is_true(&yy).await? {
                return Ok(Val::None);
            }
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &item(world, &yy, &Val::Int(0)).await?,
                        "isdigit",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            let [part_11, part_12] = unpack(world, &Val::tuple([tz.clone(), yy.clone()])).await?;
            yy = part_11;
            tz = part_12;
        }
        if equal(world, &item(world, &tm, &Val::Int(-1)).await?, &text(",")).await? {
            tm = item(
                world,
                &tm,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        tm = world.call(&tm, "split", Args::new([text(":")])).await?;
        let mut thh = Val::None;
        let mut tmm = Val::None;
        let mut tss = Val::None;
        if equal(
            world,
            &call(world, "builtins:len", Args::new([tm.clone()])).await?,
            &Val::Int(2),
        )
        .await?
        {
            let [part_13, part_14] = unpack(world, &tm).await?;
            thh = part_13;
            tmm = part_14;
            tss = text("0");
        } else if equal(
            world,
            &call(world, "builtins:len", Args::new([tm.clone()])).await?,
            &Val::Int(3),
        )
        .await?
        {
            let [part_15, part_16, part_17] = unpack(world, &tm).await?;
            thh = part_15;
            tmm = part_16;
            tss = part_17;
        } else if (equal(
            world,
            &call(world, "builtins:len", Args::new([tm.clone()])).await?,
            &Val::Int(1),
        )
        .await?)
            && (contains(world, &item(world, &tm, &Val::Int(0)).await?, &text(".")).await?)
        {
            tm = world
                .call(
                    &item(world, &tm, &Val::Int(0)).await?,
                    "split",
                    Args::new([text(".")]),
                )
                .await?;
            if equal(
                world,
                &call(world, "builtins:len", Args::new([tm.clone()])).await?,
                &Val::Int(2),
            )
            .await?
            {
                let [part_18, part_19] = unpack(world, &tm).await?;
                thh = part_18;
                tmm = part_19;
                tss = Val::Int(0);
            } else if equal(
                world,
                &call(world, "builtins:len", Args::new([tm.clone()])).await?,
                &Val::Int(3),
            )
            .await?
            {
                let [part_20, part_21, part_22] = unpack(world, &tm).await?;
                thh = part_20;
                tmm = part_21;
                tss = part_22;
            } else {
                return Ok(Val::None);
            }
        } else {
            return Ok(Val::None);
        }
        let mut done_23 = block(async {
            yy = call(world, "builtins:int", Args::new([yy.clone()])).await?;
            dd = call(world, "builtins:int", Args::new([dd.clone()])).await?;
            thh = call(world, "builtins:int", Args::new([thh.clone()])).await?;
            tmm = call(world, "builtins:int", Args::new([tmm.clone()])).await?;
            tss = call(world, "builtins:int", Args::new([tss.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_24) = &done_23 {
            let error_24 = error_24.clone();
            if takes(world, &error_24, &world.name("builtins:ValueError")?).await? {
                done_23 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_23? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if ordered(world, &yy, &Val::Int(100), std::cmp::Ordering::is_lt).await? {
            if ordered(world, &yy, &Val::Int(68), std::cmp::Ordering::is_gt).await? {
                yy = change(world, Op::Add, &yy, &Val::Int(1900)).await?;
            } else {
                yy = change(world, Op::Add, &yy, &Val::Int(2000)).await?;
            }
        }
        let mut tzoffset = Val::None;
        tz = world.call(&tz, "upper", Args::default()).await?;
        if contains(
            world,
            &world.look_up("email._parseaddr:_timezones").await?,
            &tz,
        )
        .await?
        {
            tzoffset = item(
                world,
                &world.look_up("email._parseaddr:_timezones").await?,
                &tz,
            )
            .await?;
        } else {
            let mut done_25 = block(async {
                tzoffset = call(world, "builtins:int", Args::new([tz.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_26) = &done_25 {
                let error_26 = error_26.clone();
                if takes(world, &error_26, &world.name("builtins:ValueError")?).await? {
                    done_25 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_25?;
            if (equal(world, &tzoffset, &Val::Int(0)).await?)
                && world
                    .is_true(
                        &world
                            .call(&tz, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?
            {
                tzoffset = Val::None;
            }
        }
        if world.is_true(&tzoffset).await? {
            let mut tzsign = Val::None;
            if ordered(world, &tzoffset, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                tzsign = Val::Int(-1);
                tzoffset = negative(world, &tzoffset).await?;
            } else {
                tzsign = Val::Int(1);
            }
            tzoffset = op(
                world,
                Op::Mul,
                &tzsign,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Mul,
                        &op(world, Op::Floor, &tzoffset, &Val::Int(100)).await?,
                        &Val::Int(3600),
                    )
                    .await?,
                    &op(
                        world,
                        Op::Mul,
                        &op(world, Op::Mod, &tzoffset, &Val::Int(100)).await?,
                        &Val::Int(60),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(list(vec![
            yy.clone(),
            mm.clone(),
            dd.clone(),
            thh.clone(),
            tmm.clone(),
            tss.clone(),
            Val::Int(0),
            Val::Int(1),
            Val::Int(-1),
            tzoffset.clone(),
        ]))
    })
}

/// `email._parseaddr:quote`
fn quote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let str = locals.take("str");
        world
            .call(
                &world
                    .call(&str, "replace", Args::new([text("\\"), text("\\\\")]))
                    .await?,
                "replace",
                Args::new([text("\""), text("\\\"")]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.__init__`
fn addrlist_class_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let field = locals.take("field");
        world.set(&this, "specials", text("()<>@,:;.\"[]")).await?;
        world.set(&this, "pos", Val::Int(0)).await?;
        world.set(&this, "LWS", text(" \t")).await?;
        world.set(&this, "CR", text("\r\n")).await?;
        world
            .set(
                &this,
                "FWS",
                op(
                    world,
                    Op::Add,
                    &world.get(&this, "LWS").await?,
                    &world.get(&this, "CR").await?,
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "atomends",
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world.get(&this, "specials").await?,
                        &world.get(&this, "LWS").await?,
                    )
                    .await?,
                    &world.get(&this, "CR").await?,
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "phraseends",
                world
                    .call(
                        &world.get(&this, "atomends").await?,
                        "replace",
                        Args::new([text("."), text("")]),
                    )
                    .await?,
            )
            .await?;
        world.set(&this, "field", field.clone()).await?;
        world.set(&this, "commentlist", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `email._parseaddr:AddrlistClass.gotonext`
fn addrlist_class_gotonext(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let wslist = list(vec![]);
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if contains(
                world,
                &op(
                    world,
                    Op::Add,
                    &world.get(&this, "LWS").await?,
                    &text("\n\r"),
                )
                .await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                if !contains(
                    world,
                    &text("\n\r"),
                    &item(
                        world,
                        &world.get(&this, "field").await?,
                        &world.get(&this, "pos").await?,
                    )
                    .await?,
                )
                .await?
                {
                    world
                        .call(
                            &wslist,
                            "append",
                            Args::new([item(
                                world,
                                &world.get(&this, "field").await?,
                                &world.get(&this, "pos").await?,
                            )
                            .await?]),
                        )
                        .await?;
                }
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "pos", new).await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("("),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "commentlist").await?,
                        "append",
                        Args::new([world.call(&this, "getcomment", Args::default()).await?]),
                    )
                    .await?;
            } else {
                break;
            }
        }
        world
            .call(
                &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                "join",
                Args::new([wslist.clone()]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getaddrlist`
fn addrlist_class_getaddrlist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut result = list(vec![]);
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let ad = world.call(&this, "getaddress", Args::default()).await?;
            if world.is_true(&ad).await? {
                result = change(world, Op::Add, &result, &ad).await?;
            } else {
                world
                    .call(
                        &result,
                        "append",
                        Args::new([Val::tuple([text(""), text("")])]),
                    )
                    .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `email._parseaddr:AddrlistClass.getaddress`
fn addrlist_class_getaddress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "commentlist", list(vec![])).await?;
        world.call(&this, "gotonext", Args::default()).await?;
        let oldpos = world.get(&this, "pos").await?;
        let oldcl = world.get(&this, "commentlist").await?;
        let plist = world.call(&this, "getphraselist", Args::default()).await?;
        world.call(&this, "gotonext", Args::default()).await?;
        let mut returnlist = list(vec![]);
        if ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if world.is_true(&plist).await? {
                returnlist = list(vec![Val::tuple([
                    world
                        .call(
                            &world.look_up("email._parseaddr:SPACE").await?,
                            "join",
                            Args::new([world.get(&this, "commentlist").await?]),
                        )
                        .await?,
                    item(world, &plist, &Val::Int(0)).await?,
                ])]);
            }
        } else if contains(
            world,
            &text(".@"),
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
        )
        .await?
        {
            world.set(&this, "pos", oldpos.clone()).await?;
            world.set(&this, "commentlist", oldcl.clone()).await?;
            let addrspec = world.call(&this, "getaddrspec", Args::default()).await?;
            returnlist = list(vec![Val::tuple([
                world
                    .call(
                        &world.look_up("email._parseaddr:SPACE").await?,
                        "join",
                        Args::new([world.get(&this, "commentlist").await?]),
                    )
                    .await?,
                addrspec.clone(),
            ])]);
        } else if equal(
            world,
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
            &text(":"),
        )
        .await?
        {
            returnlist = list(vec![]);
            let fieldlen = call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?;
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "pos").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "pos", new).await?;
            while ordered(
                world,
                &world.get(&this, "pos").await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "field").await?]),
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                world.call(&this, "gotonext", Args::default()).await?;
                if (ordered(
                    world,
                    &world.get(&this, "pos").await?,
                    &fieldlen,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    && (equal(
                        world,
                        &item(
                            world,
                            &world.get(&this, "field").await?,
                            &world.get(&this, "pos").await?,
                        )
                        .await?,
                        &text(";"),
                    )
                    .await?)
                {
                    let own_2 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_2, "pos").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_2, "pos", new).await?;
                    break;
                }
                returnlist = op(
                    world,
                    Op::Add,
                    &returnlist,
                    &world.call(&this, "getaddress", Args::default()).await?,
                )
                .await?;
            }
        } else if equal(
            world,
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
            &text("<"),
        )
        .await?
        {
            let routeaddr = world.call(&this, "getrouteaddr", Args::default()).await?;
            if world
                .is_true(&world.get(&this, "commentlist").await?)
                .await?
            {
                returnlist = list(vec![Val::tuple([
                    op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &world
                                    .call(
                                        &world.look_up("email._parseaddr:SPACE").await?,
                                        "join",
                                        Args::new([plist.clone()]),
                                    )
                                    .await?,
                                &text(" ("),
                            )
                            .await?,
                            &world
                                .call(
                                    &text(" "),
                                    "join",
                                    Args::new([world.get(&this, "commentlist").await?]),
                                )
                                .await?,
                        )
                        .await?,
                        &text(")"),
                    )
                    .await?,
                    routeaddr.clone(),
                ])]);
            } else {
                returnlist = list(vec![Val::tuple([
                    world
                        .call(
                            &world.look_up("email._parseaddr:SPACE").await?,
                            "join",
                            Args::new([plist.clone()]),
                        )
                        .await?,
                    routeaddr.clone(),
                ])]);
            }
        } else if world.is_true(&plist).await? {
            returnlist = list(vec![Val::tuple([
                world
                    .call(
                        &world.look_up("email._parseaddr:SPACE").await?,
                        "join",
                        Args::new([world.get(&this, "commentlist").await?]),
                    )
                    .await?,
                item(world, &plist, &Val::Int(0)).await?,
            ])]);
        } else if contains(
            world,
            &world.get(&this, "specials").await?,
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
        )
        .await?
        {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "pos").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "pos", new).await?;
        }
        world.call(&this, "gotonext", Args::default()).await?;
        if (ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?)
            && (equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text(","),
            )
            .await?)
        {
            let own_4 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_4, "pos").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_4, "pos", new).await?;
        }
        Ok(returnlist.clone())
    })
}

/// `email._parseaddr:AddrlistClass.getrouteaddr`
fn addrlist_class_getrouteaddr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !equal(
            world,
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
            &text("<"),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let mut expectroute = Val::Bool(false);
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "pos").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "pos", new).await?;
        world.call(&this, "gotonext", Args::default()).await?;
        let mut adlist = text("");
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if world.is_true(&expectroute).await? {
                world.call(&this, "getdomain", Args::default()).await?;
                expectroute = Val::Bool(false);
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text(">"),
            )
            .await?
            {
                let own_2 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_2, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_2, "pos", new).await?;
                break;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("@"),
            )
            .await?
            {
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "pos", new).await?;
                expectroute = Val::Bool(true);
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text(":"),
            )
            .await?
            {
                let own_4 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_4, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_4, "pos", new).await?;
            } else {
                adlist = world.call(&this, "getaddrspec", Args::default()).await?;
                let own_5 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_5, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_5, "pos", new).await?;
                break;
            }
            world.call(&this, "gotonext", Args::default()).await?;
        }
        Ok(adlist.clone())
    })
}

/// `email._parseaddr:AddrlistClass.getaddrspec`
fn addrlist_class_getaddrspec(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let aslist = list(vec![]);
        world.call(&this, "gotonext", Args::default()).await?;
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let mut preserve_ws = Val::Bool(true);
            if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("."),
            )
            .await?
            {
                if world.is_true(&aslist).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &aslist, &Val::Int(-1)).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    world.call(&aslist, "pop", Args::default()).await?;
                }
                world
                    .call(&aslist, "append", Args::new([text(".")]))
                    .await?;
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "pos", new).await?;
                preserve_ws = Val::Bool(false);
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("\""),
            )
            .await?
            {
                world
                    .call(
                        &aslist,
                        "append",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &text("\"%s\""),
                            &call(
                                world,
                                "email._parseaddr:quote",
                                Args::new([world.call(&this, "getquote", Args::default()).await?]),
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?;
            } else if contains(
                world,
                &world.get(&this, "atomends").await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                if world.is_true(&aslist).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &item(world, &aslist, &Val::Int(-1)).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                {
                    world.call(&aslist, "pop", Args::default()).await?;
                }
                break;
            } else {
                world
                    .call(
                        &aslist,
                        "append",
                        Args::new([world.call(&this, "getatom", Args::default()).await?]),
                    )
                    .await?;
            }
            let ws = world.call(&this, "gotonext", Args::default()).await?;
            if world.is_true(&preserve_ws).await? && world.is_true(&ws).await? {
                world
                    .call(&aslist, "append", Args::new([ws.clone()]))
                    .await?;
            }
        }
        if (ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?)
            || (!equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("@"),
            )
            .await?)
        {
            return world
                .call(
                    &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                    "join",
                    Args::new([aslist.clone()]),
                )
                .await;
        }
        world
            .call(&aslist, "append", Args::new([text("@")]))
            .await?;
        let own_2 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "pos").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_2, "pos", new).await?;
        world.call(&this, "gotonext", Args::default()).await?;
        let domain = world.call(&this, "getdomain", Args::default()).await?;
        if !world.is_true(&domain).await? {
            return world.look_up("email._parseaddr:EMPTYSTRING").await;
        }
        op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                    "join",
                    Args::new([aslist.clone()]),
                )
                .await?,
            &domain,
        )
        .await
    })
}

/// `email._parseaddr:AddrlistClass.getdomain`
fn addrlist_class_getdomain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let sdlist = list(vec![]);
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if contains(
                world,
                &world.get(&this, "LWS").await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "pos", new).await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("("),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "commentlist").await?,
                        "append",
                        Args::new([world.call(&this, "getcomment", Args::default()).await?]),
                    )
                    .await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("["),
            )
            .await?
            {
                world
                    .call(
                        &sdlist,
                        "append",
                        Args::new([world
                            .call(&this, "getdomainliteral", Args::default())
                            .await?]),
                    )
                    .await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("."),
            )
            .await?
            {
                let own_2 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_2, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_2, "pos", new).await?;
                world
                    .call(&sdlist, "append", Args::new([text(".")]))
                    .await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("@"),
            )
            .await?
            {
                return world.look_up("email._parseaddr:EMPTYSTRING").await;
            } else if contains(
                world,
                &world.get(&this, "atomends").await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                break;
            } else {
                world
                    .call(
                        &sdlist,
                        "append",
                        Args::new([world.call(&this, "getatom", Args::default()).await?]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                "join",
                Args::new([sdlist.clone()]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getdelimited`
fn addrlist_class_getdelimited(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let beginchar = locals.take("beginchar");
        let endchars = locals.take("endchars");
        let allowcomments = locals.take("allowcomments");
        if !equal(
            world,
            &item(
                world,
                &world.get(&this, "field").await?,
                &world.get(&this, "pos").await?,
            )
            .await?,
            &beginchar,
        )
        .await?
        {
            return Ok(text(""));
        }
        let slist = list(vec![text("")]);
        let mut quote = Val::Bool(false);
        let own_1 = this.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "pos").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "pos", new).await?;
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if world.is_true(&quote).await? {
                world
                    .call(
                        &slist,
                        "append",
                        Args::new([item(
                            world,
                            &world.get(&this, "field").await?,
                            &world.get(&this, "pos").await?,
                        )
                        .await?]),
                    )
                    .await?;
                quote = Val::Bool(false);
            } else if contains(
                world,
                &endchars,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                let own_2 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_2, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_2, "pos", new).await?;
                break;
            } else if world.is_true(&allowcomments).await?
                && (equal(
                    world,
                    &item(
                        world,
                        &world.get(&this, "field").await?,
                        &world.get(&this, "pos").await?,
                    )
                    .await?,
                    &text("("),
                )
                .await?)
            {
                world
                    .call(
                        &slist,
                        "append",
                        Args::new([world.call(&this, "getcomment", Args::default()).await?]),
                    )
                    .await?;
                continue;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("\\"),
            )
            .await?
            {
                quote = Val::Bool(true);
            } else {
                world
                    .call(
                        &slist,
                        "append",
                        Args::new([item(
                            world,
                            &world.get(&this, "field").await?,
                            &world.get(&this, "pos").await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "pos").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "pos", new).await?;
        }
        world
            .call(
                &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                "join",
                Args::new([slist.clone()]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getquote`
fn addrlist_class_getquote(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "getdelimited",
                Args::new([text("\""), text("\"\r"), Val::Bool(false)]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getcomment`
fn addrlist_class_getcomment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "getdelimited",
                Args::new([text("("), text(")\r"), Val::Bool(true)]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getdomainliteral`
fn addrlist_class_getdomainliteral(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Mod,
            &text("[%s]"),
            &world
                .call(
                    &this,
                    "getdelimited",
                    Args::new([text("["), text("]\r"), Val::Bool(false)]),
                )
                .await?,
        )
        .await
    })
}

/// `email._parseaddr:AddrlistClass.getatom`
fn addrlist_class_getatom(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut atomends = locals.take("atomends");
        let atomlist = list(vec![text("")]);
        if atomends.is_none() {
            atomends = world.get(&this, "atomends").await?;
        }
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if contains(
                world,
                &atomends,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                break;
            } else {
                world
                    .call(
                        &atomlist,
                        "append",
                        Args::new([item(
                            world,
                            &world.get(&this, "field").await?,
                            &world.get(&this, "pos").await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
            let own_1 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "pos").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "pos", new).await?;
        }
        world
            .call(
                &world.look_up("email._parseaddr:EMPTYSTRING").await?,
                "join",
                Args::new([atomlist.clone()]),
            )
            .await
    })
}

/// `email._parseaddr:AddrlistClass.getphraselist`
fn addrlist_class_getphraselist(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let plist = list(vec![]);
        while ordered(
            world,
            &world.get(&this, "pos").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&this, "field").await?]),
            )
            .await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if contains(
                world,
                &world.get(&this, "FWS").await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                let own_1 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_1, "pos").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_1, "pos", new).await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("\""),
            )
            .await?
            {
                world
                    .call(
                        &plist,
                        "append",
                        Args::new([world.call(&this, "getquote", Args::default()).await?]),
                    )
                    .await?;
            } else if equal(
                world,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
                &text("("),
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "commentlist").await?,
                        "append",
                        Args::new([world.call(&this, "getcomment", Args::default()).await?]),
                    )
                    .await?;
            } else if contains(
                world,
                &world.get(&this, "phraseends").await?,
                &item(
                    world,
                    &world.get(&this, "field").await?,
                    &world.get(&this, "pos").await?,
                )
                .await?,
            )
            .await?
            {
                break;
            } else {
                world
                    .call(
                        &plist,
                        "append",
                        Args::new([world
                            .call(
                                &this,
                                "getatom",
                                Args::new([world.get(&this, "phraseends").await?]),
                            )
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(plist.clone())
    })
}

/// `email._parseaddr:AddressList.__init__`
fn address_list_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let field = locals.take("field");
        world
            .call(
                &world.look_up("email._parseaddr:AddrlistClass").await?,
                "__init__",
                Args::new([this.clone(), field.clone()]),
            )
            .await?;
        if world.is_true(&field).await? {
            world
                .set(
                    &this,
                    "addresslist",
                    world.call(&this, "getaddrlist", Args::default()).await?,
                )
                .await?;
        } else {
            world.set(&this, "addresslist", list(vec![])).await?;
        }
        Ok(Val::None)
    })
}

/// `email._parseaddr:AddressList.__len__`
fn address_list_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "addresslist").await?]),
        )
        .await
    })
}

/// `email._parseaddr:AddressList.__add__`
fn address_list_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        let newaddr = call(
            world,
            "email._parseaddr:AddressList",
            Args::new([Val::None]),
        )
        .await?;
        world
            .set(
                &newaddr,
                "addresslist",
                item(
                    world,
                    &world.get(&this, "addresslist").await?,
                    &slice(world, Val::None, Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
        let mut each_1 = Each::of(world, &world.get(&other, "addresslist").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            if !(contains(world, &world.get(&this, "addresslist").await?, &x).await?) {
                world
                    .call(
                        &world.get(&newaddr, "addresslist").await?,
                        "append",
                        Args::new([x.clone()]),
                    )
                    .await?;
            }
        }
        Ok(newaddr.clone())
    })
}

/// `email._parseaddr:AddressList.__iadd__`
fn address_list_iadd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        let mut each_1 = Each::of(world, &world.get(&other, "addresslist").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            if !(contains(world, &world.get(&this, "addresslist").await?, &x).await?) {
                world
                    .call(
                        &world.get(&this, "addresslist").await?,
                        "append",
                        Args::new([x.clone()]),
                    )
                    .await?;
            }
        }
        Ok(this.clone())
    })
}

/// `email._parseaddr:AddressList.__sub__`
fn address_list_sub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        let newaddr = call(
            world,
            "email._parseaddr:AddressList",
            Args::new([Val::None]),
        )
        .await?;
        let mut each_1 = Each::of(world, &world.get(&this, "addresslist").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            if !(contains(world, &world.get(&other, "addresslist").await?, &x).await?) {
                world
                    .call(
                        &world.get(&newaddr, "addresslist").await?,
                        "append",
                        Args::new([x.clone()]),
                    )
                    .await?;
            }
        }
        Ok(newaddr.clone())
    })
}

/// `email._parseaddr:AddressList.__isub__`
fn address_list_isub(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let other = locals.take("other");
        let mut each_1 = Each::of(world, &world.get(&other, "addresslist").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let x = thing_2;
            if contains(world, &world.get(&this, "addresslist").await?, &x).await? {
                world
                    .call(
                        &world.get(&this, "addresslist").await?,
                        "remove",
                        Args::new([x.clone()]),
                    )
                    .await?;
            }
        }
        Ok(this.clone())
    })
}

/// `email._parseaddr:AddressList.__getitem__`
fn address_list_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        item(world, &world.get(&this, "addresslist").await?, &index).await
    })
}

pub(super) static NAMES: Names = &[
    code!("email._parseaddr:_parsedate_tz", parsedate_tz_2),
    code!("email._parseaddr:quote", quote),
    code!(
        "email._parseaddr:AddrlistClass.__init__",
        addrlist_class_init
    ),
    code!(
        "email._parseaddr:AddrlistClass.gotonext",
        addrlist_class_gotonext
    ),
    code!(
        "email._parseaddr:AddrlistClass.getaddrlist",
        addrlist_class_getaddrlist
    ),
    code!(
        "email._parseaddr:AddrlistClass.getaddress",
        addrlist_class_getaddress
    ),
    code!(
        "email._parseaddr:AddrlistClass.getrouteaddr",
        addrlist_class_getrouteaddr
    ),
    code!(
        "email._parseaddr:AddrlistClass.getaddrspec",
        addrlist_class_getaddrspec
    ),
    code!(
        "email._parseaddr:AddrlistClass.getdomain",
        addrlist_class_getdomain
    ),
    code!(
        "email._parseaddr:AddrlistClass.getdelimited",
        addrlist_class_getdelimited
    ),
    code!(
        "email._parseaddr:AddrlistClass.getquote",
        addrlist_class_getquote
    ),
    code!(
        "email._parseaddr:AddrlistClass.getcomment",
        addrlist_class_getcomment
    ),
    code!(
        "email._parseaddr:AddrlistClass.getdomainliteral",
        addrlist_class_getdomainliteral
    ),
    code!(
        "email._parseaddr:AddrlistClass.getatom",
        addrlist_class_getatom
    ),
    code!(
        "email._parseaddr:AddrlistClass.getphraselist",
        addrlist_class_getphraselist
    ),
    code!("email._parseaddr:AddressList.__init__", address_list_init),
    code!("email._parseaddr:AddressList.__len__", address_list_len),
    code!("email._parseaddr:AddressList.__add__", address_list_add),
    code!("email._parseaddr:AddressList.__iadd__", address_list_iadd),
    code!("email._parseaddr:AddressList.__sub__", address_list_sub),
    code!("email._parseaddr:AddressList.__isub__", address_list_isub),
    code!(
        "email._parseaddr:AddressList.__getitem__",
        address_list_getitem
    ),
];
