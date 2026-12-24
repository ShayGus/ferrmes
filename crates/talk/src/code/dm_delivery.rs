//! `bots.dm_delivery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `bots.dm_delivery:_default_home`
fn default_home(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_process_hermes_home = world
            .look_up("hermes_constants:get_process_hermes_home")
            .await?;
        call(
            world,
            "builtins:str",
            Args::new([world
                .call(&get_process_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `bots.dm_delivery:_resolve_local_name`
fn resolve_local_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let roster = locals.take("roster");
        let root = locals.take("root");
        let mut want = world
            .call(
                &world.call(&target, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&want).await? {
            return Ok(Val::None);
        }
        let profile_for_handle = world
            .look_up("bots.roster_probe:_profile_for_handle")
            .await?;
        want = world
            .call(
                &profile_for_handle,
                "__call__",
                Args::new([want.clone(), roster.clone()]),
            )
            .await?;
        let exact = {
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &roster).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if !(equal(
                    world,
                    &world.call(&name, "lower", Args::default()).await?,
                    &want,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(name.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if !exact.is_none() || root.is_none() {
            return Ok(exact.clone());
        }
        let alias_forms = world.look_up("bots.roster_probe:alias_forms").await?;
        let local_alias_map = world.look_up("bots.roster_probe:local_alias_map").await?;
        let aliases = world
            .call(&local_alias_map, "__call__", Args::new([root.clone()]))
            .await?;
        let hits = world
            .call(
                &call(world, "builtins:set", Args::default()).await?,
                "union",
                Args::default()
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(
                                    world,
                                    &op(
                                        world,
                                        Op::Or,
                                        &world
                                            .call(
                                                &alias_forms,
                                                "__call__",
                                                Args::new([want.clone()]),
                                            )
                                            .await?,
                                        &set(world, vec![want.clone()]).await?,
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let form = thing_7;
                                    all_5.push(
                                        world
                                            .call(
                                                &aliases,
                                                "get",
                                                Args::new([
                                                    form.clone(),
                                                    call(world, "builtins:set", Args::default())
                                                        .await?,
                                                ]),
                                            )
                                            .await?,
                                    );
                                }
                                all_5
                            }))
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await?;
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([hits.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                call(
                    world,
                    "builtins:next",
                    Args::new([call(world, "builtins:iter", Args::new([hits.clone()])).await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `bots.dm_delivery:_local_claims`
fn local_claims(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let roster = locals.take("roster");
        let root = locals.take("root");
        let exact = call(
            world,
            "bots.dm_delivery:_resolve_local_name",
            Args::new([target.clone(), roster.clone()]),
        )
        .await?;
        if !exact.is_none() {
            return set(world, vec![exact.clone()]).await;
        }
        let alias_forms = world.look_up("bots.roster_probe:alias_forms").await?;
        let local_alias_map = world.look_up("bots.roster_probe:local_alias_map").await?;
        let want = world
            .call(
                &world.call(&target, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let aliases = world
            .call(&local_alias_map, "__call__", Args::new([root.clone()]))
            .await?;
        world
            .call(
                &call(world, "builtins:set", Args::default()).await?,
                "union",
                Args::default()
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(
                                    world,
                                    &op(
                                        world,
                                        Op::Or,
                                        &world
                                            .call(
                                                &alias_forms,
                                                "__call__",
                                                Args::new([want.clone()]),
                                            )
                                            .await?,
                                        &set(world, vec![want.clone()]).await?,
                                    )
                                    .await?,
                                )
                                .await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let form = thing_3;
                                    all_1.push(
                                        world
                                            .call(
                                                &aliases,
                                                "get",
                                                Args::new([
                                                    form.clone(),
                                                    call(world, "builtins:set", Args::default())
                                                        .await?,
                                                ]),
                                            )
                                            .await?,
                                    );
                                }
                                all_1
                            }))
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `bots.dm_delivery:_err`
fn err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let roster = locals.take("roster");
        let peers = locals.take("peers");
        let classify_agent_error = world
            .look_up("bots.failure_reasons:classify_agent_error")
            .await?;
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("error"), message.clone());
            new_1.put(
                text("reason"),
                world
                    .call(
                        &classify_agent_error,
                        "__call__",
                        Args::new([message.clone()]),
                    )
                    .await?,
            );
            new_1.done()
        };
        if !roster.is_none() {
            put_item(world, &payload, &text("teammates"), roster.clone()).await?;
        }
        if !peers.is_none() {
            put_item(world, &payload, &text("peers"), peers.clone()).await?;
        }
        call(world, "json:dumps", Args::new([payload.clone()])).await
    })
}

/// `bots.dm_delivery:Sender.roster_err`
fn sender_roster_err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        call(
            world,
            "bots.dm_delivery:_err",
            Args::new([msg.clone()])
                .with("roster", world.get(&this, "teammates").await?)
                .with("peers", world.get(&this, "peers").await?),
        )
        .await
    })
}

/// `bots.dm_delivery:_dispatch`
fn dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw_target = locals.take("raw_target");
        let content = locals.take("content");
        let sender = locals.take("sender");
        let wake = locals.take("wake");
        let handle = world.look_up("bots.roster_probe:_handle").await?;
        let self_profile_name = world.look_up("bots.roster_probe:_profile_name").await?;
        let hermes_cli = world.look_up("bots.relay:_hermes_cli").await?;
        let [part_1, part_2, part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.get(&sender, "root").await?,
                world.get(&sender, "me").await?,
                world.get(&sender, "roster_homes").await?,
                world.get(&sender, "peers").await?,
            ]),
        )
        .await?;
        let root = part_1;
        let me = part_2;
        let roster_homes = part_3;
        let peers = part_4;
        let roster = call(world, "builtins:list", Args::new([roster_homes.clone()])).await?;
        let delivery = call(
            world,
            "builtins:dict",
            Args::default()
                .with("task_id", world.get(&sender, "task_id").await?)
                .with("agent", world.get(&sender, "agent").await?)
                .with("wake", wake.clone()),
        )
        .await?;
        let author = {
            let new_5 = NewDict::default();
            new_5.put(text("id"), {
                let mut shown_6 = String::new();
                shown_6.push_str("bot:");
                shown_6 += &shown(world, &me, ' ', "").await?;
                Val::from(shown_6)
            });
            new_5.put(
                text("name"),
                world
                    .call(&handle, "__call__", Args::new([me.clone(), roster.clone()]))
                    .await?,
            );
            new_5.put(text("is_bot"), Val::Bool(true));
            new_5
                .all(&world.get(&sender, "chain").await?, world)
                .await?;
            new_5.done()
        };
        let peer_match = world
            .call(
                &world.look_up("bots.dm_delivery:_PEER_TARGET_RE").await?,
                "match",
                Args::new([raw_target.clone()]),
            )
            .await?;
        if world.is_true(&peer_match).await?
            || (contains(
                world,
                &peers,
                &world.call(&raw_target, "lower", Args::default()).await?,
            )
            .await?)
        {
            let [part_7, part_8] = unpack(
                world,
                &if world.is_true(&peer_match).await? {
                    world.call(&peer_match, "groups", Args::default()).await?
                } else {
                    Val::tuple([
                        world.call(&raw_target, "lower", Args::default()).await?,
                        Val::None,
                    ])
                },
            )
            .await?;
            let peer_name = part_7;
            let peer_profile = part_8;
            if !contains(world, &peers, &peer_name).await? {
                return world
                    .call(
                        &sender,
                        "roster_err",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("No registered peer named '");
                            shown_9 += &shown(world, &peer_name, ' ', "").await?;
                            shown_9.push_str("'.");
                            Val::from(shown_9)
                        }]),
                    )
                    .await;
            }
            let claims = if peer_match.is_none() {
                op(
                    world,
                    Op::Sub,
                    &call(
                        world,
                        "bots.dm_delivery:_local_claims",
                        Args::new([raw_target.clone(), roster.clone(), root.clone()]),
                    )
                    .await?,
                    &set(world, vec![me.clone()]).await?,
                )
                .await?
            } else {
                call(world, "builtins:set", Args::default()).await?
            };
            if world.is_true(&claims).await? {
                let handles = call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(
                            world,
                            &world
                                .iterator(&list({
                                    let mut all_13 = Vec::new();
                                    let mut each_14 = Each::of(world, &claims).await?;
                                    while let Some(thing_15) = each_14.next(world).await? {
                                        let n = thing_15;
                                        all_13.push(
                                            world
                                                .call(
                                                    &handle,
                                                    "__call__",
                                                    Args::new([n.clone(), roster.clone()]),
                                                )
                                                .await?,
                                        );
                                    }
                                    all_13
                                }))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let h = thing_12;
                            if !(!contains(
                                world,
                                &peers,
                                &world.call(&h, "lower", Args::default()).await?,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_10.push(h.clone());
                        }
                        all_10
                    })]),
                )
                .await?;
                let local = if world.is_true(&handles).await? {
                    world
                        .call(
                            &text(" or "),
                            "join",
                            Args::new([list({
                                let mut all_16 = Vec::new();
                                let mut each_17 = Each::of(world, &handles).await?;
                                while let Some(thing_18) = each_17.next(world).await? {
                                    let h = thing_18;
                                    all_16.push({
                                        let mut shown_19 = String::new();
                                        shown_19.push_str("@");
                                        shown_19 += &shown(world, &h, ' ', "").await?;
                                        Val::from(shown_19)
                                    });
                                }
                                all_16
                            })]),
                        )
                        .await?
                } else {
                    text("a friendly name of the local bot that no peer uses")
                };
                return world.call(&sender, "roster_err", Args::new([{ let mut shown_20 = String::new();
shown_20.push_str("'");
shown_20 += &shown(world, &raw_target, ' ', "").await?;
shown_20.push_str("' is ambiguous: it names both a local profile and a registered peer. Use '");
shown_20 += &shown(world, &peer_name, ' ', "").await?;
shown_20.push_str("/<agent>' for the peer, or ");
shown_20 += &shown(world, &local, ' ', "").await?;
shown_20.push_str(" to reach it on this install.");
Val::from(shown_20) }])).await;
            }
            let dm_target = if world.is_true(&peer_profile).await? {
                {
                    let mut shown_21 = String::new();
                    shown_21 += &shown(world, &peer_name, ' ', "").await?;
                    shown_21.push_str("/");
                    shown_21 += &shown(world, &peer_profile, ' ', "").await?;
                    Val::from(shown_21)
                }
            } else {
                peer_name.clone()
            };
            let bot_author_id = world.look_up("agent.turn_author:bot_author_id").await?;
            let local_origin = world.look_up("agent.turn_author:local_origin").await?;
            let peer_author = {
                let new_22 = NewDict::default();
                new_22.all(&author, world).await?;
                new_22.put(
                    text("id"),
                    world
                        .call(
                            &bot_author_id,
                            "__call__",
                            Args::new([
                                me.clone(),
                                world
                                    .call(&local_origin, "__call__", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                );
                new_22.done()
            };
            return call(
                world,
                "bots.dm_delivery:_start_delivery",
                Args::new([
                    list(vec![
                        world.call(&hermes_cli, "__call__", Args::default()).await?,
                        text("-p"),
                        world
                            .call(&self_profile_name, "__call__", Args::new([root.clone()]))
                            .await?,
                        text("peer"),
                        text("dm"),
                        dm_target.clone(),
                    ]),
                    content.clone(),
                    {
                        let mut shown_23 = String::new();
                        shown_23.push_str("@");
                        shown_23 += &shown(
                            world,
                            &{
                                let first_24 = peer_profile.clone();
                                if world.is_true(&first_24).await? {
                                    first_24
                                } else {
                                    peer_name.clone()
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_23.push_str(" on peer '");
                        shown_23 += &shown(world, &peer_name, ' ', "").await?;
                        shown_23.push_str("'");
                        Val::from(shown_23)
                    },
                ])
                .with("stdin_file", Val::Bool(true))
                .with("author", peer_author.clone())
                .all_named(&delivery, world)
                .await?,
            )
            .await;
        }
        let mut relayed = Val::None;
        if contains(
            world,
            &world
                .call(
                    &world.call(&raw_target, "strip", Args::default()).await?,
                    "lstrip",
                    Args::new([text("@")]),
                )
                .await?,
            &text("@"),
        )
        .await?
        {
            relayed = call(
                world,
                "bots.dm_delivery:_try_relay_delivery",
                Args::new([
                    call(
                        world,
                        "bots.dm_delivery:Path",
                        Args::new([world.get(&sender, "home").await?]),
                    )
                    .await?,
                    raw_target.clone(),
                    content.clone(),
                    me.clone(),
                ])
                .all_named(&delivery, world)
                .await?,
            )
            .await?;
            if !relayed.is_none() {
                return Ok(relayed.clone());
            }
        }
        let resolved = call(
            world,
            "bots.dm_delivery:_resolve_local_name",
            Args::new([raw_target.clone(), roster.clone(), root.clone()]),
        )
        .await?;
        let is_local_shape = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world.look_up("bots.dm_delivery:_LOCAL_TARGET_RE").await?,
                    "match",
                    Args::new([raw_target.clone()]),
                )
                .await?]),
        )
        .await?;
        if resolved.is_none()
            && !world.is_true(&is_local_shape).await?
            && (!contains(world, &raw_target, &text("@")).await?)
        {
            return world
                .call(
                    &sender,
                    "roster_err",
                    Args::new([{
                        let mut shown_25 = String::new();
                        shown_25.push_str("Invalid target: ");
                        shown_25 += &shown(world, &raw_target, 'r', "").await?;
                        shown_25.push_str(".");
                        Val::from(shown_25)
                    }]),
                )
                .await;
        }
        if resolved.is_none() || (equal(world, &resolved, &me).await?) {
            relayed = call(
                world,
                "bots.dm_delivery:_try_relay_delivery",
                Args::new([
                    call(
                        world,
                        "bots.dm_delivery:Path",
                        Args::new([world.get(&sender, "home").await?]),
                    )
                    .await?,
                    raw_target.clone(),
                    content.clone(),
                    me.clone(),
                ])
                .all_named(&delivery, world)
                .await?,
            )
            .await?;
            if !relayed.is_none() {
                return Ok(relayed.clone());
            }
            if equal(world, &resolved, &me).await? {
                return call(
                    world,
                    "bots.dm_delivery:_err",
                    Args::new([text(
                        "You can't message yourself. Pick a teammate from the roster.",
                    )]),
                )
                .await;
            }
            return world.call(&sender, "roster_err", Args::new([{ let mut shown_26 = String::new();
shown_26.push_str("No teammate named '");
shown_26 += &shown(world, &raw_target, ' ', "").await?;
shown_26.push_str("' on this install, on a connected machine, or on a registered peer. Pick a name from the roster (roles are listed in your system prompt).");
Val::from(shown_26) }])).await;
        }
        if equal(
            world,
            &world
                .call(
                    &{
                        let first_28 = call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&sender, "agent").await?,
                                text("_turn_author"),
                                Val::None,
                            ]),
                        )
                        .await?;
                        if world.is_true(&first_28).await? {
                            first_28
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("id")]),
                )
                .await?,
            &{
                let mut shown_29 = String::new();
                shown_29.push_str("bot:");
                shown_29 += &shown(world, &resolved, ' ', "").await?;
                Val::from(shown_29)
            },
        )
        .await?
        {
            return call(world, "bots.dm_delivery:_err", Args::new([{ let mut shown_27 = String::new();
shown_27.push_str("@");
shown_27 += &shown(world, &world.call(&handle, "__call__", Args::new([resolved.clone(), roster.clone()])).await?, ' ', "").await?;
shown_27.push_str(" messaged you this turn and your final response already goes back to them: put your reply in it instead of messaging them. Do not retry.");
Val::from(shown_27) }])).await;
        }
        call(
            world,
            "bots.dm_delivery:_start_delivery",
            Args::new([
                list(vec![
                    world.call(&hermes_cli, "__call__", Args::default()).await?,
                    text("-p"),
                    resolved.clone(),
                ]),
                content.clone(),
                {
                    let mut shown_30 = String::new();
                    shown_30.push_str("@");
                    shown_30 += &shown(
                        world,
                        &world
                            .call(
                                &handle,
                                "__call__",
                                Args::new([resolved.clone(), roster.clone()]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_30)
                },
            ])
            .with("stdin_file", Val::Bool(false))
            .with("profile_home", item(world, &roster_homes, &resolved).await?)
            .with("author", author.clone())
            .all_named(&delivery, world)
            .await?,
        )
        .await
    })
}

