//! `gateway.session_routing_state` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_routing_state:RoutingIndexState.route_keys_for_sessions_locked`
fn routing_index_state_route_keys_for_sessions_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let live = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "entries").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let entry = part_5;
                if !(contains(world, &session_ids, &world.get(&entry, "session_id").await?).await?)
                {
                    continue;
                }
                all_1.push(key.clone());
            }
            all_1
        });
        let held = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "unparsed_routes").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let key = part_9;
                let data = part_10;
                if !(contains(
                    world,
                    &session_ids,
                    &item(world, &data, &text("session_id")).await?,
                )
                .await?)
                {
                    continue;
                }
                all_6.push(key.clone());
            }
            all_6
        });
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([op(world, Op::Add, &live, &held).await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `gateway.session_routing_state:RoutingIndexState.drop_routes_locked`
fn routing_index_state_drop_routes_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let keys = locals.take("keys");
        let mut index = Val::None;
        let mut each_1 = Each::of(world, &keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world.get(&this, "entries").await?,
                    world.get(&this, "unparsed_routes").await?,
                    world.get(&this, "key_revisions").await?,
                    world.get(&this, "key_persistence_fences").await?,
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                index = thing_4;
                world
                    .call(&index, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `gateway.session_routing_state:RoutingIndexState.next_full_snapshot_generation_locked`
fn routing_index_state_next_full_snapshot_generation_locked(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "last_full_snapshot_generation",
                world
                    .call(&this, "next_generation_locked", Args::default())
                    .await?,
            )
            .await?;
        world.get(&this, "last_full_snapshot_generation").await
    })
}

/// `gateway.session_routing_state:RoutingIndexState.bump_key_revision_locked`
fn routing_index_state_bump_key_revision_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let value_1 = world
            .call(&this, "next_generation_locked", Args::default())
            .await?;
        let new_2 = value_1.clone();
        put_item(
            world,
            &world.get(&this, "key_revisions").await?,
            &session_key,
            new_2,
        )
        .await?;
        let revision = value_1.clone();
        Ok(revision.clone())
    })
}

/// `gateway.session_routing_state:RoutingIndexState.fence_route_locked`
fn routing_index_state_fence_route_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        let entry_json = locals.take("entry_json");
        let revision = world
            .call(
                &this,
                "bump_key_revision_locked",
                Args::new([session_key.clone()]),
            )
            .await?;
        let fences = world.get(&this, "key_persistence_fences").await?;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 =
                    Each::of(world, &world.call(&fences, "items", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let k = part_6;
                    let [part_8, part_9] = unpack(world, &part_7).await?;
                    let rev = part_8;
                    let _unused = part_9;
                    if !(ordered(
                        world,
                        &rev,
                        &world.get(&this, "persisted_routing_generation").await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(k.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let stale = thing_2;
            remove_item(world, &fences, &stale).await?;
        }
        put_item(
            world,
            &fences,
            &session_key,
            Val::tuple([revision.clone(), entry_json.clone()]),
        )
        .await?;
        Ok(revision.clone())
    })
}

/// `gateway.session_routing_state:RoutingIndexState.key_write_lock`
fn routing_index_state_key_write_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_key = locals.take("session_key");
        item(
            world,
            &world.get(&this, "entry_write_stripes").await?,
            &op(
                world,
                Op::Mod,
                &call(world, "builtins:hash", Args::new([session_key.clone()])).await?,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "entry_write_stripes").await?]),
                )
                .await?,
            )
            .await?,
        )
        .await
    })
}

/// `gateway.session_routing_state:SessionStoreHost._lazy`
fn session_store_host_lazy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let factory = locals.take("factory");
        let mut value = Val::None;
        if {
            value = call(
                world,
                "builtins:getattr",
                Args::new([this.clone(), name.clone(), Val::None]),
            )
            .await?;
            value.clone()
        }
        .is_none()
        {
            call(
                world,
                "builtins:setattr",
                Args::new([this.clone(), name.clone(), {
                    value = world.call(&factory, "__call__", Args::default()).await?;
                    value.clone()
                }]),
            )
            .await?;
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_routing_state:RoutingIndexState.route_keys_for_sessions_locked",
        routing_index_state_route_keys_for_sessions_locked
    ),
    code!(
        "gateway.session_routing_state:RoutingIndexState.drop_routes_locked",
        routing_index_state_drop_routes_locked
    ),
    code!(
        "gateway.session_routing_state:RoutingIndexState.next_full_snapshot_generation_locked",
        routing_index_state_next_full_snapshot_generation_locked
    ),
    code!(
        "gateway.session_routing_state:RoutingIndexState.bump_key_revision_locked",
        routing_index_state_bump_key_revision_locked
    ),
    code!(
        "gateway.session_routing_state:RoutingIndexState.fence_route_locked",
        routing_index_state_fence_route_locked
    ),
    code!(
        "gateway.session_routing_state:RoutingIndexState.key_write_lock",
        routing_index_state_key_write_lock
    ),
    code!(
        "gateway.session_routing_state:SessionStoreHost._lazy",
        session_store_host_lazy
    ),
];
