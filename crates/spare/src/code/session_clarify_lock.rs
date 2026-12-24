//! `gateway.session_clarify_lock` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_clarify_lock:clarify_lock`
fn clarify_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connection = locals.take("connection");
        let params = locals.take("params");
        let lock_answer = world
            .look_up("gateway.session_server_requests:lock_answer")
            .await?;
        let may_settle = Shared::of(
            world
                .look_up("gateway.session_server_requests:may_settle")
                .await?,
        );
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&params, "get", Args::new([text("request_id")]))
                    .await?,
                world
                    .call(&params, "get", Args::new([text("question_id")]))
                    .await?,
            ]),
        )
        .await?;
        let request_id = part_1;
        let question_id = part_2;
        if !(world
            .is_instance(&request_id, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&request_id).await?
            || !(world
                .is_instance(&question_id, &world.name("builtins:str")?)
                .await?)
            || !world.is_true(&question_id).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_clarify_lock:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut answer = world
            .call(&params, "get", Args::new([text("answer"), text("")]))
            .await?;
        if !answer.is_none()
            && !(world
                .is_instance(&answer, &world.name("builtins:str")?)
                .await?)
        {
            answer = call(
                world,
                "json:dumps",
                Args::new([answer.clone()]).with("ensure_ascii", Val::Bool(false)),
            )
            .await?;
        }
        let [part_3, part_4] = unpack(
            world,
            &Val::tuple([
                world.get(&connection, "authority").await?,
                world.get(&connection, "actor").await?,
            ]),
        )
        .await?;
        let authority = Shared::of(part_3);
        let actor = Shared::of(part_4);
        let entitled = world.closure(
            "gateway.session_clarify_lock:clarify_lock.<locals>.entitled",
            &[],
            clarify_lock_entitled,
            vec![
                Param {
                    name: "session_id",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "events",
                    kind: "",
                    default: None,
                },
            ],
            &[
                ("actor", &actor),
                ("authority", &authority),
                ("may_settle", &may_settle),
            ],
        );
        let mut remaining = Val::None;
        let mut done_5 = block(async {
            remaining = world
                .call(
                    &lock_answer,
                    "__call__",
                    Args::new([request_id.clone(), question_id.clone(), answer.clone()])
                        .with("session_ok", entitled.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                done_5 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_clarify_lock:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if remaining.is_none() {
            return Ok({
                let new_7 = NewDict::default();
                new_7.put(text("status"), text("expired"));
                new_7.done()
            });
        }
        Ok({
            let new_8 = NewDict::default();
            new_8.put(text("status"), text("ok"));
            new_8.put(text("remaining"), remaining.clone());
            new_8.done()
        })
    })
}

/// `gateway.session_clarify_lock:clarify_lock.<locals>.entitled`
fn clarify_lock_entitled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let events = locals.take("events");
        let actor = locals.shared("actor");
        let authority = locals.shared("authority");
        let may_settle = locals.shared("may_settle");
        world
            .call(
                &may_settle.get(),
                "__call__",
                Args::new([
                    authority.get(),
                    actor.get(),
                    session_id.clone(),
                    events.clone(),
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.session_clarify_lock:clarify_lock",
    clarify_lock
)];