/// `bots.dm_delivery:_try_relay_delivery`
fn try_relay_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let raw_target = locals.take("raw_target");
        let content = locals.take("content");
        let me = locals.take("me");
        let task_id = locals.take("task_id");
        let agent = locals.take("agent");
        let wake = locals.take("wake");
        let mut done_1 = block(async {
let handle = world.look_up("bots.roster_probe:_handle").await?;
let hermes_root = world.look_up("bots.roster_probe:_hermes_root").await?;
let roster = world.look_up("bots.roster_probe:_roster").await?;
let local_taken_forms = world.look_up("bots.roster_probe:local_taken_forms").await?;
let enveloperefusederror = world.look_up("bots.relay:EnvelopeRefusedError").await?;
let enqueue_envelope = world.look_up("bots.relay:enqueue_envelope").await?;
let read_remote_roster = world.look_up("bots.relay:read_remote_roster").await?;
let remote_target_forms = world.look_up("bots.relay:remote_target_forms").await?;
let remote_target_matches = world.look_up("bots.relay:remote_target_matches").await?;
let resolve_remote_target = world.look_up("bots.relay:resolve_remote_target").await?;
let waiter_command = world.look_up("bots.relay:waiter_command").await?;
let roster_2 = world.call(&read_remote_roster, "__call__", Args::new([root.clone()])).await?;
let match_ = if world.is_true(&roster_2).await? { world.call(&resolve_remote_target, "__call__", Args::new([raw_target.clone(), roster_2.clone()])).await? } else { Val::None };
if match_.is_none() {
return Ok(Flow::Return(Val::None));
}
if equal(world, &match_, &text("ambiguous")).await? {
let matched = world.call(&remote_target_matches, "__call__", Args::new([raw_target.clone(), roster_2.clone()])).await?;
let forms = call(world, "builtins:dict", Args::new([call(world, "builtins:zip", Args::new([call(world, "builtins:map", Args::new([world.name("builtins:id")?, roster_2.clone()])).await?, world.call(&remote_target_forms, "__call__", Args::new([roster_2.clone(), world.call(&local_taken_forms, "__call__", Args::new([root.clone()])).await?])).await?])).await?])).await?;
let usable = list({ let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.iterator(&list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &matched).await?;
while let Some(thing_7) = each_6.next(world).await? {
let row = thing_7;
all_5.push(Val::tuple([item(world, &forms, &call(world, "builtins:id", Args::new([row.clone()])).await?).await?, row.clone()]));
}
all_5 })).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let [part_8, part_9] = unpack(world, &thing_4).await?;
let form = part_8;
let row = part_9;
if !(is_same(&world.call(&resolve_remote_target, "__call__", Args::new([form.clone(), roster_2.clone()])).await?, &row)) { continue; }
all_2.push(form.clone());
}
all_2 });
if ordered(world, &call(world, "builtins:len", Args::new([usable.clone()])).await?, &call(world, "builtins:len", Args::new([matched.clone()])).await?, std::cmp::Ordering::is_lt).await? {
let offer = if world.is_true(&usable).await? { { let mut shown_10 = String::new();
shown_10.push_str(" Others it matches: ");
shown_10 += &shown(world, &world.call(&text(", "), "join", Args::new([usable.clone()])).await?, ' ', "").await?;
shown_10.push_str(".");
Val::from(shown_10) } } else { text("") };
return Ok(Flow::Return(call(world, "bots.dm_delivery:_err", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("'");
shown_11 += &shown(world, &raw_target, ' ', "").await?;
shown_11.push_str("' matches bots that more than one Desktop publishes under the same connection, with no name that tells them apart. Give one of them a different name in Bot Mode and address it by that name.");
shown_11 += &shown(world, &offer, ' ', "").await?;
Val::from(shown_11) }])).await?));
}
return Ok(Flow::Return(call(world, "bots.dm_delivery:_err", Args::new([{ let mut shown_12 = String::new();
shown_12.push_str("'");
shown_12 += &shown(world, &raw_target, ' ', "").await?;
shown_12.push_str("' exists on several connected machines — disambiguate with one of: ");
shown_12 += &shown(world, &world.call(&text(", "), "join", Args::new([usable.clone()])).await?, ' ', "").await?;
shown_12.push_str(".");
Val::from(shown_12) }])).await?));
}
let mut envelope = Val::None;
let mut done_13 = block(async {
envelope = world.call(&enqueue_envelope, "__call__", Args::new([root.clone()]).with("target", match_.clone()).with("message", content.clone()).with("sender_profile", me.clone()).with("sender_handle", world.call(&handle, "__call__", Args::new([me.clone(), list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &world.call(&roster, "__call__", Args::new([world.call(&hermes_root, "__call__", Args::new([root.clone()])).await?])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let [part_17, part_18] = unpack(world, &thing_16).await?;
let n = part_17;
let _d = part_18;
all_14.push(n.clone());
}
all_14 })])).await?)).await?;
Ok(Flow::Next)
}).await;
if let Err(error_19) = &done_13 {
let error_19 = error_19.clone();
if takes(world, &error_19, &enveloperefusederror).await? {
let exc = Val::from(error_19.clone());
done_13 = block(async {
return Ok(Flow::Return(call(world, "json:dumps", Args::new([{ let new_20 = NewDict::default();
new_20.put(text("error"), call(world, "builtins:str", Args::new([exc.clone()])).await?);
new_20.put(text("reason"), world.get(&exc, "reason").await?);
new_20.done() }])).await?));
}).await;
}
}
match done_13? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let label = { let mut shown_21 = String::new();
shown_21.push_str("@");
shown_21 += &shown(world, &item(world, &match_, &text("handle")).await?, ' ', "").await?;
shown_21.push_str(" on ");
shown_21 += &shown(world, &{ let first_22 = item(world, &match_, &text("connection_label")).await?;
if world.is_true(&first_22).await? { first_22 } else { item(world, &match_, &text("connection_id")).await? } }, ' ', "").await?;
Val::from(shown_21) };
if equal(world, &wake, &text("none")).await? {
return Ok(Flow::Return(call(world, "json:dumps", Args::new([{ let new_23 = NewDict::default();
new_23.put(text("status"), text("queued"));
new_23.put(text("delivery_id"), item(world, &envelope, &text("id")).await?);
new_23.put(text("to"), label.clone());
new_23.put(text("expects_reply"), Val::Bool(false));
new_23.put(text("detail"), world.look_up("bots.dm_delivery:_NOTIFY_ONLY_DETAIL").await?);
new_23.done() }])).await?));
}
let raw = call(world, "bots.dm_delivery:_spawn_delivery", Args::new([world.call(&waiter_command, "__call__", Args::new([root.clone(), envelope.clone()])).await?, label.clone()]).with("delivery_id", item(world, &envelope, &text("id")).await?).with("task_id", task_id.clone()).with("agent", agent.clone()).with("wake", wake.clone())).await?;
let waiter_error = world.call(&call(world, "json:loads", Args::new([raw.clone()])).await?, "get", Args::new([text("error")])).await?;
if !world.is_true(&waiter_error).await? {
return Ok(Flow::Return(raw.clone()));
}
return Ok(Flow::Return(call(world, "json:dumps", Args::new([{ let new_24 = NewDict::default();
new_24.put(text("status"), text("queued"));
new_24.put(text("delivery_id"), item(world, &envelope, &text("id")).await?);
new_24.put(text("to"), label.clone());
new_24.put(text("notification_error"), waiter_error.clone());
new_24.put(text("detail"), { let mut shown_25 = String::new();
shown_25.push_str("Message queued for ");
shown_25 += &shown(world, &label, ' ', "").await?;
shown_25.push_str("; the relay delivers it on its own, but the reply waiter did not start, so the reply will NOT wake you. Do NOT resend.");
Val::from(shown_25) });
new_24.done() }])).await?));
}).await;
        if let Err(error_26) = &done_1 {
            let error_26 = error_26.clone();
            if takes(world, &error_26, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("bots.dm_delivery:logger").await?,
                            "debug",
                            Args::new([text("relay delivery attempt failed")])
                                .with("exc_info", error_26.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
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

/// `bots.dm_delivery:_unlink_dm_file`
fn unlink_dm_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(world, "os:unlink", Args::new([path.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.dm_delivery:_write_dm_file`
fn write_dm_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let content = locals.take("content");
        call(
            world,
            "bots.dm_delivery:cleanup_bot_dm_cache",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "tempfile:mkstemp",
                Args::default()
                    .with("prefix", text("dm-"))
                    .with("suffix", text(".txt"))
                    .with(
                        "dir",
                        call(world, "bots.dm_delivery:_dm_dir", Args::default()).await?,
                    )
                    .with("text", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        let fd = part_1;
        let path = part_2;
        let mut done_3 = block(async {
            let scope_4 = call(
                world,
                "os:fdopen",
                Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
            )
            .await?;
            let entered_6 = enter(world, &scope_4).await?;
            let done_5 = block(async {
                let f = entered_6;
                world
                    .call(&f, "write", Args::new([content.clone()]))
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
        if let Err(error_7) = &done_3 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                done_3 = block(async {
                    let scope_8 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_8).await?;
                    let done_9 = block(async {
                        call(world, "os:close", Args::new([fd.clone()])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_8, done_9).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    call(
                        world,
                        "bots.dm_delivery:_unlink_dm_file",
                        Args::new([path.clone()]),
                    )
                    .await?;
                    return Err(error_7.clone());
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(path.clone())
    })
}

/// `bots.dm_delivery:_live_intent_file`
fn live_intent_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &call(world, "os:fspath", Args::new([dm_file.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(".live.json");
            Val::from(shown_1)
        })
    })
}

/// `bots.dm_delivery:_dm_delivery_id`
fn dm_delivery_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([world
                                    .call(
                                        &call(
                                            world,
                                            "bots.dm_delivery:Path",
                                            Args::new([dm_file.clone()]),
                                        )
                                        .await?,
                                        "resolve",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `bots.dm_delivery:LiveTargetHeldError.__init__`
fn live_target_held_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut refusal = locals.take("refusal");
        refusal = {
            let first_1 = refusal.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let surface = world
            .call(&refusal, "get", Args::new([text("holder_surface")]))
            .await?;
        world
            .set(
                &this,
                "surface",
                if world
                    .is_instance(&surface, &world.name("builtins:str")?)
                    .await?
                    && world.is_true(&surface).await?
                {
                    surface.clone()
                } else {
                    Val::None
                },
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("bots.dm_delivery:LiveTargetHeldError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([world
                    .call(&this, "_describe", Args::new([refusal.clone()]))
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `bots.dm_delivery:LiveTargetHeldError._describe`
fn live_target_held_error_describe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let refusal = locals.take("refusal");
        if !(world.is_true(&world.get(&this, "surface").await?).await?) {
            return Ok(text("Bot Chat is held by another session writer"));
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&refusal, "get", Args::new([text("holder_pid")]))
                    .await?,
                world
                    .call(&refusal, "get", Args::new([text("holder_age_minutes")]))
                    .await?,
            ]),
        )
        .await?;
        let pid = part_1;
        let age = part_2;
        let named = world
            .call(
                &text(", "),
                "join",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &Val::tuple([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("a ");
                                shown_6 +=
                                    &shown(world, &world.get(&this, "surface").await?, ' ', "")
                                        .await?;
                                shown_6.push_str(" session");
                                Val::from(shown_6)
                            },
                            if (is_same(
                                &call(world, "builtins:type", Args::new([pid.clone()])).await?,
                                &world.name("builtins:int")?,
                            )) && (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt)
                                .await?)
                            {
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str("pid ");
                                    shown_7 += &shown(world, &pid, ' ', "").await?;
                                    Val::from(shown_7)
                                }
                            } else {
                                text("")
                            },
                            if is_same(
                                &call(world, "builtins:type", Args::new([age.clone()])).await?,
                                &world.name("builtins:int")?,
                            ) {
                                {
                                    let mut shown_8 = String::new();
                                    shown_8.push_str("open ");
                                    shown_8 += &shown(world, &age, ' ', "").await?;
                                    shown_8.push_str(" min");
                                    Val::from(shown_8)
                                }
                            } else {
                                text("")
                            },
                        ]),
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let part = thing_5;
                        if !world.is_true(&part).await? {
                            continue;
                        }
                        all_3.push(part.clone());
                    }
                    all_3
                })]),
            )
            .await?;
        Ok({
            let mut shown_9 = String::new();
            shown_9.push_str("Bot Chat is held by another session writer (");
            shown_9 += &shown(world, &named, ' ', "").await?;
            shown_9.push_str(")");
            Val::from(shown_9)
        })
    })
}

/// `bots.dm_delivery:LiveTargetHeldError.resend`
fn live_target_held_error_resend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if world.is_true(&world.get(&this, "surface").await?).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("after that ");
                    shown_1 += &shown(world, &world.get(&this, "surface").await?, ' ', "").await?;
                    shown_1.push_str(" session closes");
                    Val::from(shown_1)
                }
            } else {
                text("later")
            },
        )
    })
}

/// `bots.dm_delivery:LiveTargetHeldError.reason`
fn live_target_held_error_reason(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let held_not_sent = world.look_up("bots.failure_reasons:HELD_NOT_SENT").await?;
        Ok(held_not_sent.clone())
    })
}

/// `bots.dm_delivery:LiveTargetRegistryUnprovableError._describe`
fn live_target_registry_unprovable_error_describe(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "surface", Val::None).await?;
        Ok(text(
            "Hermes could not read its active-session registry, so it cannot rule out another writer on Bot Chat",
        ))
    })
}

/// `bots.dm_delivery:LiveTargetRegistryUnprovableError.reason`
fn live_target_registry_unprovable_error_reason(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let coordination_unavailable = world
            .look_up("bots.failure_reasons:COORDINATION_UNAVAILABLE")
            .await?;
        Ok(coordination_unavailable.clone())
    })
}

/// `bots.dm_delivery:_held_error`
fn held_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let refusal = locals.take("refusal");
        let unprovable = Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &{
                            let first_1 = refusal.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("field")]),
                    )
                    .await?,
                &text("session_registry"),
            )
            .await?,
        );
        world
            .call(
                &if world.is_true(&unprovable).await? {
                    world
                        .look_up("bots.dm_delivery:LiveTargetRegistryUnprovableError")
                        .await?
                } else {
                    world
                        .look_up("bots.dm_delivery:LiveTargetHeldError")
                        .await?
                },
                "__call__",
                Args::new([refusal.clone()]),
            )
            .await
    })
}

/// `bots.dm_delivery:_unavailable_payload`
fn unavailable_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        let exc = locals.take("exc");
        call(
            world,
            "json:dumps",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("reason"), world.get(&exc, "reason").await?);
                new_1.put(
                    text("delivery_id"),
                    call(
                        world,
                        "bots.dm_delivery:_dm_delivery_id",
                        Args::new([dm_file.clone()]),
                    )
                    .await?,
                );
                new_1.put(text("error"), {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &exc, ' ', "").await?;
                    shown_2.push_str(" — the message was NOT sent; it is safe to resend ");
                    shown_2 += &shown(world, &world.get(&exc, "resend").await?, ' ', "").await?;
                    shown_2.push_str(".");
                    Val::from(shown_2)
                });
                new_1.done()
            }]),
        )
        .await
    })
}

/// `bots.dm_delivery:_settled_no_send`
fn settled_no_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        let exc = locals.take("exc");
        let left = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                call(
                    world,
                    "bots.dm_delivery:_live_intent_file",
                    Args::new([dm_file.clone()]),
                )
                .await?,
                dm_file.clone(),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            call(
                world,
                "bots.dm_delivery:_unlink_dm_file",
                Args::new([path.clone()]),
            )
            .await?;
            if world
                .is_true(&call(world, "posixpath:lexists", Args::new([path.clone()])).await?)
                .await?
            {
                world
                    .call(&left, "append", Args::new([path.clone()]))
                    .await?;
            }
        }
        if world.is_true(&left).await? {
            return call(
                world,
                "bots.dm_delivery:_live_outcome_unknown",
                Args::new([dm_file.clone(), {
                    let mut shown_3 = String::new();
                    shown_3.push_str("could not remove ");
                    shown_3 +=
                        &shown(world, &item(world, &left, &Val::Int(0)).await?, ' ', "").await?;
                    Val::from(shown_3)
                }]),
            )
            .await;
        }
        call(
            world,
            "bots.dm_delivery:_unavailable_payload",
            Args::new([dm_file.clone(), exc.clone()]),
        )
        .await
    })
}

/// `bots.dm_delivery:_held_disposition`
fn held_disposition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let held_not_sent = world.look_up("bots.failure_reasons:HELD_NOT_SENT").await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([record.clone()])).await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(matches!(
                        world
                            .call(&record, "get", Args::new([text("refused")]))
                            .await?,
                        Val::Bool(true)
                    ));
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(&record, "get", Args::new([text("reason")]))
                                    .await?,
                                &held_not_sent,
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

/// `bots.dm_delivery:_admit_live_dm`
fn admit_live_dm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let dm_file = locals.take("dm_file");
        let author = locals.take("author");
        let predialerror = world.look_up("bots.live_delivery:PreDialError").await?;
        let deliver_to_live_owner = world
            .look_up("bots.live_delivery:deliver_to_live_owner")
            .await?;
        let find_canonical_live_owner = world
            .look_up("bots.live_delivery:find_canonical_live_owner")
            .await?;
        let read_delivery_result = world
            .look_up("bots.live_delivery:read_delivery_result")
            .await?;
        let fsync_directory = world.look_up("utils:fsync_directory").await?;
        let mut intent = Val::None;
        let intent_path = call(
            world,
            "bots.dm_delivery:Path",
            Args::new([call(
                world,
                "bots.dm_delivery:_live_intent_file",
                Args::new([dm_file.clone()]),
            )
            .await?]),
        )
        .await?;
        let mut pinned_now = Val::Bool(false);
        let mut exc = Val::None;
        if world
            .is_true(&world.call(&intent_path, "exists", Args::default()).await?)
            .await?
        {
            intent = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &intent_path,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
        } else {
            if !!profile_home.is_none() {
                return Err(raised(
                    world,
                    &call(world, "builtins:AssertionError", Args::default()).await?,
                )
                .await);
            }
            let mut owner = Val::None;
            let mut done_1 = block(async {
                owner = world
                    .call(
                        &find_canonical_live_owner,
                        "__call__",
                        Args::new([profile_home.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "bots.dm_delivery:LiveTargetUnavailableError",
                                Args::new([{
                                    let mut shown_3 = String::new();
                                    shown_3.push_str("canonical Bot Chat target is unavailable (");
                                    shown_3 += &shown(world, &exc, ' ', "").await?;
                                    shown_3.push_str(")");
                                    Val::from(shown_3)
                                }]),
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
            if owner.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "bots.dm_delivery:LiveTargetUnavailableError",
                        Args::new([text("canonical Bot Chat target is unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            intent = call(
                world,
                "builtins:dict",
                Args::default()
                    .with("owner", owner.clone())
                    .with(
                        "message",
                        world
                            .call(
                                &call(world, "bots.dm_delivery:Path", Args::new([dm_file.clone()]))
                                    .await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?,
                    )
                    .with(
                        "delivery_id",
                        call(
                            world,
                            "bots.dm_delivery:_dm_delivery_id",
                            Args::new([dm_file.clone()]),
                        )
                        .await?,
                    )
                    .all_named(
                        &if world.is_true(&author).await? {
                            {
                                let new_4 = NewDict::default();
                                new_4.put(text("author"), author.clone());
                                new_4.done()
                            }
                        } else {
                            NewDict::default().done()
                        },
                        world,
                    )
                    .await?,
            )
            .await?;
            let mut fd = Val::None;
            let mut done_5 = block(async {
                fd = call(
                    world,
                    "os:open",
                    Args::new([
                        intent_path.clone(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_CREAT").await?,
                                &world.look_up("os:O_EXCL").await?,
                            )
                            .await?,
                            &world.look_up("os:O_WRONLY").await?,
                        )
                        .await?,
                        Val::Int(384),
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:FileExistsError")?).await? {
                    done_5 = block(async {
                        intent = call(
                            world,
                            "json:loads",
                            Args::new([world
                                .call(
                                    &intent_path,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            } else if matches!(done_5, Ok(Flow::Next)) {
                done_5 = block(async {
                    let scope_7 = call(
                        world,
                        "os:fdopen",
                        Args::new([fd.clone(), text("w")]).with("encoding", text("utf-8")),
                    )
                    .await?;
                    let entered_9 = enter(world, &scope_7).await?;
                    let done_8 = block(async {
                        let stream = entered_9;
                        call(
                            world,
                            "json:dump",
                            Args::new([intent.clone(), stream.clone()]),
                        )
                        .await?;
                        world.call(&stream, "flush", Args::default()).await?;
                        call(
                            world,
                            "os:fsync",
                            Args::new([world.call(&stream, "fileno", Args::default()).await?]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_7, done_8).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    world
                        .call(
                            &fsync_directory,
                            "__call__",
                            Args::new([world.get(&intent_path, "parent").await?]),
                        )
                        .await?;
                    pinned_now = Val::Bool(true);
                    Ok(Flow::Next)
                })
                .await;
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let home = item(
            world,
            &item(world, &intent, &text("owner")).await?,
            &text("profile_home"),
        )
        .await?;
        let mut record = world
            .call(
                &read_delivery_result,
                "__call__",
                Args::new([
                    home.clone(),
                    item(world, &intent, &text("delivery_id")).await?,
                ]),
            )
            .await?;
        let mut refusal = Val::None;
        if record.is_none()
            || world
                .is_true(
                    &world
                        .call(
                            &item(world, &intent, &text("owner")).await?,
                            "get",
                            Args::new([text("canonical")]),
                        )
                        .await?,
                )
                .await?
        {
            let gatewayrpcerror = world
                .look_up("hermes_cli.gateway_client:GatewayRPCError")
                .await?;
            let held_not_sent = world.look_up("bots.failure_reasons:HELD_NOT_SENT").await?;
            let settle_held_delivery = world
                .look_up("bots.live_delivery:settle_held_delivery")
                .await?;
            let identity = call(
                world,
                "builtins:dict",
                Args::default()
                    .with(
                        "delivery_id",
                        item(world, &intent, &text("delivery_id")).await?,
                    )
                    .with(
                        "author",
                        world
                            .call(&intent, "get", Args::new([text("author")]))
                            .await?,
                    ),
            )
            .await?;
            let mut done_10 = block(async {
                record = world
                    .call(
                        &deliver_to_live_owner,
                        "__call__",
                        Args::new([
                            home.clone(),
                            item(world, &intent, &text("owner")).await?,
                            item(world, &intent, &text("message")).await?,
                        ])
                        .all_named(&identity, world)
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &gatewayrpcerror).await? {
                    exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        if (!equal(
                            world,
                            &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            &held_not_sent,
                        )
                        .await?)
                            || (!matches!(
                                world
                                    .call(
                                        &world.get(&exc, "data").await?,
                                        "get",
                                        Args::new([text("admitted")])
                                    )
                                    .await?,
                                Val::Bool(false)
                            ))
                        {
                            return Err(error_11.clone());
                        }
                        refusal = world.get(&exc, "data").await?;
                        record = world
                            .call(
                                &settle_held_delivery,
                                "__call__",
                                Args::new([
                                    home.clone(),
                                    item(world, &intent, &text("owner")).await?,
                                    item(world, &intent, &text("message")).await?,
                                ])
                                .all_named(&identity, world)
                                .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                } else if takes(world, &error_11, &predialerror).await? {
                    exc = Val::from(error_11.clone());
                    done_10 = block(async {
                        if !world.is_true(&pinned_now).await? {
                            return Err(error_11.clone());
                        }
                        call(
                            world,
                            "bots.dm_delivery:_unlink_dm_file",
                            Args::new([call(
                                world,
                                "bots.dm_delivery:_live_intent_file",
                                Args::new([dm_file.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "bots.dm_delivery:LiveTargetUnavailableError",
                                Args::new([{
                                    let mut shown_12 = String::new();
                                    shown_12
                                        .push_str("live authority dial failed before admission (");
                                    shown_12 += &shown(world, &exc, ' ', "").await?;
                                    shown_12.push_str(")");
                                    Val::from(shown_12)
                                }]),
                            )
                            .await?,
                            &exc,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_10? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "bots.dm_delivery:_held_disposition",
                    Args::new([record.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "bots.dm_delivery:_held_error",
                    Args::new([refusal.clone()]),
                )
                .await?,
            )
            .await);
        }
        Ok(record.clone())
    })
}

/// `bots.dm_delivery:_wait_live_dm`
fn wait_live_dm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let delivery_id = locals.take("delivery_id");
        let dm_file = locals.take("dm_file");
        let runtime_offline = world
            .look_up("bots.failure_reasons:RUNTIME_OFFLINE")
            .await?;
        let await_delivery = world.look_up("bots.live_delivery:await_delivery").await?;
        let cancel_queued_delivery = world
            .look_up("bots.live_delivery:cancel_queued_delivery")
            .await?;
        let owner_holds_delivery = world
            .look_up("bots.live_delivery:owner_holds_delivery")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &world
                .look_up("bots.dm_delivery:_LIVE_WAIT_MAX_SECONDS")
                .await?,
        )
        .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(0), Val::Bool(false)])).await?;
        let mut missed = part_1;
        let mut unreachable = part_2;
        let mut record = Val::None;
        let mut held = Val::None;
        loop {
            record = world
                .call(
                    &await_delivery,
                    "__call__",
                    Args::new([
                        home.clone(),
                        delivery_id.clone(),
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                call(
                                    world,
                                    "builtins:min",
                                    Args::new([
                                        world
                                            .look_up("bots.dm_delivery:_LIVE_WAIT_SECONDS")
                                            .await?,
                                        op(
                                            world,
                                            Op::Sub,
                                            &deadline,
                                            &call(world, "time:monotonic", Args::default()).await?,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            if record.is_none()
                || (!contains(
                    world,
                    &Val::tuple([text("queued"), text("claimed")]),
                    &item(world, &record, &text("status")).await?,
                )
                .await?)
                || (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                break;
            }
            let mut done_3 = block(async {
                held = world
                    .call(
                        &owner_holds_delivery,
                        "__call__",
                        Args::new([home.clone(), record.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("bots.dm_delivery:logger").await?,
                                "debug",
                                Args::new([text("Could not check live DM owner")])
                                    .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        held = Val::None;
                        Ok(Flow::Next)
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
            unreachable = Val::Bool(held.is_none());
            if world.is_true(&held).await? {
                missed = Val::Int(0);
                continue;
            }
            if matches!(held.clone(), Val::Bool(false))
                && (equal(
                    world,
                    &item(world, &record, &text("status")).await?,
                    &text("queued"),
                )
                .await?)
            {
                record = world
                    .call(
                        &cancel_queued_delivery,
                        "__call__",
                        Args::new([home.clone(), delivery_id.clone()])
                            .with("error", text("Live Bot Chat owner is no longer available"))
                            .with("reason", runtime_offline.clone()),
                    )
                    .await?;
                if record.is_none()
                    || (!equal(
                        world,
                        &item(world, &record, &text("status")).await?,
                        &text("claimed"),
                    )
                    .await?)
                {
                    break;
                }
                missed = Val::Int(0);
                continue;
            }
            missed = change(world, Op::Add, &missed, &Val::Int(1)).await?;
            if ordered(world, &missed, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
                break;
            }
        }
        let status = if world.is_true(&record).await? {
            item(world, &record, &text("status")).await?
        } else {
            text("ambiguous")
        };
        let payload = {
            let new_5 = NewDict::default();
            let mut each_6 = Each::of(
                world,
                &Val::tuple([text("reply"), text("error"), text("reason")]),
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let key = thing_7;
                if !(world.is_true(&record).await?
                    && world
                        .is_true(&world.call(&record, "get", Args::new([key.clone()])).await?)
                        .await?)
                {
                    continue;
                }
                new_5.put(key.clone(), item(world, &record, &key).await?);
            }
            new_5.done()
        };
        world
            .call(
                &payload,
                "update",
                Args::default()
                    .with("status", status.clone())
                    .with("delivery_id", delivery_id.clone()),
            )
            .await?;
        if contains(
            world,
            &Val::tuple([text("queued"), text("claimed"), text("ambiguous")]),
            &status,
        )
        .await?
        {
            put_item(world, &payload, &text("detail"), text("Delivery remains pending or its outcome is unknown. Do not resend; receipt is retained.")).await?;
            let state = {
                let first_8 = call(
                    world,
                    "bots.dm_delivery:_live_target_state",
                    Args::new([dm_file.clone()]),
                )
                .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    if world.is_true(&unreachable).await? {
                        text("unreachable")
                    } else {
                        Val::None
                    }
                }
            };
            if world.is_true(&state).await? {
                put_item(world, &payload, &text("target_state"), state.clone()).await?;
            }
        } else if (equal(world, &status, &text("settled")).await?) && !dm_file.is_none() {
            call(
                world,
                "bots.dm_delivery:_unlink_dm_file",
                Args::new([call(
                    world,
                    "bots.dm_delivery:_live_intent_file",
                    Args::new([dm_file.clone()]),
                )
                .await?]),
            )
            .await?;
            call(
                world,
                "bots.dm_delivery:_unlink_dm_file",
                Args::new([call(world, "builtins:str", Args::new([dm_file.clone()])).await?]),
            )
            .await?;
        }
        let outcome_line = world.look_up("bots.dm_outcome:outcome_line").await?;
        let who = if equal(
            world,
            &world
                .get(
                    &call(world, "bots.dm_delivery:Path", Args::new([home.clone()])).await?,
                    "parent.name",
                )
                .await?,
            &text("profiles"),
        )
        .await?
        {
            {
                let mut shown_9 = String::new();
                shown_9.push_str("@");
                shown_9 += &shown(
                    world,
                    &world
                        .get(
                            &call(world, "bots.dm_delivery:Path", Args::new([home.clone()]))
                                .await?,
                            "name",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_9)
            }
        } else {
            text("Your teammate")
        };
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "json:dumps",
                Args::new([{
                    let new_10 = NewDict::default();
                    new_10.put(
                        text("outcome"),
                        world
                            .call(
                                &outcome_line,
                                "__call__",
                                Args::new([who.clone(), payload.clone()]),
                            )
                            .await?,
                    );
                    new_10.all(&payload, world).await?;
                    new_10.done()
                }]),
            )
            .await?]),
        )
        .await?;
        Ok(
            if contains(
                world,
                &Val::tuple([text("settled"), text("queued"), text("claimed")]),
                &status,
            )
            .await?
            {
                Val::Int(0)
            } else {
                Val::Int(1)
            },
        )
    })
}

/// `bots.dm_delivery:_live_target_state`
fn live_target_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        if dm_file.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([call(
                            world,
                            "bots.dm_delivery:_live_intent_file",
                            Args::new([dm_file.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &{
                            let first_2 = call(
                                world,
                                "bots.dm_delivery:_admit_live_dm",
                                Args::new([
                                    Val::None,
                                    call(world, "os:fspath", Args::new([dm_file.clone()])).await?,
                                ]),
                            )
                            .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("target_state")]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("bots.dm_delivery:logger").await?,
                            "debug",
                            Args::new([text("Could not read the live DM target's state")])
                                .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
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

/// `bots.dm_delivery:_local_delivery_home`
fn local_delivery_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let cli = item(
            world,
            &world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &if world.is_true(&argv).await? {
                                    item(world, &argv, &Val::Int(0)).await?
                                } else {
                                    text("")
                                },
                                "rsplit",
                                Args::new([text("\\"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                    "rsplit",
                    Args::new([text("/"), Val::Int(1)]),
                )
                .await?,
            &Val::Int(-1),
        )
        .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([argv.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!contains(
                world,
                &Val::tuple([text("hermes"), text("hermes.exe")]),
                &cli,
            )
            .await?)
            || (!equal(world, &item(world, &argv, &Val::Int(1)).await?, &text("-p")).await?)
        {
            return Ok(Val::None);
        }
        let hermes_root = world.look_up("bots.roster_probe:_hermes_root").await?;
        let roster = world.look_up("bots.roster_probe:_roster").await?;
        world
            .call(
                &call(
                    world,
                    "builtins:dict",
                    Args::new([world
                        .call(
                            &roster,
                            "__call__",
                            Args::new([world
                                .call(
                                    &hermes_root,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "bots.dm_delivery:Path",
                                        Args::new([call(
                                            world,
                                            "bots.dm_delivery:_default_home",
                                            Args::default(),
                                        )
                                        .await?]),
                                    )
                                    .await?]),
                                )
                                .await?]),
                        )
                        .await?]),
                )
                .await?,
                "get",
                Args::new([item(world, &argv, &Val::Int(2)).await?]),
            )
            .await
    })
}

/// `bots.dm_delivery:_live_outcome_unknown`
fn live_outcome_unknown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dm_file = locals.take("dm_file");
        let cause = locals.take("cause");
        call(
            world,
            "json:dumps",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("status"), text("ambiguous"));
                new_1.put(
                    text("delivery_id"),
                    call(
                        world,
                        "bots.dm_delivery:_dm_delivery_id",
                        Args::new([dm_file.clone()]),
                    )
                    .await?,
                );
                new_1.put(text("error"), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("Live admission outcome unknown: ");
                    shown_2 += &shown(world, &cause, ' ', "").await?;
                    shown_2.push_str(". Do not resend.");
                    Val::from(shown_2)
                });
                new_1.put(text("evidence_file"), dm_file.clone());
                new_1.done()
            }]),
        )
        .await
    })
}

/// `bots.dm_delivery:_runner_argv`
fn runner_argv(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if !equal(
            world,
            &item(
                world,
                &args_,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &list(vec![text("--run-delivery")]),
        )
        .await?
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &args_,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
                Val::None,
            ]),
        )
        .await?;
        let mut rest = part_1;
        let mut author = part_2;
        if equal(
            world,
            &item(
                world,
                &rest,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &list(vec![text("--author")]),
        )
        .await?
        {
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rest.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Ok(Val::None);
            }
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    item(world, &rest, &Val::Int(1)).await?,
                    item(
                        world,
                        &rest,
                        &slice(world, Val::Int(2), Val::None, Val::None).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            author = part_3;
            rest = part_4;
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([rest.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!contains(
                world,
                &Val::tuple([text("stdin"), text("query-file")]),
                &item(world, &rest, &Val::Int(0)).await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        Ok(Val::tuple([
            author.clone(),
            item(world, &rest, &Val::Int(0)).await?,
            item(world, &rest, &Val::Int(1)).await?,
            item(
                world,
                &rest,
                &slice(world, Val::Int(2), Val::None, Val::None).await?,
            )
            .await?,
        ]))
    })
}

/// `bots.dm_delivery:_run_delivery`
fn run_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let dm_file = locals.take("dm_file");
        let stdin_file = locals.take("stdin_file");
        let profile_home = locals.take("profile_home");
        let author = locals.take("author");
        if !world.is_true(&stdin_file).await? {
            let home = {
                let first_1 = profile_home.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "bots.dm_delivery:_local_delivery_home",
                        Args::new([argv.clone()]),
                    )
                    .await?
                }
            };
            if !home.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "posixpath:exists",
                            Args::new([call(
                                world,
                                "bots.dm_delivery:_live_intent_file",
                                Args::new([dm_file.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                let mut record = Val::None;
                let mut done_2 = block(async {
                    record = call(
                        world,
                        "bots.dm_delivery:_admit_live_dm",
                        Args::new([home.clone(), dm_file.clone(), author.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(
                        world,
                        &error_3,
                        &world
                            .look_up("bots.dm_delivery:LiveTargetHeldError")
                            .await?,
                    )
                    .await?
                    {
                        let exc = Val::from(error_3.clone());
                        done_2 = block(async {
                            call(
                                world,
                                "builtins:print",
                                Args::new([call(
                                    world,
                                    "bots.dm_delivery:_settled_no_send",
                                    Args::new([dm_file.clone(), exc.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                            return Ok(Flow::Return(Val::Int(1)));
                        })
                        .await;
                    } else if takes(
                        world,
                        &error_3,
                        &world
                            .look_up("bots.dm_delivery:LiveTargetUnavailableError")
                            .await?,
                    )
                    .await?
                    {
                        let exc = Val::from(error_3.clone());
                        done_2 = block(async {
                            call(
                                world,
                                "builtins:print",
                                Args::new([call(
                                    world,
                                    "bots.dm_delivery:_unavailable_payload",
                                    Args::new([dm_file.clone(), exc.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                            return Ok(Flow::Return(Val::Int(1)));
                        })
                        .await;
                    } else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                        let exc = Val::from(error_3.clone());
                        done_2 = block(async {
                            call(
                                world,
                                "builtins:print",
                                Args::new([call(
                                    world,
                                    "bots.dm_delivery:_live_outcome_unknown",
                                    Args::new([dm_file.clone(), exc.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                            return Ok(Flow::Return(Val::Int(1)));
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
                if !record.is_none() {
                    return call(
                        world,
                        "bots.dm_delivery:_wait_live_dm",
                        Args::new([
                            item(world, &record, &text("profile_home")).await?,
                            item(world, &record, &text("delivery_id")).await?,
                        ])
                        .with("dm_file", dm_file.clone()),
                    )
                    .await;
                }
            }
        }
        if !world.is_true(&stdin_file).await? {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "json:dumps",
                    Args::new([{
                        let new_4 = NewDict::default();
                        new_4.put(text("reason"), text("runtime_unavailable"));
                        new_4.put(
                            text("error"),
                            text("No canonical Bot Chat authority; payload retained."),
                        );
                        new_4.done()
                    }]),
                )
                .await?]),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let done_5 = block(async {
            let delivery_env = world.look_up("bots.relay:delivery_env").await?;
            let env = world
                .call(
                    &delivery_env,
                    "__call__",
                    Args::new([
                        author.clone(),
                        if !world.is_true(&stdin_file).await? {
                            profile_home.clone()
                        } else {
                            Val::None
                        },
                    ]),
                )
                .await?;
            let scope_6 = call(
                world,
                "builtins:open",
                Args::new([dm_file.clone(), text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                let stream = entered_8;
                return Ok(Flow::Return(
                    world
                        .get(
                            &call(
                                world,
                                "subprocess:run",
                                Args::new([argv.clone()])
                                    .with(
                                        "input",
                                        world
                                            .call(
                                                &world
                                                    .call(&stream, "read", Args::default())
                                                    .await?,
                                                "encode",
                                                Args::new([text("utf-8")]),
                                            )
                                            .await?,
                                    )
                                    .with("check", Val::Bool(false))
                                    .with("env", env.clone()),
                            )
                            .await?,
                            "returncode",
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        let end_9 = block(async {
            call(
                world,
                "bots.dm_delivery:_unlink_dm_file",
                Args::new([dm_file.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.dm_delivery:runner_script`
fn runner_script(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:str",
            Args::new([world
                .call(
                    &call(
                        world,
                        "bots.dm_delivery:Path",
                        Args::new([world.look_up("bots.dm_delivery:__file__").await?]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?]),
        )
        .await
    })
}

/// `bots.dm_delivery:_delivery_command`
fn delivery_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let dm_file = locals.take("dm_file");
        let stdin_file = locals.take("stdin_file");
        let profile_home = locals.take("profile_home");
        let author = locals.take("author");
        let mut runner_argv = list(vec![
            world.look_up("sys:executable").await?,
            call(world, "bots.dm_delivery:runner_script", Args::default()).await?,
            text("--run-delivery"),
            if world.is_true(&stdin_file).await? {
                text("stdin")
            } else {
                text("query-file")
            },
            dm_file.clone(),
        ]);
        if !profile_home.is_none() {
            world
                .call(
                    &runner_argv,
                    "extend",
                    Args::new([list(vec![
                        text("--profile-home"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(
                                    &call(
                                        world,
                                        "bots.dm_delivery:Path",
                                        Args::new([profile_home.clone()]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    ])]),
                )
                .await?;
        }
        world
            .call(&runner_argv, "extend", Args::new([argv.clone()]))
            .await?;
        if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            runner_argv = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &runner_argv).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(
                        world
                            .call(&part, "replace", Args::new([text("\\"), text("/")]))
                            .await?,
                    );
                }
                all_1
            });
        }
        if world.is_true(&author).await? {
            let new_4 = list(vec![
                text("--author"),
                call(
                    world,
                    "json:dumps",
                    Args::new([author.clone()])
                        .with("separators", Val::tuple([text(","), text(":")])),
                )
                .await?,
            ]);
            put_item(
                world,
                &runner_argv,
                &slice(world, Val::Int(3), Val::Int(3), Val::None).await?,
                new_4,
            )
            .await?;
        }
        call(world, "shlex:join", Args::new([runner_argv.clone()])).await
    })
}

/// `bots.dm_delivery:_start_delivery`
fn start_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        let content = locals.take("content");
        let label = locals.take("label");
        let stdin_file = locals.take("stdin_file");
        let task_id = locals.take("task_id");
        let agent = locals.take("agent");
        let profile_home = locals.take("profile_home");
        let author = locals.take("author");
        let wake = locals.take("wake");
        let dm_file = call(
            world,
            "bots.dm_delivery:_write_dm_file",
            Args::new([content.clone()]),
        )
        .await?;
        let mut command = Val::None;
        if !profile_home.is_none() {
            let mut record = Val::None;
            let mut done_1 = block(async {
                record = call(
                    world,
                    "bots.dm_delivery:_admit_live_dm",
                    Args::new([profile_home.clone(), dm_file.clone(), author.clone()]),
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
                    &world
                        .look_up("bots.dm_delivery:LiveTargetUnavailableError")
                        .await?,
                )
                .await?
                {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "bots.dm_delivery:_settled_no_send",
                                Args::new([dm_file.clone(), exc.clone()]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_2.clone());
                    done_1 = block(async {
                        return Ok(Flow::Return(
                            call(
                                world,
                                "json:dumps",
                                Args::new([{
                                    let new_3 = NewDict::default();
                                    new_3.put(text("status"), text("ambiguous"));
                                    new_3.put(
                                        text("delivery_id"),
                                        call(
                                            world,
                                            "bots.dm_delivery:_dm_delivery_id",
                                            Args::new([dm_file.clone()]),
                                        )
                                        .await?,
                                    );
                                    new_3.put(text("error"), {
                                        let mut shown_4 = String::new();
                                        shown_4.push_str(
                                            "Live delivery admission could not be confirmed: ",
                                        );
                                        shown_4 += &shown(world, &exc, ' ', "").await?;
                                        shown_4.push_str(". Do not resend.");
                                        Val::from(shown_4)
                                    });
                                    new_3.put(text("evidence_file"), dm_file.clone());
                                    new_3.done()
                                }]),
                            )
                            .await?,
                        ));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !record.is_none() {
                if equal(world, &wake, &text("none")).await? {
                    call(
                        world,
                        "bots.dm_delivery:_unlink_dm_file",
                        Args::new([call(
                            world,
                            "bots.dm_delivery:_live_intent_file",
                            Args::new([dm_file.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                    call(
                        world,
                        "bots.dm_delivery:_unlink_dm_file",
                        Args::new([dm_file.clone()]),
                    )
                    .await?;
                    return call(
                        world,
                        "json:dumps",
                        Args::new([call(
                            world,
                            "bots.dm_delivery:_with_target_state",
                            Args::new([
                                call(
                                    world,
                                    "builtins:dict",
                                    Args::default()
                                        .with(
                                            "status",
                                            item(world, &record, &text("status")).await?,
                                        )
                                        .with(
                                            "delivery_id",
                                            item(world, &record, &text("delivery_id")).await?,
                                        )
                                        .with("to", label.clone())
                                        .with("expects_reply", Val::Bool(false))
                                        .with(
                                            "detail",
                                            world
                                                .look_up("bots.dm_delivery:_NOTIFY_ONLY_DETAIL")
                                                .await?,
                                        ),
                                )
                                .await?,
                                record.clone(),
                                label.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await;
                }
                command = call(
                    world,
                    "bots.dm_delivery:_delivery_command",
                    Args::new([argv.clone(), dm_file.clone()])
                        .with("stdin_file", Val::Bool(false))
                        .with("profile_home", profile_home.clone())
                        .with("author", author.clone()),
                )
                .await?;
                let notification = call(
                    world,
                    "json:loads",
                    Args::new([call(
                        world,
                        "bots.dm_delivery:_spawn_delivery",
                        Args::new([command.clone(), label.clone()])
                            .with(
                                "delivery_id",
                                item(world, &record, &text("delivery_id")).await?,
                            )
                            .with("task_id", task_id.clone())
                            .with("agent", agent.clone())
                            .with("wake", wake.clone()),
                    )
                    .await?]),
                )
                .await?;
                let result = call(world, "builtins:dict", Args::default().with("status", item(world, &record, &text("status")).await?).with("delivery_id", item(world, &record, &text("delivery_id")).await?).with("to", label.clone()).with("detail", text("Durably queued for the live Bot Chat owner. Do NOT wait or resend; finish your turn."))).await?;
                if world
                    .is_true(
                        &world
                            .call(&notification, "get", Args::new([text("error")]))
                            .await?,
                    )
                    .await?
                {
                    put_item(
                        world,
                        &result,
                        &text("notification_error"),
                        item(world, &notification, &text("error")).await?,
                    )
                    .await?;
                } else if world
                    .is_true(
                        &world
                            .call(&notification, "get", Args::new([text("process_id")]))
                            .await?,
                    )
                    .await?
                {
                    put_item(
                        world,
                        &result,
                        &text("process_id"),
                        item(world, &notification, &text("process_id")).await?,
                    )
                    .await?;
                    put_item(
                        world,
                        &result,
                        &text("reply_delivery"),
                        world
                            .call(
                                &notification,
                                "get",
                                Args::new([text("reply_delivery"), text("notification")]),
                            )
                            .await?,
                    )
                    .await?;
                    if equal(
                        world,
                        &item(world, &result, &text("reply_delivery")).await?,
                        &text("poll"),
                    )
                    .await?
                    {
                        put_item(world, &result, &text("detail"), {
                            let mut shown_5 = String::new();
                            shown_5.push_str(
                                "Durably queued for the live Bot Chat owner. Do NOT resend. ",
                            );
                            shown_5 += &shown(
                                world,
                                &item(world, &notification, &text("detail")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_5)
                        })
                        .await?;
                    }
                }
                return call(
                    world,
                    "json:dumps",
                    Args::new([call(
                        world,
                        "bots.dm_delivery:_with_target_state",
                        Args::new([result.clone(), record.clone(), label.clone()]),
                    )
                    .await?]),
                )
                .await;
            }
        }
        let mut done_6 = block(async {
            command = call(
                world,
                "bots.dm_delivery:_delivery_command",
                Args::new([argv.clone(), dm_file.clone()])
                    .with("stdin_file", stdin_file.clone())
                    .with("profile_home", profile_home.clone())
                    .with("author", author.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:BaseException")?).await? {
                done_6 = block(async {
                    call(
                        world,
                        "bots.dm_delivery:_unlink_dm_file",
                        Args::new([dm_file.clone()]),
                    )
                    .await?;
                    return Err(error_7.clone());
                })
                .await;
            }
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "bots.dm_delivery:_spawn_delivery",
            Args::new([command.clone(), label.clone()])
                .with("dm_file", dm_file.clone())
                .with("task_id", task_id.clone())
                .with("agent", agent.clone())
                .with("wake", wake.clone()),
        )
        .await
    })
}

/// `bots.dm_delivery:_with_target_state`
fn with_target_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let record = locals.take("record");
        let label = locals.take("label");
        let state = world
            .call(&record, "get", Args::new([text("target_state")]))
            .await?;
        if world.is_true(&state).await? {
            put_item(world, &result, &text("target_state"), state.clone()).await?;
        }
        if contains(
            world,
            &world.look_up("bots.dm_delivery:_BLOCKED_DETAIL").await?,
            &state,
        )
        .await?
        {
            let own_1 = result.clone();
            let index_2 = text("detail");
            let new = change(world, Op::Add, &item(world, &own_1, &index_2).await?, &{
                let mut shown_3 = String::new();
                shown_3.push_str(" ");
                shown_3 += &shown(world, &label, ' ', "").await?;
                shown_3.push_str(" ");
                shown_3 += &shown(
                    world,
                    &item(
                        world,
                        &world.look_up("bots.dm_delivery:_BLOCKED_DETAIL").await?,
                        &state,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(", so its reply comes only after that: tell your user now.");
                Val::from(shown_3)
            })
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
        }
        Ok(result.clone())
    })
}

/// `bots.dm_delivery:_spawn_delivery`
fn spawn_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let label = locals.take("label");
        let dm_file = locals.take("dm_file");
        let mut delivery_id = locals.take("delivery_id");
        let task_id = locals.take("task_id");
        let agent = locals.take("agent");
        let wake = locals.take("wake");
        let completion_chars = locals.take("completion_chars");
        if world
            .is_instance(&wake, &world.name("builtins:list")?)
            .await?
        {
            delivery_id = {
                let first_1 = delivery_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    if world.is_true(&dm_file).await? {
                        call(
                            world,
                            "bots.dm_delivery:_dm_delivery_id",
                            Args::new([dm_file.clone()]),
                        )
                        .await?
                    } else {
                        text("")
                    }
                }
            };
            world
                .call(
                    &wake,
                    "append",
                    Args::new([call(
                        world,
                        "builtins:dict",
                        Args::default()
                            .with("command", command.clone())
                            .with("label", label.clone())
                            .with("dm_file", dm_file.clone())
                            .with("delivery_id", delivery_id.clone()),
                    )
                    .await?]),
                )
                .await?;
            return call(
                world,
                "json:dumps",
                Args::new([{
                    let new_2 = NewDict::default();
                    new_2.put(text("status"), text("queued"));
                    new_2.put(text("delivery_id"), delivery_id.clone());
                    new_2.put(text("to"), label.clone());
                    new_2.done()
                }]),
            )
            .await;
        }
        let mut transferred = Val::Bool(false);
        let mut done_3 = block(async {
let terminal_tool = world.look_up("tools.terminal_tool:terminal_tool").await?;
let project_root_str = world.look_up("hermes_cli._startup_fast:project_root_str").await?;
let raw = world.call(&terminal_tool, "__call__", Args::new([command.clone()]).with("background", Val::Bool(true)).with("notify_on_complete", Val::Bool(!equal(world, &wake, &text("none")).await?)).with("task_id", task_id.clone()).with("workdir", world.call(&project_root_str, "__call__", Args::default()).await?).with("_host_local", Val::Bool(true)).with("_completion_output_chars", completion_chars.clone())).await?;
let mut parsed = Val::None;
let mut done_4 = block(async {
parsed = call(world, "json:loads", Args::new([raw.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &Val::tuple([world.name("builtins:ValueError")?, world.name("builtins:TypeError")?])).await? {
done_4 = block(async {
parsed = NewDict::default().done();
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
let proc_id = { let first_6 = world.call(&parsed, "get", Args::new([text("session_id")])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } };
if world.is_true(&world.call(&parsed, "get", Args::new([text("error")])).await?).await? {
return Ok(Flow::Return(call(world, "bots.dm_delivery:_err", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Delivery to ");
shown_7 += &shown(world, &label, ' ', "").await?;
shown_7.push_str(" failed to start: ");
shown_7 += &shown(world, &item(world, &parsed, &text("error")).await?, ' ', "").await?;
Val::from(shown_7) }])).await?));
}
if equal(world, &world.call(&parsed, "get", Args::new([text("status")])).await?, &text("pending_approval")).await? {
return Ok(Flow::Return(call(world, "bots.dm_delivery:_err", Args::new([op(world, Op::Add, &{ let mut shown_8 = String::new();
shown_8.push_str("Delivery to ");
shown_8 += &shown(world, &label, ' ', "").await?;
shown_8.push_str(" failed to start: its command needs terminal approval that nobody in this turn can grant");
Val::from(shown_8) }, &if world.is_true(&dm_file).await? { text(", so nothing was sent. Approve it (or add it to command_allowlist) and send again.") } else { text(".") }).await?])).await?));
}
if !world.is_true(&proc_id).await? {
return Ok(Flow::Return(call(world, "bots.dm_delivery:_err", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("Delivery to ");
shown_9 += &shown(world, &label, ' ', "").await?;
shown_9.push_str(" failed to start: no process id returned");
Val::from(shown_9) }])).await?));
}
transferred = Val::Bool(true);
if equal(world, &wake, &text("none")).await? {
return Ok(Flow::Return(call(world, "json:dumps", Args::new([{ let new_10 = NewDict::default();
new_10.put(text("status"), text("queued"));
new_10.put(text("delivery_id"), { let first_11 = delivery_id.clone();
if world.is_true(&first_11).await? { first_11 } else { if world.is_true(&dm_file).await? { call(world, "bots.dm_delivery:_dm_delivery_id", Args::new([dm_file.clone()])).await? } else { text("") } } });
new_10.put(text("to"), label.clone());
new_10.put(text("expects_reply"), Val::Bool(false));
new_10.put(text("detail"), world.look_up("bots.dm_delivery:_NOTIFY_ONLY_DETAIL").await?);
new_10.done() }])).await?));
}
let mut detail = Val::None;
if matches!(world.call(&parsed, "get", Args::new([text("notify_on_complete")])).await?, Val::Bool(false)) {
detail = { let mut shown_12 = String::new();
shown_12.push_str("Message handed to a background delivery process for ");
shown_12 += &shown(world, &label, ' ', "").await?;
shown_12.push_str(", but THIS session cannot receive completion notifications, so the reply will NOT arrive on its own. Before ending your turn, retrieve the outcome with process(action='wait', session_id='");
shown_12 += &shown(world, &proc_id, ' ', "").await?;
shown_12.push_str("') — its output is the reply (relay it, attributed to that agent) or the delivery failure (report it; the message was NOT delivered); if wait returns status=timeout, call wait again until the process exits.");
Val::from(shown_12) };
if world.is_true(&call(world, "bots.dm_delivery:_persist_reply_when_done", Args::new([proc_id.clone(), agent.clone()])).await?).await? {
detail = change(world, Op::Add, &detail, &text(" Its outcome is also saved into this session's transcript as a delivery row when the process exits, so it survives even if the turn ends first.")).await?;
}
}
else {
detail = { let mut shown_13 = String::new();
shown_13.push_str("Message queued for ");
shown_13 += &shown(world, &label, ' ', "").await?;
shown_13.push_str(": this acknowledges the hand-off to a background delivery process, not a delivery receipt — do NOT wait or poll. Finish your turn now; that process's completion notification carries the delivery outcome — the reply (relay it then, attributed to that agent) or the delivery failure (report it; the message was NOT delivered).");
Val::from(shown_13) };
}
return Ok(Flow::Return(call(world, "json:dumps", Args::new([{ let new_14 = NewDict::default();
new_14.put(text("status"), text("queued"));
new_14.put(text("delivery_id"), { let first_15 = delivery_id.clone();
if world.is_true(&first_15).await? { first_15 } else { if world.is_true(&dm_file).await? { call(world, "bots.dm_delivery:_dm_delivery_id", Args::new([dm_file.clone()])).await? } else { text("") } } });
new_14.put(text("to"), label.clone());
new_14.put(text("reply_delivery"), if matches!(world.call(&parsed, "get", Args::new([text("notify_on_complete")])).await?, Val::Bool(false)) { text("poll") } else { text("notification") });
new_14.put(text("detail"), detail.clone());
new_14.put(text("process_id"), proc_id.clone());
new_14.put(text("queued_at"), call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?);
new_14.done() }])).await?));
}).await;
        if let Err(error_16) = &done_3 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_16.clone());
                done_3 = block(async {
                    world
                        .call(
                            &world.look_up("bots.dm_delivery:logger").await?,
                            "error",
                            Args::new([
                                text("message_agent delivery spawn failed: %s"),
                                exc.clone(),
                            ])
                            .with("exc_info", error_16.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(
                            world,
                            "bots.dm_delivery:_err",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("Delivery to ");
                                shown_17 += &shown(world, &label, ' ', "").await?;
                                shown_17.push_str(" could not be started: ");
                                shown_17 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_17)
                            }]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        let end_18 = block(async {
            if world.is_true(&dm_file).await? && !world.is_true(&transferred).await? {
                call(
                    world,
                    "bots.dm_delivery:_unlink_dm_file",
                    Args::new([dm_file.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_18 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.dm_delivery:_persist_reply_when_done`
fn persist_reply_when_done(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc_id = locals.shared("proc_id");
        let agent = locals.take("agent");
        let newmessage = Shared::of(
            world
                .look_up("persistence.conversation.messages:NewMessage")
                .await?,
        );
        let process_registry = Shared::of(
            world
                .look_up("terminal_backends.process_registry:process_registry")
                .await?,
        );
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("persistence"), Val::None]),
                )
                .await?,
                call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("session_id"), Val::None]),
                )
                .await?,
            ]),
        )
        .await?;
        let persistence = Shared::of(part_1);
        let session_id = Shared::of(part_2);
        let proc = Shared::of(
            world
                .call(&process_registry.get(), "get", Args::new([proc_id.get()]))
                .await?,
        );
        if proc.get().is_none()
            || !world.is_true(&session_id.get()).await?
            || persistence.get().is_none()
        {
            return Ok(Val::Bool(false));
        }
        let run = world.closure(
            "bots.dm_delivery:_persist_reply_when_done.<locals>._run",
            &[],
            persist_reply_when_done_run,
            vec![],
            &[
                ("NewMessage", &newmessage),
                ("persistence", &persistence),
                ("proc", &proc),
                ("proc_id", &proc_id),
                ("process_registry", &process_registry),
                ("session_id", &session_id),
            ],
        );
        world
            .call(
                &call(
                    world,
                    "threading:Thread",
                    Args::default()
                        .with("target", run.clone())
                        .with("name", {
                            let mut shown_3 = String::new();
                            shown_3.push_str("message-agent-reply-");
                            shown_3 += &shown(world, &proc_id.get(), ' ', "").await?;
                            Val::from(shown_3)
                        })
                        .with("daemon", Val::Bool(true)),
                )
                .await?,
                "start",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `bots.dm_delivery:_persist_reply_when_done.<locals>._run`
fn persist_reply_when_done_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let newmessage = locals.shared("NewMessage");
        let persistence = locals.shared("persistence");
        let proc = locals.shared("proc");
        let proc_id = locals.shared("proc_id");
        let process_registry = locals.shared("process_registry");
        let session_id = locals.shared("session_id");
        let format_process_notification = world
            .look_up("agent.completion_notices.rendering:format_process_notification")
            .await?;
        let process_completion_display_text = world
            .look_up("agent.completion_notices.rendering:process_completion_display_text")
            .await?;
        world
            .call(
                &world.get(&proc.get(), "_completion_event").await?,
                "wait",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &process_registry.get(),
                        "is_completion_consumed",
                        Args::new([proc_id.get()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let evt = {
            let new_1 = NewDict::default();
            new_1.put(text("type"), text("completion"));
            new_1.put(text("session_id"), proc_id.get());
            new_1
                .all(
                    &world
                        .call(
                            &process_registry.get(),
                            "_exit_snapshot",
                            Args::new([proc.get(), text("exited")]),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_1.done()
        };
        let mut done_2 = block(async {
            world
                .call(
                    &world.get(&persistence.get(), "messages").await?,
                    "append",
                    Args::new([
                        session_id.get(),
                        world
                            .call(
                                &newmessage.get(),
                                "__call__",
                                Args::default()
                                    .with("role", text("user"))
                                    .with(
                                        "content",
                                        world
                                            .call(
                                                &format_process_notification,
                                                "__call__",
                                                Args::new([evt.clone()]),
                                            )
                                            .await?,
                                    )
                                    .with("display_kind", text("process_complete"))
                                    .with("display_metadata", {
                                        let new_3 = NewDict::default();
                                        new_3.put(
                                            text("display_text"),
                                            world
                                                .call(
                                                    &process_completion_display_text,
                                                    "__call__",
                                                    Args::new([list(vec![evt.clone()])]),
                                                )
                                                .await?,
                                        );
                                        new_3.done()
                                    }),
                            )
                            .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_4.clone());
                done_2 = block(async {
world.call(&world.look_up("bots.dm_delivery:logger").await?, "warning", Args::new([text("message_agent: could not persist the reply of %s into session %s: %s"), proc_id.get(), session_id.get(), exc.clone()])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `bots.dm_delivery:_wait_reply_main`
fn wait_reply_main(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reply_path = locals.take("reply_path");
        let label = locals.take("label");
        let budget_seconds = locals.take("budget_seconds");
        let mut deadline = Val::None;
        let mut done_1 = block(async {
            deadline = op(
                world,
                Op::Add,
                &call(world, "time:time", Args::default()).await?,
                &call(world, "builtins:float", Args::new([budget_seconds.clone()])).await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(2)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut fh = Val::None;
        let mut d = Val::None;
        let mut code_ = Val::None;
        let mut tag = Val::None;
        while ordered(
            world,
            &call(world, "time:time", Args::default()).await?,
            &deadline,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            if world
                .is_true(&call(world, "posixpath:exists", Args::new([reply_path.clone()])).await?)
                .await?
            {
                let scope_3 = call(
                    world,
                    "builtins:open",
                    Args::new([reply_path.clone()]).with("encoding", text("utf-8-sig")),
                )
                .await?;
                let entered_5 = enter(world, &scope_3).await?;
                let done_4 = block(async {
                    fh = entered_5;
                    d = call(world, "json:load", Args::new([fh.clone()])).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world
                    .is_true(&world.call(&d, "get", Args::new([text("error")])).await?)
                    .await?
                {
                    code_ = world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_6 =
                                        world.call(&d, "get", Args::new([text("reason")])).await?;
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    tag = if world.is_true(&code_).await? {
                        {
                            let mut shown_7 = String::new();
                            shown_7.push_str(" [reason: ");
                            shown_7 += &shown(world, &code_, ' ', "").await?;
                            shown_7.push_str("]");
                            Val::from(shown_7)
                        }
                    } else {
                        text("")
                    };
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("Delivery to ");
                            shown_8 += &shown(world, &label, ' ', "").await?;
                            shown_8.push_str(" failed");
                            shown_8 += &shown(world, &tag, ' ', "").await?;
                            shown_8.push_str(": ");
                            shown_8 +=
                                &shown(world, &item(world, &d, &text("error")).await?, ' ', "")
                                    .await?;
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                    return Ok(Val::Int(1));
                }
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("Reply from ");
                        shown_9 += &shown(world, &label, ' ', "").await?;
                        shown_9.push_str(":");
                        Val::from(shown_9)
                    }]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let first_10 = world.call(&d, "get", Args::new([text("reply")])).await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            text("(empty reply)")
                        }
                    }]),
                )
                .await?;
                return Ok(Val::Int(0));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.25)])).await?;
        }
        call(world, "builtins:print", Args::new([{ let mut shown_11 = String::new();
shown_11.push_str("No reply from ");
shown_11 += &shown(world, &label, ' ', "").await?;
shown_11.push_str(" within ");
shown_11 += &shown(world, &budget_seconds, ' ', "").await?;
shown_11.push_str("s. The message may still be delivered when the Desktop reconnects; do not resend blindly.");
Val::from(shown_11) }])).await?;
        Ok(Val::Int(1))
    })
}

/// `bots.dm_delivery:_delivery_main`
fn delivery_main(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if equal(
            world,
            &item(
                world,
                &args_,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &list(vec![text("--wait-reply")]),
        )
        .await?
        {
            return Ok(
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                    &Val::Int(4),
                )
                .await?
                {
                    call(
                        world,
                        "bots.dm_delivery:_wait_reply_main",
                        Args::default()
                            .all(
                                &item(
                                    world,
                                    &args_,
                                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                )
                                .await?,
                                world,
                            )
                            .await?,
                    )
                    .await?
                } else {
                    Val::Int(2)
                },
            );
        }
        if equal(
            world,
            &item(
                world,
                &args_,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &list(vec![text("--fan-out")]),
        )
        .await?
        {
            let run_fan_out = world.look_up("bots.dm_coordination:run_fan_out").await?;
            return Ok(
                if equal(
                    world,
                    &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                    &Val::Int(2),
                )
                .await?
                {
                    world
                        .call(
                            &run_fan_out,
                            "__call__",
                            Args::new([item(world, &args_, &Val::Int(1)).await?]),
                        )
                        .await?
                } else {
                    Val::Int(2)
                },
            );
        }
        let parsed = call(
            world,
            "bots.dm_delivery:_runner_argv",
            Args::new([args_.clone()]),
        )
        .await?;
        if parsed.is_none() {
            return Ok(Val::Int(2));
        }
        let [part_1, part_2, part_3, part_4] = unpack(world, &parsed).await?;
        let author_json = part_1;
        let mode = part_2;
        let dm_file = part_3;
        let mut argv = part_4;
        let mut author = Val::None;
        if !author_json.is_none() {
            let parse_turn_author = world.look_up("agent.turn_author:parse_turn_author").await?;
            author = world
                .call(
                    &parse_turn_author,
                    "__call__",
                    Args::new([author_json.clone()]),
                )
                .await?;
            if author.is_none() {
                return Ok(Val::Int(2));
            }
        }
        let mut done_5 = block(async {
            let mut profile_home = Val::None;
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &argv, &Val::Int(0)).await?,
                    &text("--profile-home"),
                )
                .await?)
            {
                let [part_6, part_7] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "bots.dm_delivery:Path",
                            Args::new([item(world, &argv, &Val::Int(1)).await?]),
                        )
                        .await?,
                        item(
                            world,
                            &argv,
                            &slice(world, Val::Int(2), Val::None, Val::None).await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
                profile_home = part_6;
                argv = part_7;
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "bots.dm_delivery:_run_delivery",
                    Args::new([argv.clone(), dm_file.clone()])
                        .with(
                            "stdin_file",
                            Val::Bool(equal(world, &mode, &text("stdin")).await?),
                        )
                        .with("profile_home", profile_home.clone())
                        .with("author", author.clone()),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_5 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_8.clone());
                done_5 = block(async {
                    let delivery_failure_reason = world
                        .look_up("bots.failure_reasons:delivery_failure_reason")
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([call(
                            world,
                            "json:dumps",
                            Args::new([{
                                let new_9 = NewDict::default();
                                new_9.put(
                                    text("error"),
                                    call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                );
                                new_9.put(
                                    text("reason"),
                                    world
                                        .call(
                                            &delivery_failure_reason,
                                            "__call__",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                );
                                new_9.done()
                            }]),
                        )
                        .await?]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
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

pub(super) static NAMES: Names = &[
    code!("bots.dm_delivery:_default_home", default_home),
    code!("bots.dm_delivery:_resolve_local_name", resolve_local_name),
    code!("bots.dm_delivery:_local_claims", local_claims),
    code!("bots.dm_delivery:_err", err),
    code!("bots.dm_delivery:Sender.roster_err", sender_roster_err),
    code!("bots.dm_delivery:_dispatch", dispatch),
    code!("bots.dm_delivery:_try_relay_delivery", try_relay_delivery),
    code!("bots.dm_delivery:_unlink_dm_file", unlink_dm_file),
    code!("bots.dm_delivery:_write_dm_file", write_dm_file),
    code!("bots.dm_delivery:_live_intent_file", live_intent_file),
    code!("bots.dm_delivery:_dm_delivery_id", dm_delivery_id),
    code!(
        "bots.dm_delivery:LiveTargetHeldError.__init__",
        live_target_held_error_init
    ),
    code!(
        "bots.dm_delivery:LiveTargetHeldError._describe",
        live_target_held_error_describe
    ),
    code!(
        "bots.dm_delivery:LiveTargetHeldError.resend",
        live_target_held_error_resend
    ),
    code!(
        "bots.dm_delivery:LiveTargetHeldError.reason",
        live_target_held_error_reason
    ),
    code!(
        "bots.dm_delivery:LiveTargetRegistryUnprovableError._describe",
        live_target_registry_unprovable_error_describe
    ),
    code!(
        "bots.dm_delivery:LiveTargetRegistryUnprovableError.reason",
        live_target_registry_unprovable_error_reason
    ),
    code!("bots.dm_delivery:_held_error", held_error),
    code!("bots.dm_delivery:_unavailable_payload", unavailable_payload),
    code!("bots.dm_delivery:_settled_no_send", settled_no_send),
    code!("bots.dm_delivery:_held_disposition", held_disposition),
    code!("bots.dm_delivery:_admit_live_dm", admit_live_dm),
    code!("bots.dm_delivery:_wait_live_dm", wait_live_dm),
    code!("bots.dm_delivery:_live_target_state", live_target_state),
    code!("bots.dm_delivery:_local_delivery_home", local_delivery_home),
    code!(
        "bots.dm_delivery:_live_outcome_unknown",
        live_outcome_unknown
    ),
    code!("bots.dm_delivery:_runner_argv", runner_argv),
    code!("bots.dm_delivery:_run_delivery", run_delivery),
    code!("bots.dm_delivery:runner_script", runner_script),
    code!("bots.dm_delivery:_delivery_command", delivery_command),
    code!("bots.dm_delivery:_start_delivery", start_delivery),
    code!("bots.dm_delivery:_with_target_state", with_target_state),
    code!("bots.dm_delivery:_spawn_delivery", spawn_delivery),
    code!(
        "bots.dm_delivery:_persist_reply_when_done",
        persist_reply_when_done
    ),
    code!("bots.dm_delivery:_wait_reply_main", wait_reply_main),
    code!("bots.dm_delivery:_delivery_main", delivery_main),
];
