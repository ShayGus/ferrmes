//! `persistence.core.io_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{
    code,
    code::{
        Args, BoxFuture, Each, Flow, Locals, Names, Op, Result, Val, block, call, contains, enter,
        equal, item, leave, list, op, put_global, raised, remove_item, shown, slice, takes, text,
        unpack,
    },
};

/// `persistence.core.io_guard:set_mode`
fn set_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        let previous = world.look_up("persistence.core.io_guard:_mode").await?;
        put_global(world, "persistence.core.io_guard", "_mode", mode.clone()).await?;
        Ok(previous.clone())
    })
}

/// `persistence.core.io_guard:_root_prefixes`
fn root_prefixes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = call(
            world,
            "posixpath:normpath",
            Args::new([call(
                world,
                "persistence.core.io_guard:project_root_str",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let resolved = call(world, "posixpath:realpath", Args::new([raw.clone()])).await?;
        call(
            world,
            "builtins:tuple",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 =
                            Each::of(world, &Val::tuple([raw.clone(), resolved.clone()])).await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let prefix = thing_3;
                            all_1.push(
                                op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(
                                            &prefix,
                                            "rstrip",
                                            Args::new([world.look_up("os:sep").await?]),
                                        )
                                        .await?,
                                    &world.look_up("os:sep").await?,
                                )
                                .await?,
                            );
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `persistence.core.io_guard:warm`
fn warm(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "persistence.core.io_guard:_root_prefixes",
            Args::default(),
        )
        .await?;
        call(
            world,
            "persistence.core.io_guard:allowlist",
            Args::default(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.io_guard:MemoryLock.__init__`
fn memory_lock_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let inner = locals.take("inner");
        call(world, "persistence.core.io_guard:warm", Args::default()).await?;
        world.set(&this, "name", name.clone()).await?;
        world
            .set(
                &this,
                "_inner",
                if inner.is_none() {
                    call(world, "threading:Lock", Args::default()).await?
                } else {
                    inner.clone()
                },
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.core.io_guard:MemoryLock.acquire`
fn memory_lock_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let blocking = locals.take("blocking");
        let timeout = locals.take("timeout");
        let acquired = world
            .call(
                &world.get(&this, "_inner").await?,
                "acquire",
                Args::new([blocking.clone(), timeout.clone()]),
            )
            .await?;
        if world.is_true(&acquired).await? {
            let mut entries = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.look_up("persistence.core.io_guard:_held").await?,
                    text("entries"),
                    Val::None,
                ]),
            )
            .await?;
            if entries.is_none() {
                entries = list(vec![]);
                let new_1 = entries.clone();
                world
                    .set(
                        &world.look_up("persistence.core.io_guard:_held").await?,
                        "entries",
                        new_1,
                    )
                    .await?;
            }
            world
                .call(
                    &entries,
                    "append",
                    Args::new([Val::tuple([
                        call(world, "builtins:id", Args::new([this.clone()])).await?,
                        world.get(&this, "name").await?,
                        world
                            .get(
                                &call(world, "sys:_getframe", Args::new([Val::Int(1)])).await?,
                                "f_code",
                            )
                            .await?,
                    ])]),
                )
                .await?;
        }
        Ok(acquired.clone())
    })
}

