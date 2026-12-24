//! `persistence.gateway.hosted_rooms` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.gateway.hosted_rooms:grant_digest`
fn grant_digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let grant = locals.take("grant");
        world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(&grant, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `persistence.gateway.hosted_rooms:room_grant_hard_expiry`
fn room_grant_hard_expiry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let grant = locals.take("grant");
        let now = locals.take("now");
        let mut done_1 = block(async {
            let [part_2, part_3, part_4] = unpack(
                world,
                &world
                    .call(&grant, "partition", Args::new([text(".")]))
                    .await?,
            )
            .await?;
            let encoded = part_2;
            let separator = part_3;
            let signature = part_4;
            if !world.is_true(&separator).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("room grant is invalid")]),
                    )
                    .await?,
                )
                .await);
            }
            let [part_8, part_9] = unpack(
                world,
                &world
                    .iterator(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 =
                            Each::of(world, &Val::tuple([encoded.clone(), signature.clone()]))
                                .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let part = thing_7;
                            all_5.push(
                                call(
                                    world,
                                    "base64:urlsafe_b64decode",
                                    Args::new([op(
                                        world,
                                        Op::Add,
                                        &part,
                                        &op(
                                            world,
                                            Op::Mul,
                                            &text("="),
                                            &op(
                                                world,
                                                Op::Mod,
                                                &negative(
                                                    world,
                                                    &call(
                                                        world,
                                                        "builtins:len",
                                                        Args::new([part.clone()]),
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                                &Val::Int(4),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_5
                    }))
                    .await?,
            )
            .await?;
            let payload = part_8;
            let _unused = part_9;
            let claims = call(
                world,
                "json:loads",
                Args::new([world
                    .call(&payload, "decode", Args::new([text("ascii")]))
                    .await?]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(
                            &claims,
                            "get",
                            Args::new([
                                text("status_expires_at"),
                                item(world, &claims, &text("expires_at")).await?,
                            ]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        op(
                            world,
                            Op::Add,
                            &if now.is_none() {
                                call(world, "time:time", Args::default()).await?
                            } else {
                                now.clone()
                            },
                            &world
                                .look_up("persistence.gateway.hosted_rooms:MAX_OWED_REVOKE_SECONDS")
                                .await?,
                        )
                        .await?,
                    ));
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

/// `persistence.gateway.hosted_rooms:_OneMessage.__init__`
fn one_message_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        world
            .call(
                &world.name("builtins:Exception")?,
                "__init__",
                Args::new([this.clone(), message.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.gateway.hosted_rooms:_task_identifier`
fn task_identifier(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = locals.take("value");
        let label = locals.take("label");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.gateway.hosted_rooms:DriverValidationError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &label, ' ', "").await?;
                        shown_1.push_str(" must be a string");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        value = world.call(&value, "strip", Args::default()).await?;
        if !world.is_true(&value).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &world
                    .look_up("persistence.gateway.hosted_rooms:_MAX_IDENTIFIER_CHARS")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("persistence.gateway.hosted_rooms:_IDENTIFIER_RE")
                                .await?,
                            "fullmatch",
                            Args::new([value.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.gateway.hosted_rooms:DriverValidationError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("invalid ");
                        shown_2 += &shown(world, &label, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `persistence.gateway.hosted_rooms:HostedTaskIdentity.__post_init__`
fn hosted_task_identity_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("room_id"),
                text("task_id"),
                text("thread_id"),
                text("turn_id"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let field = thing_2;
            call(
                world,
                "builtins:object.__setattr__",
                Args::new([
                    this.clone(),
                    field.clone(),
                    call(
                        world,
                        "persistence.gateway.hosted_rooms:_task_identifier",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([this.clone(), field.clone()]),
                        )
                        .await?])
                        .with("label", field.clone()),
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.claim_owner`
fn hosted_room_repository_claim_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.create_room`
fn hosted_room_repository_create_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.bind_transport`
fn hosted_room_repository_bind_transport(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.label_room_session`
fn hosted_room_repository_label_room_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.ensure_room_member_session`
fn hosted_room_repository_ensure_room_member_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.rename_room`
fn hosted_room_repository_rename_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.replace_members`
fn hosted_room_repository_replace_members(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.append_event`
fn hosted_room_repository_append_event(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.save_room_settings`
fn hosted_room_repository_save_room_settings(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.disband_room`
fn hosted_room_repository_disband_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.claim_authority`
fn hosted_room_repository_claim_authority(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.claim_router_call`
fn hosted_room_repository_claim_router_call(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.release_router_call`
fn hosted_room_repository_release_router_call(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.record_member_home`
fn hosted_room_repository_record_member_home(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.member_homes`
fn hosted_room_repository_member_homes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.record_attempt_home`
fn hosted_room_repository_record_attempt_home(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.attempt_home`
fn hosted_room_repository_attempt_home(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.stopping_attempt_homes`
fn hosted_room_repository_stopping_attempt_homes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.prune_disbanded_rooms`
fn hosted_room_repository_prune_disbanded_rooms(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.owner`
fn hosted_room_repository_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.owned_rooms`
fn hosted_room_repository_owned_rooms(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.probe_room_owner`
fn hosted_room_repository_probe_room_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.transport_binding`
fn hosted_room_repository_transport_binding(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.member_authorized`
fn hosted_room_repository_member_authorized(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.list_rooms`
fn hosted_room_repository_list_rooms(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.room_state`
fn hosted_room_repository_room_state(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.read_events`
fn hosted_room_repository_read_events(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.probe_hosted_room`
fn hosted_room_repository_probe_hosted_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.group_chat_rooms`
fn hosted_room_repository_group_chat_rooms(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.latest_event_payload`
fn hosted_room_repository_latest_event_payload(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.event_by_id`
fn hosted_room_repository_event_by_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.fenced_room_ids`
fn hosted_room_repository_fenced_room_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.record_room_handoff`
fn hosted_room_repository_record_room_handoff(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.handed_room_ids`
fn hosted_room_repository_handed_room_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomRepository.import_fenced_rooms`
fn hosted_room_repository_import_fenced_rooms(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.upsert_room_link_record`
fn hosted_room_peer_repository_upsert_room_link_record(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.retire_room_link_records`
fn hosted_room_peer_repository_retire_room_link_records(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.owe_room_grant_revoke`
fn hosted_room_peer_repository_owe_room_grant_revoke(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.hold_room_grant_revoke`
fn hosted_room_peer_repository_hold_room_grant_revoke(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.settle_room_grant_revoke`
fn hosted_room_peer_repository_settle_room_grant_revoke(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.drop_remote_run_receipt`
fn hosted_room_peer_repository_drop_remote_run_receipt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.update_room_link_status`
fn hosted_room_peer_repository_update_room_link_status(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.delete_room_link_records`
fn hosted_room_peer_repository_delete_room_link_records(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.revoke_room_grant_scope`
fn hosted_room_peer_repository_revoke_room_grant_scope(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.reserve_peer_room`
fn hosted_room_peer_repository_reserve_peer_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.upsert_remote_run_receipt`
fn hosted_room_peer_repository_upsert_remote_run_receipt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.list_room_link_records`
fn hosted_room_peer_repository_list_room_link_records(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.room_grant_is_revoked`
fn hosted_room_peer_repository_room_grant_is_revoked(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.peer_room_grant_is_current`
fn hosted_room_peer_repository_peer_room_grant_is_current(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.probe_peer_room_reservation`
fn hosted_room_peer_repository_probe_peer_room_reservation(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.remote_run_receipt`
fn hosted_room_peer_repository_remote_run_receipt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.room_has_peer_obligations`
fn hosted_room_peer_repository_room_has_peer_obligations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.owes_room_grant_revokes`
fn hosted_room_peer_repository_owes_room_grant_revokes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.due_room_grant_revokes`
fn hosted_room_peer_repository_due_room_grant_revokes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPeerRepository.held_room_grant_revokes`
fn hosted_room_peer_repository_held_room_grant_revokes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.ingest_page`
fn hosted_room_replica_repository_ingest_page(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.promote_replica`
fn hosted_room_replica_repository_promote_replica(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.demote_room`
fn hosted_room_replica_repository_demote_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.replica_state`
fn hosted_room_replica_repository_replica_state(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.acquire_lease`
fn hosted_room_driver_repository_acquire_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.renew_lease`
fn hosted_room_driver_repository_renew_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.release_lease`
fn hosted_room_driver_repository_release_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.admit_task`
fn hosted_room_driver_repository_admit_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.start_task`
fn hosted_room_driver_repository_start_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.settle_task`
fn hosted_room_driver_repository_settle_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.settle_stopping_task`
fn hosted_room_driver_repository_settle_stopping_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.resolve_indeterminate_task`
fn hosted_room_driver_repository_resolve_indeterminate_task(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.resolve_indeterminate_cancellation`
fn hosted_room_driver_repository_resolve_indeterminate_cancellation(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_indeterminate_task`
fn hosted_room_driver_repository_requeue_indeterminate_task(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.defer_indeterminate_task`
fn hosted_room_driver_repository_defer_indeterminate_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.defer_unconfirmed_stop`
fn hosted_room_driver_repository_defer_unconfirmed_stop(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_deferred_task`
fn hosted_room_driver_repository_requeue_deferred_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.reopen_deferred_task`
fn hosted_room_driver_repository_reopen_deferred_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.mark_attempt_indeterminate`
fn hosted_room_driver_repository_mark_attempt_indeterminate(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_not_admitted_task`
fn hosted_room_driver_repository_requeue_not_admitted_task(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.cancel_task`
fn hosted_room_driver_repository_cancel_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.begin_task_cancel`
fn hosted_room_driver_repository_begin_task_cancel(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.complete_task_cancel`
fn hosted_room_driver_repository_complete_task_cancel(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.recover_room`
fn hosted_room_driver_repository_recover_room(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.prune_published_terminal_tasks`
fn hosted_room_driver_repository_prune_published_terminal_tasks(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.get_task`
fn hosted_room_driver_repository_get_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.list_tasks`
fn hosted_room_driver_repository_list_tasks(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.room_task_summary`
fn hosted_room_driver_repository_room_task_summary(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.room_change_rows`
fn hosted_room_driver_repository_room_change_rows(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomDriverRepository.get_task_for_turn`
fn hosted_room_driver_repository_get_task_for_turn(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.snapshot`
fn hosted_room_policy_repository_snapshot(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.compact_completed`
fn hosted_room_policy_repository_compact_completed(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.publication_exists`
fn hosted_room_policy_repository_publication_exists(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.events_for_task`
fn hosted_room_policy_repository_events_for_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.prepare`
fn hosted_room_attachment_repository_prepare(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.put`
fn hosted_room_attachment_repository_put(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.commit_message_with_receipt`
fn hosted_room_attachment_repository_commit_message_with_receipt(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.abort_message_commit`
fn hosted_room_attachment_repository_abort_message_commit(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read`
fn hosted_room_attachment_repository_read(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.describe`
fn hosted_room_attachment_repository_describe(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read_range`
fn hosted_room_attachment_repository_read_range(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read_viewer`
fn hosted_room_attachment_repository_read_viewer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.gateway.hosted_rooms:grant_digest",
        grant_digest
    ),
    code!(
        "persistence.gateway.hosted_rooms:room_grant_hard_expiry",
        room_grant_hard_expiry
    ),
    code!(
        "persistence.gateway.hosted_rooms:_OneMessage.__init__",
        one_message_init
    ),
    code!(
        "persistence.gateway.hosted_rooms:_task_identifier",
        task_identifier
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedTaskIdentity.__post_init__",
        hosted_task_identity_post_init
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.claim_owner",
        hosted_room_repository_claim_owner
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.create_room",
        hosted_room_repository_create_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.bind_transport",
        hosted_room_repository_bind_transport
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.label_room_session",
        hosted_room_repository_label_room_session
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.ensure_room_member_session",
        hosted_room_repository_ensure_room_member_session
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.rename_room",
        hosted_room_repository_rename_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.replace_members",
        hosted_room_repository_replace_members
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.append_event",
        hosted_room_repository_append_event
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.save_room_settings",
        hosted_room_repository_save_room_settings
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.disband_room",
        hosted_room_repository_disband_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.claim_authority",
        hosted_room_repository_claim_authority
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.claim_router_call",
        hosted_room_repository_claim_router_call
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.release_router_call",
        hosted_room_repository_release_router_call
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.record_member_home",
        hosted_room_repository_record_member_home
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.member_homes",
        hosted_room_repository_member_homes
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.record_attempt_home",
        hosted_room_repository_record_attempt_home
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.attempt_home",
        hosted_room_repository_attempt_home
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.stopping_attempt_homes",
        hosted_room_repository_stopping_attempt_homes
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.prune_disbanded_rooms",
        hosted_room_repository_prune_disbanded_rooms
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.owner",
        hosted_room_repository_owner
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.owned_rooms",
        hosted_room_repository_owned_rooms
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.probe_room_owner",
        hosted_room_repository_probe_room_owner
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.transport_binding",
        hosted_room_repository_transport_binding
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.member_authorized",
        hosted_room_repository_member_authorized
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.list_rooms",
        hosted_room_repository_list_rooms
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.room_state",
        hosted_room_repository_room_state
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.read_events",
        hosted_room_repository_read_events
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.probe_hosted_room",
        hosted_room_repository_probe_hosted_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.group_chat_rooms",
        hosted_room_repository_group_chat_rooms
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.latest_event_payload",
        hosted_room_repository_latest_event_payload
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.event_by_id",
        hosted_room_repository_event_by_id
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.fenced_room_ids",
        hosted_room_repository_fenced_room_ids
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.record_room_handoff",
        hosted_room_repository_record_room_handoff
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.handed_room_ids",
        hosted_room_repository_handed_room_ids
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomRepository.import_fenced_rooms",
        hosted_room_repository_import_fenced_rooms
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.upsert_room_link_record",
        hosted_room_peer_repository_upsert_room_link_record
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.retire_room_link_records",
        hosted_room_peer_repository_retire_room_link_records
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.owe_room_grant_revoke",
        hosted_room_peer_repository_owe_room_grant_revoke
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.hold_room_grant_revoke",
        hosted_room_peer_repository_hold_room_grant_revoke
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.settle_room_grant_revoke",
        hosted_room_peer_repository_settle_room_grant_revoke
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.drop_remote_run_receipt",
        hosted_room_peer_repository_drop_remote_run_receipt
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.update_room_link_status",
        hosted_room_peer_repository_update_room_link_status
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.delete_room_link_records",
        hosted_room_peer_repository_delete_room_link_records
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.revoke_room_grant_scope",
        hosted_room_peer_repository_revoke_room_grant_scope
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.reserve_peer_room",
        hosted_room_peer_repository_reserve_peer_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.upsert_remote_run_receipt",
        hosted_room_peer_repository_upsert_remote_run_receipt
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.list_room_link_records",
        hosted_room_peer_repository_list_room_link_records
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.room_grant_is_revoked",
        hosted_room_peer_repository_room_grant_is_revoked
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.peer_room_grant_is_current",
        hosted_room_peer_repository_peer_room_grant_is_current
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.probe_peer_room_reservation",
        hosted_room_peer_repository_probe_peer_room_reservation
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.remote_run_receipt",
        hosted_room_peer_repository_remote_run_receipt
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.room_has_peer_obligations",
        hosted_room_peer_repository_room_has_peer_obligations
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.owes_room_grant_revokes",
        hosted_room_peer_repository_owes_room_grant_revokes
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.due_room_grant_revokes",
        hosted_room_peer_repository_due_room_grant_revokes
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPeerRepository.held_room_grant_revokes",
        hosted_room_peer_repository_held_room_grant_revokes
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.ingest_page",
        hosted_room_replica_repository_ingest_page
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.promote_replica",
        hosted_room_replica_repository_promote_replica
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.demote_room",
        hosted_room_replica_repository_demote_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomReplicaRepository.replica_state",
        hosted_room_replica_repository_replica_state
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.acquire_lease",
        hosted_room_driver_repository_acquire_lease
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.renew_lease",
        hosted_room_driver_repository_renew_lease
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.release_lease",
        hosted_room_driver_repository_release_lease
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.admit_task",
        hosted_room_driver_repository_admit_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.start_task",
        hosted_room_driver_repository_start_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.settle_task",
        hosted_room_driver_repository_settle_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.settle_stopping_task",
        hosted_room_driver_repository_settle_stopping_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.resolve_indeterminate_task",
        hosted_room_driver_repository_resolve_indeterminate_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.resolve_indeterminate_cancellation",
        hosted_room_driver_repository_resolve_indeterminate_cancellation
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_indeterminate_task",
        hosted_room_driver_repository_requeue_indeterminate_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.defer_indeterminate_task",
        hosted_room_driver_repository_defer_indeterminate_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.defer_unconfirmed_stop",
        hosted_room_driver_repository_defer_unconfirmed_stop
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_deferred_task",
        hosted_room_driver_repository_requeue_deferred_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.reopen_deferred_task",
        hosted_room_driver_repository_reopen_deferred_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.mark_attempt_indeterminate",
        hosted_room_driver_repository_mark_attempt_indeterminate
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.requeue_not_admitted_task",
        hosted_room_driver_repository_requeue_not_admitted_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.cancel_task",
        hosted_room_driver_repository_cancel_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.begin_task_cancel",
        hosted_room_driver_repository_begin_task_cancel
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.complete_task_cancel",
        hosted_room_driver_repository_complete_task_cancel
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.recover_room",
        hosted_room_driver_repository_recover_room
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.prune_published_terminal_tasks",
        hosted_room_driver_repository_prune_published_terminal_tasks
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.get_task",
        hosted_room_driver_repository_get_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.list_tasks",
        hosted_room_driver_repository_list_tasks
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.room_task_summary",
        hosted_room_driver_repository_room_task_summary
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.room_change_rows",
        hosted_room_driver_repository_room_change_rows
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomDriverRepository.get_task_for_turn",
        hosted_room_driver_repository_get_task_for_turn
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.snapshot",
        hosted_room_policy_repository_snapshot
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.compact_completed",
        hosted_room_policy_repository_compact_completed
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.publication_exists",
        hosted_room_policy_repository_publication_exists
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomPolicyRepository.events_for_task",
        hosted_room_policy_repository_events_for_task
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.prepare",
        hosted_room_attachment_repository_prepare
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.put",
        hosted_room_attachment_repository_put
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.commit_message_with_receipt",
        hosted_room_attachment_repository_commit_message_with_receipt
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.abort_message_commit",
        hosted_room_attachment_repository_abort_message_commit
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read",
        hosted_room_attachment_repository_read
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.describe",
        hosted_room_attachment_repository_describe
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read_range",
        hosted_room_attachment_repository_read_range
    ),
    code!(
        "persistence.gateway.hosted_rooms:HostedRoomAttachmentRepository.read_viewer",
        hosted_room_attachment_repository_read_viewer
    ),
];
