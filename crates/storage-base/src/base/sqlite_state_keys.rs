//! `persistence.sqlite._state.keys` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{
    code,
    code::{
        Args, BoxFuture, Locals, Names, NewDict, Op, Result, Val, call, equal, item, list, op,
        ordered, shown, slice, text, unpack,
    },
};

/// `persistence.sqlite._state.keys:cron_request_id`
fn cron_request_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let execution_id = locals.take("execution_id");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.sqlite._state.keys:CRON_REQUEST_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &job_id, ' ', "").await?;
            shown_1.push(':');
            shown_1 += &shown(world, &execution_id, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `persistence.sqlite._state.keys:prefix_range`
fn prefix_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        Ok(Val::tuple([
            prefix.clone(),
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &prefix,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                &call(
                    world,
                    "builtins:chr",
                    Args::new([op(
                        world,
                        Op::Add,
                        &call(
                            world,
                            "builtins:ord",
                            Args::new([item(world, &prefix, &Val::Int(-1)).await?]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?,
        ]))
    })
}

/// `persistence.sqlite._state.keys:cron_request_range`
fn cron_request_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        call(
            world,
            "persistence.sqlite._state.keys:prefix_range",
            Args::new([call(
                world,
                "persistence.sqlite._state.keys:cron_request_id",
                Args::new([job_id.clone(), text("")]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.sqlite._state.keys:cron_run_from_request`
fn cron_run_from_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_id = locals.take("request_id");
        let mut job_id = locals.take("job_id");
        if !(world
            .is_instance(&request_id, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &request_id,
                            "startswith",
                            Args::new([world
                                .look_up("persistence.sqlite._state.keys:CRON_REQUEST_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut execution_id = Val::None;
        if job_id.is_none() {
            let rest = item(
                world,
                &request_id,
                &slice(
                    world,
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.sqlite._state.keys:CRON_REQUEST_PREFIX")
                            .await?]),
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            if !equal(
                world,
                &world.call(&rest, "count", Args::new([text(":")])).await?,
                &Val::Int(1),
            )
            .await?
            {
                return Ok(Val::None);
            }
            let [part_1, part_2, part_3] = unpack(
                world,
                &world
                    .call(&rest, "partition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            job_id = part_1;
            let _unused = part_2;
            execution_id = part_3;
        } else {
            let prefix = call(
                world,
                "persistence.sqlite._state.keys:cron_request_id",
                Args::new([job_id.clone(), text("")]),
            )
            .await?;
            execution_id = if world
                .is_true(
                    &world
                        .call(&request_id, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                item(
                    world,
                    &request_id,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                text("")
            };
        }
        Ok(
            if world.is_true(&job_id).await? && world.is_true(&execution_id).await? {
                Val::tuple([job_id.clone(), execution_id.clone()])
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.sqlite._state.keys:legacy_cron_run_job`
fn legacy_cron_run_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let match_ = world
            .call(
                &world
                    .look_up("persistence.sqlite._state.keys:_LEGACY_CRON_RUN_ID")
                    .await?,
                "match",
                Args::new([call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = session_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.sqlite._state.keys:admission_fingerprint`
fn admission_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical_target = locals.take("canonical_target");
        let payload = locals.take("payload");
        let encoded = world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("target"), canonical_target.clone());
                        new_1.put(text("payload"), payload.clone());
                        new_1.done()
                    }])
                    .with("ensure_ascii", Val::Bool(false))
                    .with("sort_keys", Val::Bool(true))
                    .with("separators", Val::tuple([text(","), text(":")]))
                    .with("allow_nan", Val::Bool(false)),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]).with("errors", text("surrogatepass")),
            )
            .await?;
        world
            .call(
                &call(world, "hashlib:sha256", Args::new([encoded.clone()])).await?,
                "hexdigest",
                Args::default(),
            )
            .await
    })
}

/// `persistence.sqlite._state.keys:local_identity`
fn local_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_id = locals.take("profile_id");
        let principal_id = locals.take("principal_id");
        let request_id = locals.take("request_id");
        let identity = call(
            world,
            "json:dumps",
            Args::new([list(vec![
                profile_id.clone(),
                principal_id.clone(),
                request_id.clone(),
            ])])
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        op(
            world,
            Op::Add,
            &text("local-"),
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world.call(&identity, "encode", Args::default()).await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
        )
        .await
    })
}

/// `persistence.sqlite._state.keys:profile_from_session_key_namespace`
fn profile_from_session_key_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let namespace = locals.take("namespace");
        if equal(world, &namespace, &text("main")).await? {
            return Ok(text("default"));
        }
        Ok(if equal(world, &namespace, &text("main~")).await? {
            text("main")
        } else {
            namespace.clone()
        })
    })
}

/// `persistence.sqlite._state.keys:profile_from_session_key`
fn profile_from_session_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_key = locals.take("session_key");
        if !world.is_true(&session_key).await? {
            return Ok(Val::None);
        }
        let parts = world
            .call(
                &call(world, "builtins:str", Args::new([session_key.clone()])).await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("agent"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.sqlite._state.keys:profile_from_session_key_namespace",
            Args::new([{
                let first_1 = item(world, &parts, &Val::Int(1)).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("main")
                }
            }]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.keys:cron_request_id",
        cron_request_id
    ),
    code!("persistence.sqlite._state.keys:prefix_range", prefix_range),
    code!(
        "persistence.sqlite._state.keys:cron_request_range",
        cron_request_range
    ),
    code!(
        "persistence.sqlite._state.keys:cron_run_from_request",
        cron_run_from_request
    ),
    code!(
        "persistence.sqlite._state.keys:legacy_cron_run_job",
        legacy_cron_run_job
    ),
    code!(
        "persistence.sqlite._state.keys:admission_fingerprint",
        admission_fingerprint
    ),
    code!(
        "persistence.sqlite._state.keys:local_identity",
        local_identity
    ),
    code!(
        "persistence.sqlite._state.keys:profile_from_session_key_namespace",
        profile_from_session_key_namespace
    ),
    code!(
        "persistence.sqlite._state.keys:profile_from_session_key",
        profile_from_session_key
    ),
];
