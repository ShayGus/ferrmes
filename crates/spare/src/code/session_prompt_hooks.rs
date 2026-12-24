//! `gateway.session_prompt_hooks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_prompt_hooks:_Opened.payload`
fn opened_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("session_id"), world.get(&this, "session_id").await?);
            new_1.put(text("kind"), world.get(&this, "kind").await?);
            new_1.put(text("prompt_id"), world.get(&this, "prompt_id").await?);
            new_1.put(
                text("execution_generation"),
                world.get(&this, "execution_generation").await?,
            );
            new_1.done()
        })
    })
}

/// `gateway.session_prompt_hooks:control_opened`
fn control_opened(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let controls = locals.take("controls");
        let prompt_id = locals.take("prompt_id");
        let table = world.get(&controls, "pending").await?;
        let held = world
            .call(&table, "get", Args::new([prompt_id.clone()]))
            .await?;
        if held.is_none()
            || (contains(world, &world.get(&table, "observed").await?, &prompt_id).await?)
        {
            return Ok(Val::None);
        }
        let prompt = item(world, &held, &Val::Int(1)).await?;
        let opened = call(
            world,
            "gateway.session_prompt_hooks:_Opened",
            Args::new([
                authority.clone(),
                session_id.clone(),
                item(world, &prompt, &text("kind")).await?,
                prompt_id.clone(),
                world
                    .call(&prompt, "get", Args::new([text("execution_generation")]))
                    .await?,
            ]),
        )
        .await?;
        let new_1 = opened.clone();
        put_item(
            world,
            &world.get(&table, "observed").await?,
            &prompt_id,
            new_1,
        )
        .await?;
        call(
            world,
            "gateway.session_prompt_hooks:_enqueue",
            Args::new([
                world.look_up("gateway.session_prompt_hooks:OPENED").await?,
                authority.clone(),
                {
                    let new_2 = NewDict::default();
                    new_2
                        .all(
                            &world.call(&opened, "payload", Args::default()).await?,
                            world,
                        )
                        .await?;
                    new_2.put(
                        text("params"),
                        call(
                            world,
                            "gateway.session_prompt_hooks:deepcopy",
                            Args::new([prompt.clone()]),
                        )
                        .await?,
                    );
                    new_2.done()
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_prompt_hooks:request_opened`
fn request_opened(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let method = locals.take("method");
        let params = locals.take("params");
        let replay = locals.take("replay");
        if !world.is_true(&replay).await?
            || (!contains(
                world,
                &world
                    .look_up("gateway.session_prompt_hooks:PERSON_METHODS")
                    .await?,
                &method,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let authority = call(
            world,
            "gateway.session_prompt_hooks:_frame_owner",
            Args::new([events.clone(), session_id.clone()]),
        )
        .await?;
        let opened = call(
            world,
            "gateway.session_prompt_hooks:_Opened",
            Args::new([
                authority.clone(),
                session_id.clone(),
                method.clone(),
                request_id.clone(),
                Val::None,
            ]),
        )
        .await?;
        call(
            world,
            "gateway.session_prompt_hooks:_enqueue",
            Args::new([
                world.look_up("gateway.session_prompt_hooks:OPENED").await?,
                authority.clone(),
                {
                    let new_1 = NewDict::default();
                    new_1
                        .all(
                            &world.call(&opened, "payload", Args::default()).await?,
                            world,
                        )
                        .await?;
                    new_1.put(
                        text("params"),
                        call(
                            world,
                            "gateway.session_prompt_hooks:deepcopy",
                            Args::new([params.clone()]),
                        )
                        .await?,
                    );
                    new_1.done()
                },
            ]),
        )
        .await?;
        Ok(opened.clone())
    })
}

/// `gateway.session_prompt_hooks:_redacted`
fn redacted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let mut done_1 = block(async {
                let redact_approval_display = world
                    .look_up("agent.redact:redact_approval_display")
                    .await?;
                return Ok(Flow::Return(
                    world
                        .call(
                            &redact_approval_display,
                            "__call__",
                            Args::new([value.clone()]).with("force", Val::Bool(true)),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        world
                            .call(
                                &world.look_up("gateway.session_prompt_hooks:logger").await?,
                                "debug",
                                Args::new([text("session prompt hook redaction failed")])
                                    .with("exc_info", error_2.clone()),
                            )
                            .await?;
                        return Ok(Flow::Return(text("")));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
        {
            return Ok({
                let new_3 = NewDict::default();
                let mut each_4 =
                    Each::of(world, &world.call(&value, "items", Args::default()).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let key = part_6;
                    let item_ = part_7;
                    new_3.put(
                        key.clone(),
                        call(
                            world,
                            "gateway.session_prompt_hooks:_redacted",
                            Args::new([item_.clone()]),
                        )
                        .await?,
                    );
                }
                new_3.done()
            });
        }
        if world
            .is_instance(
                &value,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            return Ok(list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &value).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let item_ = thing_10;
                    all_8.push(
                        call(
                            world,
                            "gateway.session_prompt_hooks:_redacted",
                            Args::new([item_.clone()]),
                        )
                        .await?,
                    );
                }
                all_8
            }));
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_prompt_hooks:_Opened.payload",
        opened_payload
    ),
    code!(
        "gateway.session_prompt_hooks:control_opened",
        control_opened
    ),
    code!(
        "gateway.session_prompt_hooks:request_opened",
        request_opened
    ),
    code!("gateway.session_prompt_hooks:_redacted", redacted),
];
