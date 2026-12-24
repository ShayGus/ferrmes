//! `agent.pet.render` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.pet.render:resolve_mode`
fn resolve_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = locals.take("configured");
        let mut stream = locals.take("stream");
        let mut mode = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = configured.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("auto")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        mode = if contains(
            world,
            &world.look_up("agent.pet.render:RENDER_MODES").await?,
            &mode,
        )
        .await?
        {
            mode.clone()
        } else {
            text("auto")
        };
        stream = {
            let first_2 = stream.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world.look_up("sys:stdout").await?
            }
        };
        let mut done_3 = block(async {
            if (equal(world, &mode, &text("off")).await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([stream.clone(), text("isatty")]),
                        )
                        .await?,
                    )
                    .await?
                    && world
                        .is_true(&world.call(&stream, "isatty", Args::default()).await?)
                        .await?)
            {
                return Ok(Flow::Return(text("off")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(text("off")));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(if equal(world, &mode, &text("auto")).await? {
            call(
                world,
                "agent.pet.render:detect_terminal_graphics",
                Args::default(),
            )
            .await?
        } else {
            mode.clone()
        })
    })
}

/// `agent.pet.render:_frame_is_blank`
fn frame_is_blank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frame = locals.take("frame");
        Ok(Val::Bool(
            ordered(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &world
                                .call(&frame, "getchannel", Args::new([text("A")]))
                                .await?,
                            "getextrema",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?,
                &world.look_up("agent.pet.render:_BLANK_ALPHA").await?,
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

/// `agent.pet.render:_raw_frames`
fn raw_frames(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sheet_path = locals.take("sheet_path");
        let state_value = locals.take("state_value");
        let frame_w = locals.take("frame_w");
        let frame_h = locals.take("frame_h");
        let frames_per_state = locals.take("frames_per_state");
        let mut done_1 = block(async {
            let image = world.look_up("PIL.Image").await?;
            let sheet = world
                .call(
                    &world
                        .call(
                            &image,
                            "open",
                            Args::new([call(
                                world,
                                "agent.pet.render:Path",
                                Args::new([sheet_path.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    "convert",
                    Args::new([text("RGBA")]),
                )
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(1),
                            op(
                                world,
                                Op::Floor,
                                &world.get(&sheet, "width").await?,
                                &frame_w,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(1),
                            op(
                                world,
                                Op::Floor,
                                &world.get(&sheet, "height").await?,
                                &frame_h,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let cols = part_2;
            let rows = part_3;
            let top = call(
                world,
                "builtins:min",
                Args::new([
                    op(
                        world,
                        Op::Mul,
                        &call(
                            world,
                            "agent.pet.render:state_row_index",
                            Args::new([state_value.clone(), rows.clone()]),
                        )
                        .await?,
                        &frame_h,
                    )
                    .await?,
                    call(
                        world,
                        "builtins:max",
                        Args::new([
                            Val::Int(0),
                            op(
                                world,
                                Op::Sub,
                                &world.get(&sheet, "height").await?,
                                &frame_h,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let crops = world
                .iterator(&list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:range",
                            Args::new([call(
                                world,
                                "builtins:min",
                                Args::new([frames_per_state.clone(), cols.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let i = thing_6;
                        all_4.push(
                            world
                                .call(
                                    &sheet,
                                    "crop",
                                    Args::new([Val::tuple([
                                        op(world, Op::Mul, &i, &frame_w).await?,
                                        top.clone(),
                                        op(
                                            world,
                                            Op::Mul,
                                            &op(world, Op::Add, &i, &Val::Int(1)).await?,
                                            &frame_w,
                                        )
                                        .await?,
                                        op(world, Op::Add, &top, &frame_h).await?,
                                    ])]),
                                )
                                .await?,
                        );
                    }
                    all_4
                }))
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([call(
                        world,
                        "agent.pet.render:takewhile",
                        Args::new([
                            world.closure(
                                "agent.pet.render:_raw_frames.<locals>.<lambda>",
                                &[],
                                raw_frames_lambda,
                                vec![Param {
                                    name: "f",
                                    kind: "",
                                    default: None,
                                }],
                                &[],
                            ),
                            crops.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_7.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.pet.render:logger").await?,
                            "debug",
                            Args::new([
                                text("pet frame decode failed (%s, %s): %s"),
                                sheet_path.clone(),
                                state_value.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([])));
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

/// `agent.pet.render:_raw_frames.<locals>.<lambda>`
fn raw_frames_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let f = locals.take("f");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "agent.pet.render:_frame_is_blank",
                        Args::new([f.clone()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `agent.pet.render:_frames_for`
fn frames_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sheet_path = locals.take("sheet_path");
        let state_value = locals.take("state_value");
        let frame_w = locals.take("frame_w");
        let frame_h = locals.take("frame_h");
        let frames_per_state = locals.take("frames_per_state");
        let scale_w = locals.take("scale_w");
        let scale_h = locals.take("scale_h");
        let raw = call(
            world,
            "agent.pet.render:_raw_frames",
            Args::new([
                sheet_path.clone(),
                state_value.clone(),
                frame_w.clone(),
                frame_h.clone(),
                frames_per_state.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&raw).await?
            || (equal(
                world,
                &Val::tuple([scale_w.clone(), scale_h.clone()]),
                &Val::tuple([frame_w.clone(), frame_h.clone()]),
            )
            .await?)
        {
            return call(world, "builtins:list", Args::new([raw.clone()])).await;
        }
        let image = world.look_up("PIL.Image").await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &raw).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                all_1.push(
                    world
                        .call(
                            &f,
                            "resize",
                            Args::new([
                                Val::tuple([scale_w.clone(), scale_h.clone()]),
                                world.get(&image, "LANCZOS").await?,
                            ]),
                        )
                        .await?,
                );
            }
            all_1
        }))
    })
}

/// `agent.pet.render:state_frame_counts`
fn state_frame_counts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let sheet_path = locals.take("sheet_path");
        let frame_w = locals.take("frame_w");
        let frame_h = locals.take("frame_h");
        let frames_per_state = locals.take("frames_per_state");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.look_up("agent.pet.render:PetState").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                new_1.put(
                    world.get(&s, "value").await?,
                    call(
                        world,
                        "builtins:len",
                        Args::new([call(
                            world,
                            "agent.pet.render:_raw_frames",
                            Args::new([
                                call(world, "builtins:str", Args::new([sheet_path.clone()]))
                                    .await?,
                                world.get(&s, "value").await?,
                                frame_w.clone(),
                                frame_h.clone(),
                                frames_per_state.clone(),
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `agent.pet.render:_fit_frames_to_cell_grid`
fn fit_frames_to_cell_grid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut frames = locals.take("frames");
        let image = world.look_up("PIL.Image").await?;
        let boxes = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &frames).await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let f = thing_6;
                            all_4.push(
                                world
                                    .call(
                                        &world
                                            .call(&f, "getchannel", Args::new([text("A")]))
                                            .await?,
                                        "getbbox",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_4
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let b = thing_3;
                if !world.is_true(&b).await? {
                    continue;
                }
                all_1.push(b.clone());
            }
            all_1
        });
        if world.is_true(&boxes).await? {
            let union = Val::tuple([
                call(
                    world,
                    "builtins:min",
                    Args::new([list({
                        let mut all_7 = Vec::new();
                        let mut each_8 = Each::of(world, &boxes).await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let b = thing_9;
                            all_7.push(item(world, &b, &Val::Int(0)).await?);
                        }
                        all_7
                    })]),
                )
                .await?,
                call(
                    world,
                    "builtins:min",
                    Args::new([list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(world, &boxes).await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let b = thing_12;
                            all_10.push(item(world, &b, &Val::Int(1)).await?);
                        }
                        all_10
                    })]),
                )
                .await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([list({
                        let mut all_13 = Vec::new();
                        let mut each_14 = Each::of(world, &boxes).await?;
                        while let Some(thing_15) = each_14.next(world).await? {
                            let b = thing_15;
                            all_13.push(item(world, &b, &Val::Int(2)).await?);
                        }
                        all_13
                    })]),
                )
                .await?,
                call(
                    world,
                    "builtins:max",
                    Args::new([list({
                        let mut all_16 = Vec::new();
                        let mut each_17 = Each::of(world, &boxes).await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let b = thing_18;
                            all_16.push(item(world, &b, &Val::Int(3)).await?);
                        }
                        all_16
                    })]),
                )
                .await?,
            ]);
            frames = list({
                let mut all_19 = Vec::new();
                let mut each_20 = Each::of(world, &frames).await?;
                while let Some(thing_21) = each_20.next(world).await? {
                    let f = thing_21;
                    all_19.push(world.call(&f, "crop", Args::new([union.clone()])).await?);
                }
                all_19
            });
        }
        let [part_22, part_23] = unpack(
            world,
            &world
                .get(&item(world, &frames, &Val::Int(0)).await?, "size")
                .await?,
        )
        .await?;
        let w = part_22;
        let h = part_23;
        let target = Val::tuple([
            op(
                world,
                Op::Mul,
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        call(
                            world,
                            "builtins:round",
                            Args::new([op(
                                world,
                                Op::Div,
                                &w,
                                &world.look_up("agent.pet.render:CELL_W").await?,
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &world.look_up("agent.pet.render:CELL_W").await?,
            )
            .await?,
            op(
                world,
                Op::Mul,
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        call(
                            world,
                            "builtins:round",
                            Args::new([op(
                                world,
                                Op::Div,
                                &h,
                                &world.look_up("agent.pet.render:CELL_H").await?,
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                &world.look_up("agent.pet.render:CELL_H").await?,
            )
            .await?,
        ]);
        Ok(
            if equal(world, &Val::tuple([w.clone(), h.clone()]), &target).await? {
                frames.clone()
            } else {
                list({
                    let mut all_24 = Vec::new();
                    let mut each_25 = Each::of(world, &frames).await?;
                    while let Some(thing_26) = each_25.next(world).await? {
                        let f = thing_26;
                        all_24.push(
                            world
                                .call(
                                    &f,
                                    "resize",
                                    Args::new([
                                        target.clone(),
                                        world.get(&image, "LANCZOS").await?,
                                    ]),
                                )
                                .await?,
                        );
                    }
                    all_24
                })
            },
        )
    })
}

/// `agent.pet.render:kitty_image_id`
fn kitty_image_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Mod,
                &call(
                    world,
                    "zlib:crc32",
                    Args::new([world
                        .call(&slug, "encode", Args::new([text("utf-8")]))
                        .await?]),
                )
                .await?,
                &Val::Int(32_766),
            )
            .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `agent.pet.render:PetRenderer.__post_init__`
fn pet_renderer_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "spritesheet",
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&this, "spritesheet").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "mode",
                if contains(
                    world,
                    &world.look_up("agent.pet.render:RENDER_MODES").await?,
                    &world.get(&this, "mode").await?,
                )
                .await?
                {
                    world.get(&this, "mode").await?
                } else {
                    text("unicode")
                },
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.pet.render:PetRenderer.available`
fn pet_renderer_available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 =
                Val::Bool(!equal(world, &world.get(&this, "mode").await?, &text("off")).await?);
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &call(
                            world,
                            "agent.pet.render:Path",
                            Args::new([world.get(&this, "spritesheet").await?]),
                        )
                        .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `agent.pet.render:PetRenderer.frame_count`
fn pet_renderer_frame_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        call(
            world,
            "builtins:len",
            Args::new([world
                .call(&this, "_frames", Args::new([state.clone()]))
                .await?]),
        )
        .await
    })
}

/// `agent.pet.render:PetRenderer._frames`
fn pet_renderer_frames(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        let name = if world
            .is_instance(&state, &world.look_up("agent.pet.render:PetState").await?)
            .await?
        {
            world.get(&state, "value").await?
        } else {
            call(world, "builtins:str", Args::new([state.clone()])).await?
        };
        let scaled = Val::tuple([
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(
                        world,
                        "builtins:int",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &world.get(&this, "frame_w").await?,
                            &world.get(&this, "scale").await?,
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Int(1),
                    call(
                        world,
                        "builtins:int",
                        Args::new([op(
                            world,
                            Op::Mul,
                            &world.get(&this, "frame_h").await?,
                            &world.get(&this, "scale").await?,
                        )
                        .await?]),
                    )
                    .await?,
                ]),
            )
            .await?,
        ]);
        call(
            world,
            "agent.pet.render:_frames_for",
            Args::new([
                world.get(&this, "spritesheet").await?,
                name.clone(),
                world.get(&this, "frame_w").await?,
                world.get(&this, "frame_h").await?,
                world.get(&this, "frames_per_state").await?,
            ])
            .all(&scaled, world)
            .await?,
        )
        .await
    })
}

/// `agent.pet.render:PetRenderer.cells`
fn pet_renderer_cells(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        let index = locals.take("index");
        let cols = locals.take("cols");
        let frames = world
            .call(&this, "_frames", Args::new([state.clone()]))
            .await?;
        Ok(if world.is_true(&frames).await? {
            call(
                world,
                "agent.pet.render:downscale_cells",
                Args::new([item(
                    world,
                    &frames,
                    &op(
                        world,
                        Op::Mod,
                        &index,
                        &call(world, "builtins:len", Args::new([frames.clone()])).await?,
                    )
                    .await?,
                )
                .await?])
                .with("target_cols", {
                    let first_1 = cols.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&this, "unicode_cols").await?
                    }
                }),
            )
            .await?
        } else {
            list(vec![])
        })
    })
}

/// `agent.pet.render:PetRenderer.kitty_payload`
fn pet_renderer_kitty_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        let image_id = locals.take("image_id");
        let mut frames = Val::None;
        if !(world
            .is_true(&{
                frames = world
                    .call(&this, "_frames", Args::new([state.clone()]))
                    .await?;
                frames.clone()
            })
            .await?)
        {
            return Ok(Val::None);
        }
        frames = call(
            world,
            "agent.pet.render:_fit_frames_to_cell_grid",
            Args::new([frames.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "agent.pet.render:cell_box",
                Args::new([item(world, &frames, &Val::Int(0)).await?]),
            )
            .await?,
        )
        .await?;
        let cols = part_1;
        let rows = part_2;
        let encoded = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &frames).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let f = thing_5;
                all_3.push(
                    call(
                        world,
                        "agent.pet.render:encode_kitty_virtual",
                        Args::new([f.clone()])
                            .with("image_id", image_id.clone())
                            .with("cols", cols.clone())
                            .with("rows", rows.clone()),
                    )
                    .await?,
                );
            }
            all_3
        });
        Ok({
            let new_6 = NewDict::default();
            new_6.put(text("cols"), cols.clone());
            new_6.put(text("rows"), rows.clone());
            new_6.put(
                text("placeholder"),
                call(
                    world,
                    "agent.pet.render:kitty_placeholder_rows",
                    Args::new([cols.clone(), rows.clone()]),
                )
                .await?,
            );
            new_6.put(text("frames"), encoded.clone());
            new_6.done()
        })
    })
}

/// `agent.pet.render:PetRenderer.frame`
fn pet_renderer_frame(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let state = locals.take("state");
        let index = locals.take("index");
        let mut frames = Val::None;
        if (equal(world, &world.get(&this, "mode").await?, &text("off")).await?)
            || !(world
                .is_true(&{
                    frames = world
                        .call(&this, "_frames", Args::new([state.clone()]))
                        .await?;
                    frames.clone()
                })
                .await?)
        {
            return Ok(text(""));
        }
        let frame = item(
            world,
            &frames,
            &op(
                world,
                Op::Mod,
                &index,
                &call(world, "builtins:len", Args::new([frames.clone()])).await?,
            )
            .await?,
        )
        .await?;
        let mut done_1 = block(async {
            if contains(
                world,
                &world.look_up("agent.pet.render:_ENCODERS").await?,
                &world.get(&this, "mode").await?,
            )
            .await?
            {
                return Ok(Flow::Return(
                    world
                        .call(
                            &item(
                                world,
                                &world.look_up("agent.pet.render:_ENCODERS").await?,
                                &world.get(&this, "mode").await?,
                            )
                            .await?,
                            "__call__",
                            Args::new([frame.clone()]),
                        )
                        .await?,
                ));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.pet.render:encode_unicode",
                    Args::new([frame.clone()])
                        .with("target_cols", world.get(&this, "unicode_cols").await?),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.pet.render:logger").await?,
                            "debug",
                            Args::new([
                                text("pet frame encode failed (mode=%s): %s"),
                                world.get(&this, "mode").await?,
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("")));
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

/// `agent.pet.render:build_renderer`
fn build_renderer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spritesheet = locals.take("spritesheet");
        let configured_mode = locals.take("configured_mode");
        let scale = locals.take("scale");
        let unicode_cols = locals.take("unicode_cols");
        let stream = locals.take("stream");
        call(
            world,
            "agent.pet.render:PetRenderer",
            Args::new([spritesheet.clone()])
                .with(
                    "mode",
                    call(
                        world,
                        "agent.pet.render:resolve_mode",
                        Args::new([configured_mode.clone()]).with("stream", stream.clone()),
                    )
                    .await?,
                )
                .with("scale", scale.clone())
                .with("unicode_cols", unicode_cols.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.pet.render:resolve_mode", resolve_mode),
    code!("agent.pet.render:_frame_is_blank", frame_is_blank),
    code!("agent.pet.render:_raw_frames", raw_frames),
    code!(
        "agent.pet.render:_raw_frames.<locals>.<lambda>",
        raw_frames_lambda
    ),
    code!("agent.pet.render:_frames_for", frames_for),
    code!("agent.pet.render:state_frame_counts", state_frame_counts),
    code!(
        "agent.pet.render:_fit_frames_to_cell_grid",
        fit_frames_to_cell_grid
    ),
    code!("agent.pet.render:kitty_image_id", kitty_image_id),
    code!(
        "agent.pet.render:PetRenderer.__post_init__",
        pet_renderer_post_init
    ),
    code!(
        "agent.pet.render:PetRenderer.available",
        pet_renderer_available
    ),
    code!(
        "agent.pet.render:PetRenderer.frame_count",
        pet_renderer_frame_count
    ),
    code!("agent.pet.render:PetRenderer._frames", pet_renderer_frames),
    code!("agent.pet.render:PetRenderer.cells", pet_renderer_cells),
    code!(
        "agent.pet.render:PetRenderer.kitty_payload",
        pet_renderer_kitty_payload
    ),
    code!("agent.pet.render:PetRenderer.frame", pet_renderer_frame),
    code!("agent.pet.render:build_renderer", build_renderer),
];
