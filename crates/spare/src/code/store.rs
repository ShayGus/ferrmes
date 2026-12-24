//! `pm.store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.store:_elf_loader_is_musl`
fn elf_loader_is_musl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let binary = locals.take("binary");
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &world.call(&binary, "resolve", Args::default()).await?,
                    "open",
                    Args::new([text("rb")]),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                let ident = world
                    .call(&handle, "read", Args::new([Val::Int(16)]))
                    .await?;
                if !equal(
                    world,
                    &item(
                        world,
                        &ident,
                        &slice(world, Val::None, Val::Int(4), Val::None).await?,
                    )
                    .await?,
                    &Val::from(vec![127, 69, 76, 70]),
                )
                .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                let endian = item(
                    world,
                    &{
                        let new_5 = NewDict::default();
                        new_5.put(Val::Int(1), text("<"));
                        new_5.put(Val::Int(2), text(">"));
                        new_5.done()
                    },
                    &item(world, &ident, &Val::Int(5)).await?,
                )
                .await?;
                let [part_7, part_8, part_9, part_10] = unpack(
                    world,
                    &item(
                        world,
                        &{
                            let new_6 = NewDict::default();
                            new_6.put(
                                Val::Int(1),
                                Val::tuple([
                                    text("HHIIIIIHHHHHH"),
                                    text("IIIIIIII"),
                                    Val::Int(1),
                                    Val::Int(4),
                                ]),
                            );
                            new_6.put(
                                Val::Int(2),
                                Val::tuple([
                                    text("HHIQQQIHHHHHH"),
                                    text("IIQQQQQQ"),
                                    Val::Int(2),
                                    Val::Int(5),
                                ]),
                            );
                            new_6.done()
                        },
                        &item(world, &ident, &Val::Int(4)).await?,
                    )
                    .await?,
                )
                .await?;
                let header_format = part_7;
                let program_format = part_8;
                let offset_index = part_9;
                let size_index = part_10;
                let header_struct = call(
                    world,
                    "struct:Struct",
                    Args::new([op(world, Op::Add, &endian, &header_format).await?]),
                )
                .await?;
                let header = world
                    .call(
                        &header_struct,
                        "unpack",
                        Args::new([world
                            .call(
                                &handle,
                                "read",
                                Args::new([world.get(&header_struct, "size").await?]),
                            )
                            .await?]),
                    )
                    .await?;
                let program_struct = call(
                    world,
                    "struct:Struct",
                    Args::new([op(world, Op::Add, &endian, &program_format).await?]),
                )
                .await?;
                let file_size = world
                    .get(
                        &call(
                            world,
                            "os:fstat",
                            Args::new([world.call(&handle, "fileno", Args::default()).await?]),
                        )
                        .await?,
                        "st_size",
                    )
                    .await?;
                let [part_11, part_12, part_13] = unpack(
                    world,
                    &Val::tuple([
                        item(world, &header, &Val::Int(4)).await?,
                        item(world, &header, &Val::Int(8)).await?,
                        item(world, &header, &Val::Int(9)).await?,
                    ]),
                )
                .await?;
                let table_offset = part_11;
                let entry_size = part_12;
                let count = part_13;
                if (ordered(
                    world,
                    &entry_size,
                    &world.get(&program_struct, "size").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
                    || (ordered(
                        world,
                        &op(
                            world,
                            Op::Add,
                            &table_offset,
                            &op(world, Op::Mul, &entry_size, &count).await?,
                        )
                        .await?,
                        &file_size,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::None));
                }
                let mut offset = Val::None;
                let mut size = Val::None;
                let mut loader = Val::None;
                let mut each_14 = Each::of(
                    world,
                    &call(world, "builtins:range", Args::new([count.clone()])).await?,
                )
                .await?;
                while let Some(thing_15) = each_14.next(world).await? {
                    let index = thing_15;
                    world
                        .call(
                            &handle,
                            "seek",
                            Args::new([op(
                                world,
                                Op::Add,
                                &table_offset,
                                &op(world, Op::Mul, &index, &entry_size).await?,
                            )
                            .await?]),
                        )
                        .await?;
                    let program = world
                        .call(
                            &program_struct,
                            "unpack",
                            Args::new([world
                                .call(
                                    &handle,
                                    "read",
                                    Args::new([world.get(&program_struct, "size").await?]),
                                )
                                .await?]),
                        )
                        .await?;
                    if equal(
                        world,
                        &item(world, &program, &Val::Int(0)).await?,
                        &Val::Int(3),
                    )
                    .await?
                    {
                        let [part_16, part_17] = unpack(
                            world,
                            &Val::tuple([
                                item(world, &program, &offset_index).await?,
                                item(world, &program, &size_index).await?,
                            ]),
                        )
                        .await?;
                        offset = part_16;
                        size = part_17;
                        if ordered(
                            world,
                            &op(world, Op::Add, &offset, &size).await?,
                            &file_size,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::None));
                        }
                        world
                            .call(&handle, "seek", Args::new([offset.clone()]))
                            .await?;
                        loader = world
                            .call(
                                &world
                                    .call(&handle, "read", Args::new([size.clone()]))
                                    .await?,
                                "rstrip",
                                Args::new([Val::from(vec![0])]),
                            )
                            .await?;
                        if contains(
                            world,
                            &loader,
                            &Val::from(vec![108, 100, 45, 109, 117, 115, 108, 45]),
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::Bool(true)));
                        }
                        if contains(
                            world,
                            &loader,
                            &Val::from(vec![108, 100, 45, 108, 105, 110, 117, 120]),
                        )
                        .await?
                        {
                            return Ok(Flow::Return(Val::Bool(false)));
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_18) = &done_1 {
            let error_18 = error_18.clone();
            if takes(
                world,
                &error_18,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:IndexError")?,
                    world.name("builtins:KeyError")?,
                    world.look_up("struct:error").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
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

/// `pm.store:current_target`
fn current_target(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let machine = call(world, "pm.store:_native_machine", Args::default()).await?;
        let mut arch = Val::None;
        if contains(
            world,
            &Val::tuple([text("arm64"), text("aarch64")]),
            &machine,
        )
        .await?
        {
            arch = text("arm64");
        } else if contains(
            world,
            &Val::tuple([text("x86_64"), text("amd64"), text("x64")]),
            &machine,
        )
        .await?
        {
            arch = text("x64");
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unsupported architecture: ");
                        shown_1 += &shown(
                            world,
                            &call(world, "platform:machine", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(&call(world, "sys:platform.startswith", Args::new([text("win")])).await?)
            .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("win32-");
                shown_2 += &shown(world, &arch, ' ', "").await?;
                Val::from(shown_2)
            });
        }
        if equal(
            world,
            &world.look_up("sys:platform").await?,
            &text("darwin"),
        )
        .await?
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("darwin-");
                shown_3 += &shown(world, &arch, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        if world
            .is_true(&call(world, "pm.store:_is_bionic_libc", Args::default()).await?)
            .await?
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("linux-");
                shown_4 += &shown(world, &arch, ' ', "").await?;
                shown_4.push_str("-bionic");
                Val::from(shown_4)
            });
        }
        if world
            .is_true(&call(world, "pm.store:_is_musl_libc", Args::default()).await?)
            .await?
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("linux-");
                shown_5 += &shown(world, &arch, ' ', "").await?;
                shown_5.push_str("-musl");
                Val::from(shown_5)
            });
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("linux-");
            shown_6 += &shown(world, &arch, ' ', "").await?;
            Val::from(shown_6)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("pm.store:_elf_loader_is_musl", elf_loader_is_musl),
    code!("pm.store:current_target", current_target),
];
