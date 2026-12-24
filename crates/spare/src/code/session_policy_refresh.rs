//! `gateway.session_policy_refresh` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_policy_refresh:_rebind`
fn rebind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let old = locals.take("old");
        let policy = locals.take("policy");
        let fresh = locals.take("fresh");
        let replaced = locals.take("replaced");
        let follow_sections = world
            .look_up("gateway.session_policy:FOLLOW_SECTIONS")
            .await?;
        let bind_launch_key = world
            .look_up("gateway.session_policy:bind_launch_key")
            .await?;
        let launch_key = world.look_up("gateway.session_policy:launch_key").await?;
        let recover_config_secrets = world
            .look_up("gateway.session_policy_credentials:recover_config_secrets")
            .await?;
        let skip = Val::tuple({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(&if world
                        .is_true(&world.get(&policy, "follows_profile").await?)
                        .await?
                    {
                        follow_sections.clone()
                    } else {
                        Val::tuple([])
                    })
                    .await?,
            );
            all_1.extend(world.items(&replaced).await?);
            all_1
        });
        let secrets = if world
            .is_true(&world.get(&old, "config_secret_ref").await?)
            .await?
        {
            world
                .call(
                    &recover_config_secrets,
                    "__call__",
                    Args::new([authority.clone(), old.clone(), skip.clone()]),
                )
                .await?
        } else {
            NewDict::default().done()
        };
        world
            .call(&secrets, "update", Args::new([fresh.clone()]))
            .await?;
        world
            .call(
                &bind_launch_key,
                "__call__",
                Args::new([
                    authority.clone(),
                    session_id.clone(),
                    policy.clone(),
                    world
                        .call(
                            &launch_key,
                            "__call__",
                            Args::new([authority.clone(), old.clone()]),
                        )
                        .await?,
                ])
                .with("config_secrets", secrets.clone()),
            )
            .await
    })
}

/// `gateway.session_policy_refresh:commit_refresh`
fn commit_refresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.shared("ref");
        let mcp_only = locals.take("mcp_only");
        let adopt_only = locals.take("adopt_only");
        let track_mutation = world
            .look_up("gateway.session_runtime_workers:track_mutation")
            .await?;
        world
            .wait(
                call(
                    world,
                    "gateway.session_policy_refresh:refresh_settled",
                    Args::new([
                        authority.clone(),
                        world.get(&ref_.get(), "session_id").await?,
                    ]),
                )
                .await?,
            )
            .await?;
        let refreshes = Shared::of(
            call(
                world,
                "gateway.session_policy_refresh:_in_flight",
                Args::new([authority.clone()]),
            )
            .await?,
        );
        let value_1 = world
            .call(
                &track_mutation,
                "__call__",
                Args::new([
                    authority.clone(),
                    call(
                        world,
                        "gateway.session_policy_refresh:_commit_refresh",
                        Args::new([
                            authority.clone(),
                            ref_.get(),
                            mcp_only.clone(),
                            adopt_only.clone(),
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let task = value_1.clone();
        let new_2 = value_1.clone();
        put_item(
            world,
            &refreshes.get(),
            &world.get(&ref_.get(), "session_id").await?,
            new_2,
        )
        .await?;
        world
            .call(
                &task,
                "add_done_callback",
                Args::new([world.closure(
                    "gateway.session_policy_refresh:commit_refresh.<locals>.<lambda>",
                    &[],
                    commit_refresh_lambda,
                    vec![Param {
                        name: "done",
                        kind: "",
                        default: None,
                    }],
                    &[("ref", &ref_), ("refreshes", &refreshes)],
                )]),
            )
            .await?;
        world
            .wait(call(world, "asyncio:shield", Args::new([task.clone()])).await?)
            .await
    })
}

/// `gateway.session_policy_refresh:commit_refresh.<locals>.<lambda>`
fn commit_refresh_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let done = locals.take("done");
        let ref_ = locals.shared("ref");
        let refreshes = locals.shared("refreshes");
        Ok(
            if is_same(
                &world
                    .call(
                        &refreshes.get(),
                        "get",
                        Args::new([world.get(&ref_.get(), "session_id").await?]),
                    )
                    .await?,
                &done,
            ) {
                world
                    .call(
                        &refreshes.get(),
                        "pop",
                        Args::new([world.get(&ref_.get(), "session_id").await?, Val::None]),
                    )
                    .await?
            } else {
                Val::None
            },
        )
    })
}

