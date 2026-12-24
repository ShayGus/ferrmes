//! `persistence.core.aio` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.aio:AwaitableRepository.__init__`
fn awaitable_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let repository = locals.take("repository");
        let executor = locals.take("executor");
        let protocol = locals.take("protocol");
        world.set(&this, "_repository", repository.clone()).await?;
        world.set(&this, "_executor", executor.clone()).await?;
        world.set(&this, "_protocol", protocol.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.aio:AwaitableRepository.__getattr__`
fn awaitable_repository_getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let name = locals.take("name");
        let verb = Shared::of(
            call(
                world,
                "builtins:getattr",
                Args::new([world.get(&this.get(), "_repository").await?, name.clone()]),
            )
            .await?,
        );
        if world
            .is_true(
                &world
                    .call(&name, "startswith", Args::new([text("_")]))
                    .await?,
            )
            .await?
            || !(world
                .is_true(&call(world, "builtins:callable", Args::new([verb.get()])).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(world, "builtins:AttributeError", Args::new([name.clone()])).await?,
            )
            .await);
        }
        let mut reason = Val::None;
        if (!world.get(&this.get(), "_protocol").await?.is_none())
            && world
                .is_true(&{
                    reason = call(
                        world,
                        "persistence.core.aio:_refusal",
                        Args::new([world.get(&this.get(), "_protocol").await?, name.clone()]),
                    )
                    .await?;
                    reason.clone()
                })
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:AttributeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &name, ' ', "").await?;
                        shown_1.push_str(" ");
                        shown_1 += &shown(world, &reason, ' ', "").await?;
                        shown_1.push_str(
                            " and has no awaitable form: run the plain verb off the event loop",
                        );
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let awaitable = world
            .call(
                &call(world, "functools:wraps", Args::new([verb.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "persistence.core.aio:AwaitableRepository.__getattr__.<locals>.awaitable",
                    &["async"],
                    awaitable_repository_getattr_awaitable,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("self", &this), ("verb", &verb)],
                )]),
            )
            .await?;
        Ok(awaitable.clone())
    })
}

/// `persistence.core.aio:AwaitableRepository.__getattr__.<locals>.awaitable`
fn awaitable_repository_getattr_awaitable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let this = locals.shared("self");
        let verb = locals.shared("verb");
        world
            .wait(
                call(
                    world,
                    "persistence.core.aio:_run_on",
                    Args::new([
                        world.get(&this.get(), "_executor").await?,
                        verb.get(),
                        args_.clone(),
                        kwargs.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `persistence.core.aio:_run_on`
fn run_on(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let executor = locals.take("executor");
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let context = call(world, "contextvars:copy_context", Args::default()).await?;
        let call_ = call(
            world,
            "functools:partial",
            Args::new([
                world.get(&context, "run").await?,
                world.look_up("persistence.core.aio:_complete").await?,
                fn_.clone(),
                args_.clone(),
                kwargs.clone(),
            ]),
        )
        .await?;
        world
            .wait(
                world
                    .call(
                        &call(world, "asyncio:get_running_loop", Args::default()).await?,
                        "run_in_executor",
                        Args::new([executor.clone(), call_.clone()]),
                    )
                    .await?,
            )
            .await
    })
}

/// `persistence.core.aio:_complete`
fn complete(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let result = world
            .call(
                &verb,
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(
            if world
                .is_true(&call(world, "inspect:isgenerator", Args::new([result.clone()])).await?)
                .await?
            {
                call(world, "builtins:tuple", Args::new([result.clone()])).await?
            } else {
                result.clone()
            },
        )
    })
}

/// `persistence.core.aio:_refusal`
fn refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let protocol = locals.take("protocol");
        let name = locals.take("name");
        let verb = call(
            world,
            "builtins:getattr",
            Args::new([protocol.clone(), name.clone(), Val::None]),
        )
        .await?;
        if !(world
            .is_true(&call(world, "builtins:callable", Args::new([verb.clone()])).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut returns = world
            .call(
                &call(world, "inspect:get_annotations", Args::new([verb.clone()])).await?,
                "get",
                Args::new([text("return")]),
            )
            .await?;
        if world
            .is_instance(&returns, &world.name("builtins:str")?)
            .await?
        {
            returns = call(
                world,
                "builtins:eval",
                Args::new([returns.clone(), world.get(&verb, "__globals__").await?]),
            )
            .await?;
        }
        world
            .call(
                &world
                    .look_up("persistence.core.aio:_NO_AWAITABLE_FORM")
                    .await?,
                "get",
                Args::new([call(world, "typing:get_origin", Args::new([returns.clone()])).await?]),
            )
            .await
    })
}

/// `persistence.core.aio:_repository_protocols`
fn repository_protocols(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let persistencestore = world
            .look_up("persistence.core.backend:PersistenceStore")
            .await?;
        call(
            world,
            "typing:get_type_hints",
            Args::new([persistencestore.clone()]),
        )
        .await
    })
}

/// `persistence.core.aio:AwaitableStore.__init__`
fn awaitable_store_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.aio:AwaitableStore.call`
fn awaitable_store_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .wait(
                call(
                    world,
                    "persistence.core.aio:_run_on",
                    Args::new([
                        world.get(&this, "_store.executor").await?,
                        fn_.clone(),
                        args_.clone(),
                        kwargs.clone(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `persistence.core.aio:AwaitableStore.__getattr__`
fn awaitable_store_getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        if world
            .is_true(
                &world
                    .call(&name, "startswith", Args::new([text("_")]))
                    .await?,
            )
            .await?
        {
            return Err(raised(
                world,
                &call(world, "builtins:AttributeError", Args::new([name.clone()])).await?,
            )
            .await);
        }
        call(
            world,
            "persistence.core.aio:AwaitableRepository",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([world.get(&this, "_store").await?, name.clone()]),
                )
                .await?,
                world.get(&this, "_store.executor").await?,
                world
                    .call(
                        &call(
                            world,
                            "persistence.core.aio:_repository_protocols",
                            Args::default(),
                        )
                        .await?,
                        "get",
                        Args::new([name.clone()]),
                    )
                    .await?,
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.core.aio:AwaitableRepository.__init__",
        awaitable_repository_init
    ),
    code!(
        "persistence.core.aio:AwaitableRepository.__getattr__",
        awaitable_repository_getattr
    ),
    code!("persistence.core.aio:_run_on", run_on),
    code!("persistence.core.aio:_complete", complete),
    code!("persistence.core.aio:_refusal", refusal),
    code!(
        "persistence.core.aio:_repository_protocols",
        repository_protocols
    ),
    code!(
        "persistence.core.aio:AwaitableStore.__init__",
        awaitable_store_init
    ),
    code!(
        "persistence.core.aio:AwaitableStore.call",
        awaitable_store_call
    ),
    code!(
        "persistence.core.aio:AwaitableStore.__getattr__",
        awaitable_store_getattr
    ),
];
