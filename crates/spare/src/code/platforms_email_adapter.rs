//! `plugins.platforms.email.adapter` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.email.adapter:_verify_sender_authentication`
fn verify_sender_authentication(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let from_addr = locals.take("from_addr");
        let authserv_id = locals.take("authserv_id");
        let from_domain = Shared::of(
            call(
                world,
                "plugins.platforms.email.adapter:_domain_of",
                Args::new([from_addr.clone()]),
            )
            .await?,
        );
        if !world.is_true(&from_domain.get()).await? {
            return Ok(Val::tuple([Val::Bool(false), text("missing From domain")]));
        }
        let mut headers = Val::None;
        if !(world
            .is_true(&{
                headers = world
                    .call(&msg, "get_all", Args::new([text("Authentication-Results")]))
                    .await?;
                headers.clone()
            })
            .await?)
        {
            return Ok(Val::tuple([
                Val::Bool(false),
                world
                    .look_up("plugins.platforms.email.adapter:_NO_AUTH_RESULTS_REASON")
                    .await?,
            ]));
        }
        let trusted = world
            .call(
                &text(" "),
                "join",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &headers, &Val::Int(0)).await?]),
                        )
                        .await?,
                        "split",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        let mut clauses = Val::None;
        if {
            clauses = call(
                world,
                "plugins.platforms.email.adapter:_ar_clauses",
                Args::new([trusted.clone()]),
            )
            .await?;
            clauses.clone()
        }
        .is_none()
        {
            return Ok(Val::tuple([
                Val::Bool(false),
                text("unbalanced quote or comment in Authentication-Results"),
            ]));
        }
        if !world.is_true(&authserv_id).await? {
            return Ok(Val::tuple([
                Val::Bool(false),
                world
                    .look_up("plugins.platforms.email.adapter:_MISSING_AUTHSERV_REASON")
                    .await?,
            ]));
        }
        if !equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &item(world, &clauses, &Val::Int(0)).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &authserv_id,
        )
        .await?
        {
            return Ok(Val::tuple([
                Val::Bool(false),
                world
                    .look_up("plugins.platforms.email.adapter:_UNTRUSTED_AUTHSERV_REASON")
                    .await?,
            ]));
        }
        let results = {
            let new_1 = NewDict::default();
            new_1.put(text("dmarc"), list(vec![]));
            new_1.put(text("spf"), list(vec![]));
            new_1.put(text("dkim"), list(vec![]));
            new_1.done()
        };
        let mut m = Val::None;
        let mut each_2 = Each::of(world, &clauses).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let clause = thing_3;
            if world
                .is_true(&{
                    m = world
                        .call(
                            &world
                                .look_up("plugins.platforms.email.adapter:_AUTH_METHOD_RE")
                                .await?,
                            "match",
                            Args::new([clause.clone()]),
                        )
                        .await?;
                    m.clone()
                })
                .await?
            {
                world
                    .call(
                        &item(
                            world,
                            &results,
                            &world
                                .call(
                                    &world.call(&m, "group", Args::new([Val::Int(1)])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?,
                        "append",
                        Args::new([Val::tuple([
                            world
                                .call(
                                    &world.call(&m, "group", Args::new([Val::Int(2)])).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            call(
                                world,
                                "plugins.platforms.email.adapter:_auth_props",
                                Args::new([clause.clone()]),
                            )
                            .await?,
                        ])]),
                    )
                    .await?;
            }
        }
        let aligned = world.closure(
            "plugins.platforms.email.adapter:_verify_sender_authentication.<locals>.aligned",
            &[],
            verify_sender_authentication_aligned,
            vec![
                Param {
                    name: "props",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "names",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "required",
                    kind: "=",
                    default: Some(Val::Bool(true)),
                },
            ],
            &[("from_domain", &from_domain)],
        );
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &results, &text("dmarc")).await?]),
            )
            .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok(Val::tuple([
                Val::Bool(false),
                text("ambiguous dmarc result"),
            ]));
        }
        if {
            let mut found_4 = false;
            let mut each_6 = Each::of(world, &item(world, &results, &text("dmarc")).await?).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let r = part_8;
                let props = part_9;
                if ((equal(world, &r, &text("pass")).await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &aligned,
                                    "__call__",
                                    Args::new([props.clone(), Val::tuple([text("header.from")])])
                                        .with("required", Val::Bool(false)),
                                )
                                .await?,
                        )
                        .await?)
                {
                    found_4 = true;
                    break 'search_5;
                }
            }
            found_4
        } {
            return Ok(Val::tuple([Val::Bool(true), text("dmarc=pass")]));
        }
        let mut spf = Val::None;
        if (equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &results, &text("spf")).await?]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?)
            && (equal(
                world,
                &item(
                    world,
                    &{
                        spf = item(
                            world,
                            &item(world, &results, &text("spf")).await?,
                            &Val::Int(0),
                        )
                        .await?;
                        spf.clone()
                    },
                    &Val::Int(0),
                )
                .await?,
                &text("pass"),
            )
            .await?)
            && world
                .is_true(
                    &world
                        .call(
                            &aligned,
                            "__call__",
                            Args::new([
                                item(world, &spf, &Val::Int(1)).await?,
                                Val::tuple([
                                    text("smtp.mailfrom"),
                                    text("smtp.from"),
                                    text("envelope-from"),
                                ]),
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::tuple([Val::Bool(true), text("spf=pass aligned")]));
        }
        if {
            let mut found_10 = false;
            let mut each_12 = Each::of(world, &item(world, &results, &text("dkim")).await?).await?;
            'search_11: while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                let r = part_14;
                let props = part_15;
                if ((equal(world, &r, &text("pass")).await?)
                    && world
                        .is_true(
                            &world
                                .call(
                                    &aligned,
                                    "__call__",
                                    Args::new([
                                        props.clone(),
                                        if {
                                            let mut found_16 = false;
                                            let mut each_18 = Each::of(world, &props).await?;
                                            'search_17: while let Some(thing_19) =
                                                each_18.next(world).await?
                                            {
                                                let [part_20, part_21] =
                                                    unpack(world, &thing_19).await?;
                                                let p = part_20;
                                                let _unused = part_21;
                                                if (equal(world, &p, &text("header.d")).await?) {
                                                    found_16 = true;
                                                    break 'search_17;
                                                }
                                            }
                                            found_16
                                        } {
                                            Val::tuple([text("header.d")])
                                        } else {
                                            Val::tuple([text("header.from")])
                                        },
                                    ]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    found_10 = true;
                    break 'search_11;
                }
            }
            found_10
        } {
            return Ok(Val::tuple([Val::Bool(true), text("dkim=pass aligned")]));
        }
        Ok(Val::tuple([Val::Bool(false), {
            let mut shown_22 = String::new();
            shown_22.push_str("authentication failed (");
            shown_22 += &shown(
                world,
                &item(
                    world,
                    &trusted,
                    &slice(world, Val::None, Val::Int(120), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_22.push_str(")");
            Val::from(shown_22)
        }]))
    })
}

/// `plugins.platforms.email.adapter:_verify_sender_authentication.<locals>.aligned`
fn verify_sender_authentication_aligned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let props = locals.take("props");
        let names = locals.take("names");
        let required = locals.take("required");
        let from_domain = locals.shared("from_domain");
        let domains = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &props).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let p = part_4;
                let v = part_5;
                if !(contains(world, &names, &p).await?) {
                    continue;
                }
                all_1.push(
                    call(
                        world,
                        "plugins.platforms.email.adapter:_domain_of",
                        Args::new([v.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        Ok({
            let first_10 = {
                let first_11 = call(world, "builtins:bool", Args::new([domains.clone()])).await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    Val::Bool(!world.is_true(&required).await?)
                }
            };
            if world.is_true(&first_10).await? {
                Val::Bool({
                    let mut found_6 = true;
                    let mut each_8 = Each::of(world, &domains).await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let d = thing_9;
                        if !(world
                            .is_true(
                                &call(
                                    world,
                                    "plugins.platforms.email.adapter:_domains_aligned",
                                    Args::new([d.clone(), from_domain.get()]),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            found_6 = false;
                            break 'search_7;
                        }
                    }
                    found_6
                })
            } else {
                first_10
            }
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.email.adapter:_verify_sender_authentication",
    verify_sender_authentication
)];