/// `gateway.session_policy_refresh:_commit_refresh`
fn commit_refresh_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let ref_ = locals.shared("ref");
        let mcp_only = locals.take("mcp_only");
        let adopt_only = locals.take("adopt_only");
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let tracked_write = world
            .look_up("gateway.session_runtime_workers:tracked_write")
            .await?;
        let prepared = world
            .wait(
                call(
                    world,
                    "asyncio:to_thread",
                    Args::new([
                        world
                            .look_up("gateway.session_policy_refresh:_prepare")
                            .await?,
                        authority.get(),
                        world.get(&ref_.get(), "session_id").await?,
                        mcp_only.clone(),
                        adopt_only.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
        let pending = if !world.is_true(&mcp_only).await? {
            call(
                world,
                "gateway.session_policy_refresh:_pending_adoptions",
                Args::new([authority.get()]),
            )
            .await?
        } else {
            call(world, "builtins:set", Args::default()).await?
        };
        if prepared.is_none() {
            world
                .call(
                    &pending,
                    "discard",
                    Args::new([world.get(&ref_.get(), "session_id").await?]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3, part_4, part_5, part_6] = unpack(world, &prepared).await?;
        let stored = part_1;
        let old = part_2;
        let mut policy = part_3;
        let secrets = part_4;
        let replaced = part_5;
        let generation = part_6;
        if (world
            .is_true(&world.get(&policy, "follows_profile").await?)
            .await?
            && !(world
                .is_true(&world.get(&old, "follows_profile").await?)
                .await?))
            || (!equal(
                world,
                &world.get(&policy, "platform").await?,
                &world.get(&old, "platform").await?,
            )
            .await?)
        {
            world
                .call(
                    &pending,
                    "add",
                    Args::new([world.get(&ref_.get(), "session_id").await?]),
                )
                .await?;
        }
        let moved = Shared::of(Val::Bool(
            !equal(
                world,
                &call(
                    world,
                    "json:loads",
                    Args::new([world.get(&policy, "terminal_json").await?]),
                )
                .await?,
                &call(
                    world,
                    "json:loads",
                    Args::new([world.get(&old, "terminal_json").await?]),
                )
                .await?,
            )
            .await?,
        ));
        policy = call(
            world,
            "gateway.session_policy_refresh:_rebind",
            Args::new([
                authority.get(),
                world.get(&ref_.get(), "session_id").await?,
                old.clone(),
                policy.clone(),
                secrets.clone(),
                replaced.clone(),
            ]),
        )
        .await?;
        world
            .wait(
                world
                    .call(
                        &tracked_write,
                        "__call__",
                        Args::new([
                            authority.get(),
                            call(
                                world,
                                "gateway.session_policy_refresh:partial",
                                Args::new([
                                    world
                                        .get(
                                            &world
                                                .call(
                                                    &authority_persistence,
                                                    "__call__",
                                                    Args::new([authority.get()]),
                                                )
                                                .await?,
                                            "runtime.commit_refreshed_policy",
                                        )
                                        .await?,
                                    world.get(&authority.get(), "epoch").await?,
                                ])
                                .with("session_id", world.get(&ref_.get(), "session_id").await?)
                                .with("old", stored.clone())
                                .with(
                                    "new",
                                    call(
                                        world,
                                        "gateway.session_policy_refresh:asdict",
                                        Args::new([policy.clone()]),
                                    )
                                    .await?,
                                )
                                .with("generation", generation.clone()),
                            )
                            .await?,
                        ])
                        .with(
                            "then",
                            world.closure(
                                "gateway.session_policy_refresh:_commit_refresh.<locals>.<lambda>",
                                &[],
                                commit_refresh_lambda_2,
                                vec![Param {
                                    name: "_generation",
                                    kind: "",
                                    default: None,
                                }],
                                &[("authority", &authority), ("moved", &moved), ("ref", &ref_)],
                            ),
                        ),
                    )
                    .await?,
            )
            .await?;
        world
            .call(
                &pending,
                "discard",
                Args::new([world.get(&ref_.get(), "session_id").await?]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_policy_refresh:_commit_refresh.<locals>.<lambda>`
fn commit_refresh_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let moved = locals.shared("moved");
        let ref_ = locals.shared("ref");
        Ok(call(
            world,
            "gateway.session_policy_refresh:_publish",
            Args::new([authority.get(), ref_.get(), moved.get()]),
        )
        .await?)
    })
}

/// `gateway.session_policy_refresh:drop_session_terminal`
fn drop_session_terminal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let owner_scope = world
            .look_up("gateway.session_authorities:owner_scope")
            .await?;
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let qualify_task_key = world
            .look_up("tools.terminal_tool:_qualify_task_key")
            .await?;
        let clear_session_cwd = world
            .look_up("tools.terminal_tool:clear_session_cwd")
            .await?;
        let cleanup_vm = world
            .look_up("terminal_backends.lifecycle:cleanup_vm")
            .await?;
        let ids = set(
            world,
            vec![
                world.get(&ref_, "session_id").await?,
                world
                    .get(
                        &world
                            .call(
                                &world
                                    .get(
                                        &world
                                            .call(
                                                &authority_persistence,
                                                "__call__",
                                                Args::new([authority.clone()]),
                                            )
                                            .await?,
                                        "bindings",
                                    )
                                    .await?,
                                "receipt",
                                Args::new([world.get(&ref_, "session_id").await?]),
                            )
                            .await?,
                        "current_target",
                    )
                    .await?,
            ],
        )
        .await?;
        let route = world
            .get(
                &item(
                    world,
                    &world.get(&authority, "sessions").await?,
                    &world.get(&ref_, "session_id").await?,
                )
                .await?,
                "route",
            )
            .await?;
        let unbind_turn_workspace = world
            .look_up("gateway.session_policy:unbind_turn_workspace")
            .await?;
        let mut keys = Val::None;
        let mut key = Val::None;
        let scope_1 = world
            .call(&owner_scope, "__call__", Args::new([authority.clone()]))
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            keys = set(world, {
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_6 = Vec::new();
                        all_6.push({
                            let mut shown_7 = String::new();
                            shown_7.push_str("session:");
                            shown_7 += &shown(world, &route, ' ', "").await?;
                            Val::from(shown_7)
                        });
                        all_6.extend(world.items(&ids).await?);
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key_2 = thing_5;
                    all_3.push(
                        world
                            .call(&qualify_task_key, "__call__", Args::new([key_2.clone()]))
                            .await?,
                    );
                }
                all_3
            })
            .await?;
            let mut each_8 = Each::of(
                world,
                &Val::tuple({
                    let mut all_10 = Vec::new();
                    all_10.push(route.clone());
                    all_10.extend(world.items(&ids).await?);
                    all_10
                }),
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                key = thing_9;
                world
                    .call(&unbind_turn_workspace, "__call__", Args::new([key.clone()]))
                    .await?;
                world
                    .call(&clear_session_cwd, "__call__", Args::new([key.clone()]))
                    .await?;
            }
            let forget_turn_cwd = world
                .look_up("gateway.session_terminal_cwd:forget_turn_cwd")
                .await?;
            world
                .call(
                    &forget_turn_cwd,
                    "__call__",
                    Args::new([world.get(&authority, "runner").await?, route.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_11 = Each::of(world, &keys).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            key = thing_12;
            world
                .call(&cleanup_vm, "__call__", Args::new([key.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_policy_refresh:_rebind", rebind),
    code!(
        "gateway.session_policy_refresh:commit_refresh",
        commit_refresh
    ),
    code!(
        "gateway.session_policy_refresh:_commit_refresh",
        commit_refresh_2
    ),
    code!(
        "gateway.session_policy_refresh:drop_session_terminal",
        drop_session_terminal
    ),
];
