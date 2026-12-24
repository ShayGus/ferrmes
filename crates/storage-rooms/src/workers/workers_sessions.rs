//! `persistence.workers.sessions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.sessions:RowAnnotation.from_wire`
fn row_annotation_from_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let annotation = locals.take("annotation");
        world
            .call(
                &cls,
                "__call__",
                Args::default()
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(
                                    world,
                                    &world
                                        .look_up("persistence.workers.sessions:ROW_ANNOTATION_KEYS")
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let key = thing_3;
                                    all_1.push(
                                        world
                                            .call(&annotation, "get", Args::new([key.clone()]))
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

/// `persistence.workers.sessions:RowAnnotation.as_wire`
fn row_annotation_as_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "builtins:zip",
                Args::new([
                    world
                        .look_up("persistence.workers.sessions:ROW_ANNOTATION_KEYS")
                        .await?,
                    Val::tuple([
                        world.get(&this, "row_id").await?,
                        world.get(&this, "timestamp").await?,
                        world.get(&this, "db_row_snapshot").await?,
                        world.get(&this, "canonical_row").await?,
                        world.get(&this, "message_uid").await?,
                        world.get(&this, "tool_call_uids").await?,
                        world.get(&this, "tool_call_uid").await?,
                    ]),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_session_title`
fn worker_session_verbs_set_session_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_session_title_source`
fn worker_session_verbs_set_session_title_source(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.next_session_title`
fn worker_session_verbs_next_session_title(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.touch_session_activity`
fn worker_session_verbs_touch_session_activity(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.clear_session_activity`
fn worker_session_verbs_clear_session_activity(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_session_billing_route`
fn worker_session_verbs_set_session_billing_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_latest_user_api_content`
fn worker_session_verbs_set_latest_user_api_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_message_api_content`
fn worker_session_verbs_set_message_api_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_user_message_content`
fn worker_session_verbs_set_user_message_content(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.create_session`
fn worker_session_verbs_create_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.end_session`
fn worker_session_verbs_end_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.session_lifecycle`
fn worker_session_verbs_session_lifecycle(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_session_system_prompt`
fn worker_session_verbs_set_session_system_prompt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.patch_session_sidecars`
fn worker_session_verbs_patch_session_sidecars(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.set_session_tool_pin`
fn worker_session_verbs_set_session_tool_pin(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.latest_conversation_role`
fn worker_session_verbs_latest_conversation_role(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.message_role`
fn worker_session_verbs_message_role(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.append_transcript`
fn worker_session_verbs_append_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.sessions:WorkerSessionVerbs.record_tool_dispatch`
fn worker_session_verbs_record_tool_dispatch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.sessions:RowAnnotation.from_wire",
        row_annotation_from_wire
    ),
    code!(
        "persistence.workers.sessions:RowAnnotation.as_wire",
        row_annotation_as_wire
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_session_title",
        worker_session_verbs_set_session_title
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_session_title_source",
        worker_session_verbs_set_session_title_source
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.next_session_title",
        worker_session_verbs_next_session_title
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.touch_session_activity",
        worker_session_verbs_touch_session_activity
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.clear_session_activity",
        worker_session_verbs_clear_session_activity
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_session_billing_route",
        worker_session_verbs_set_session_billing_route
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_latest_user_api_content",
        worker_session_verbs_set_latest_user_api_content
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_message_api_content",
        worker_session_verbs_set_message_api_content
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_user_message_content",
        worker_session_verbs_set_user_message_content
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.create_session",
        worker_session_verbs_create_session
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.end_session",
        worker_session_verbs_end_session
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.session_lifecycle",
        worker_session_verbs_session_lifecycle
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_session_system_prompt",
        worker_session_verbs_set_session_system_prompt
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.patch_session_sidecars",
        worker_session_verbs_patch_session_sidecars
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.set_session_tool_pin",
        worker_session_verbs_set_session_tool_pin
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.latest_conversation_role",
        worker_session_verbs_latest_conversation_role
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.message_role",
        worker_session_verbs_message_role
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.append_transcript",
        worker_session_verbs_append_transcript
    ),
    code!(
        "persistence.workers.sessions:WorkerSessionVerbs.record_tool_dispatch",
        worker_session_verbs_record_tool_dispatch
    ),
];