/// `persistence.core.io_guard:MemoryLock.release`
fn memory_lock_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_inner").await?,
                "release",
                Args::default(),
            )
            .await?;
        let entries = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("persistence.core.io_guard:_held").await?,
                text("entries"),
                Val::None,
            ]),
        )
        .await?;
        if !world.is_true(&entries).await? {
            return Ok(Val::None);
        }
        let lock_id = call(world, "builtins:id", Args::new([this.clone()])).await?;
        if equal(
            world,
            &item(
                world,
                &item(world, &entries, &Val::Int(-1)).await?,
                &Val::Int(0),
            )
            .await?,
            &lock_id,
        )
        .await?
        {
            world.call(&entries, "pop", Args::default()).await?;
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                        &Val::Int(1),
                    )
                    .await?,
                    Val::Int(-1),
                    Val::Int(-1),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let index = thing_2;
            if equal(
                world,
                &item(world, &item(world, &entries, &index).await?, &Val::Int(0)).await?,
                &lock_id,
            )
            .await?
            {
                remove_item(world, &entries, &index).await?;
                break;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.core.io_guard:MemoryLock.locked`
fn memory_lock_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_inner").await?,
                "locked",
                Args::default(),
            )
            .await
    })
}

/// `persistence.core.io_guard:MemoryLock.__exit__`
fn memory_lock_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "release", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `persistence.core.io_guard:MemoryLock.__repr__`
fn memory_lock_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("<MemoryLock ");
            shown_1 += &shown(world, &world.get(&this, "name").await?, ' ', "").await?;
            shown_1.push(' ');
            shown_1 += &shown(world, &world.get(&this, "_inner").await?, 'r', "").await?;
            shown_1.push('>');
            Val::from(shown_1)
        })
    })
}

/// `persistence.core.io_guard:_section`
fn section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let code_ = locals.take("code");
        let filename = call(
            world,
            "posixpath:normpath",
            Args::new([world.get(&code_, "co_filename").await?]),
        )
        .await?;
        let mut rel = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "persistence.core.io_guard:_root_prefixes",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prefix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&filename, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                rel = world
                    .call(
                        &item(
                            world,
                            &filename,
                            &slice(
                                world,
                                call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?,
                        "replace",
                        Args::new([text("\\"), text("/")]),
                    )
                    .await?;
                return Ok({
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &name, ' ', "").await?;
                    shown_3.push(' ');
                    shown_3 += &shown(world, &rel, ' ', "").await?;
                    shown_3.push(':');
                    shown_3 +=
                        &shown(world, &world.get(&code_, "co_qualname").await?, ' ', "").await?;
                    Val::from(shown_3)
                });
            }
        }
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &name, ' ', "").await?;
            shown_4.push(' ');
            shown_4 += &shown(
                world,
                &call(world, "posixpath:basename", Args::new([filename.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push(':');
            shown_4 += &shown(world, &world.get(&code_, "co_qualname").await?, ' ', "").await?;
            Val::from(shown_4)
        })
    })
}

/// `persistence.core.io_guard:allowlist`
fn allowlist(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "persistence.core.io_guard:Path",
                                        Args::new([world
                                            .look_up("persistence.core.io_guard:__file__")
                                            .await?]),
                                    )
                                    .await?,
                                    "with_name",
                                    Args::new([text("io_guard_allowlist.txt")]),
                                )
                                .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8")),
                        )
                        .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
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
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &lines).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let line = thing_5;
                    if !(world
                        .is_true(&world.call(&line, "strip", Args::default()).await?)
                        .await?
                        && !(world
                            .is_true(
                                &world
                                    .call(&line, "startswith", Args::new([text("#")]))
                                    .await?,
                            )
                            .await?))
                    {
                        continue;
                    }
                    all_3.push(world.call(&line, "strip", Args::default()).await?);
                }
                all_3
            })]),
        )
        .await
    })
}

/// `persistence.core.io_guard:held_sections`
fn held_sections(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("persistence.core.io_guard:_held").await?,
                text("entries"),
                Val::None,
            ]),
        )
        .await?;
        if !world.is_true(&entries).await? {
            return Ok(Val::tuple([]));
        }
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &entries).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5, part_6] = unpack(world, &thing_3).await?;
                    let _unused = part_4;
                    let name = part_5;
                    let code_ = part_6;
                    all_1.push(
                        call(
                            world,
                            "persistence.core.io_guard:_section",
                            Args::new([name.clone(), code_.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `persistence.core.io_guard:check_storage_io`
fn check_storage_io(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let entries = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("persistence.core.io_guard:_held").await?,
                text("entries"),
                Val::None,
            ]),
        )
        .await?;
        if !world.is_true(&entries).await? {
            return Ok(Val::None);
        }
        let mode = world.look_up("persistence.core.io_guard:_mode").await?;
        if equal(world, &mode, &text("off")).await? {
            return Ok(Val::None);
        }
        let allowed = call(
            world,
            "persistence.core.io_guard:allowlist",
            Args::default(),
        )
        .await?;
        let unknown = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "persistence.core.io_guard:held_sections",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let section = thing_3;
                if !(!contains(world, &allowed, &section).await?) {
                    continue;
                }
                all_1.push(section.clone());
            }
            all_1
        });
        if !world.is_true(&unknown).await? {
            return Ok(Val::None);
        }
        let message = {
            let mut shown_4 = String::new();
            shown_4.push_str("storage ");
            shown_4 += &shown(world, &operation, ' ', "").await?;
            shown_4.push_str(" while holding in-memory lock(s): ");
            shown_4 += &shown(
                world,
                &world
                    .call(&text("; "), "join", Args::new([unknown.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_4)
        };
        if equal(world, &mode, &text("raise")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.core.io_guard:StorageIOUnderMemoryLock",
                    Args::new([message.clone()]),
                )
                .await?,
            )
            .await);
        }
        let mut fresh = Val::None;
        let scope_5 = world
            .look_up("persistence.core.io_guard:_warned_lock")
            .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            fresh = list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &unknown).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let section = thing_9;
                    if !(!contains(
                        world,
                        &world.look_up("persistence.core.io_guard:_warned").await?,
                        &section,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_7.push(section.clone());
                }
                all_7
            });
            world
                .call(
                    &world.look_up("persistence.core.io_guard:_warned").await?,
                    "update",
                    Args::new([fresh.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&fresh).await? {
            world
                .call(
                    &world.look_up("persistence.core.io_guard:logger").await?,
                    "warning",
                    Args::new([
                        text("%s\n%s"),
                        message.clone(),
                        world
                            .call(
                                &text(""),
                                "join",
                                Args::new([item(
                                    world,
                                    &call(
                                        world,
                                        "traceback:format_stack",
                                        Args::default().with("limit", Val::Int(12)),
                                    )
                                    .await?,
                                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("persistence.core.io_guard:set_mode", set_mode),
    code!("persistence.core.io_guard:_root_prefixes", root_prefixes),
    code!("persistence.core.io_guard:warm", warm),
    code!(
        "persistence.core.io_guard:MemoryLock.__init__",
        memory_lock_init
    ),
    code!(
        "persistence.core.io_guard:MemoryLock.acquire",
        memory_lock_acquire
    ),
    code!(
        "persistence.core.io_guard:MemoryLock.release",
        memory_lock_release
    ),
    code!(
        "persistence.core.io_guard:MemoryLock.locked",
        memory_lock_locked
    ),
    code!(
        "persistence.core.io_guard:MemoryLock.__exit__",
        memory_lock_exit
    ),
    code!(
        "persistence.core.io_guard:MemoryLock.__repr__",
        memory_lock_repr
    ),
    code!("persistence.core.io_guard:_section", section),
    code!("persistence.core.io_guard:allowlist", allowlist),
    code!("persistence.core.io_guard:held_sections", held_sections),
    code!(
        "persistence.core.io_guard:check_storage_io",
        check_storage_io
    ),
];
