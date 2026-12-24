//! `speech.audio_container` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `speech.audio_container:sniff_container`
fn sniff_container(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(8),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(
                    world,
                    &data,
                    &slice(world, Val::Int(4), Val::Int(8), Val::None).await?,
                )
                .await?,
                &Val::from(vec![102, 116, 121, 112]),
            )
            .await?)
        {
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
                &Val::Int(12),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && (contains(
                    world,
                    &world
                        .look_up("speech.audio_container:_MP4_AUDIO_BRANDS")
                        .await?,
                    &world
                        .call(
                            &item(
                                world,
                                &data,
                                &slice(world, Val::Int(8), Val::Int(12), Val::None).await?,
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(text("m4a"));
            }
            return Ok(text("mp4"));
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("speech.audio_container:_PREFIX_CONTAINERS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let prefix = part_3;
            let container = part_4;
            if world
                .is_true(
                    &world
                        .call(&data, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                return Ok(container.clone());
            }
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(12),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(
                    world,
                    &data,
                    &slice(world, Val::None, Val::Int(4), Val::None).await?,
                )
                .await?,
                &Val::from(vec![82, 73, 70, 70]),
            )
            .await?)
            && (equal(
                world,
                &item(
                    world,
                    &data,
                    &slice(world, Val::Int(8), Val::Int(12), Val::None).await?,
                )
                .await?,
                &Val::from(vec![87, 65, 86, 69]),
            )
            .await?)
        {
            return Ok(text("wav"));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &data, &Val::Int(0)).await?,
                &Val::Int(255),
            )
            .await?)
            && (equal(
                world,
                &op(
                    world,
                    Op::And,
                    &item(world, &data, &Val::Int(1)).await?,
                    &Val::Int(224),
                )
                .await?,
                &Val::Int(224),
            )
            .await?)
        {
            return Ok(
                if equal(
                    world,
                    &op(
                        world,
                        Op::And,
                        &item(world, &data, &Val::Int(1)).await?,
                        &Val::Int(246),
                    )
                    .await?,
                    &Val::Int(240),
                )
                .await?
                {
                    text("aac")
                } else {
                    text("mp3")
                },
            );
        }
        if world
            .is_true(
                &world
                    .call(
                        &data,
                        "startswith",
                        Args::new([Val::from(vec![26, 69, 223, 163])]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(text("webm"));
        }
        Ok(Val::None)
    })
}

/// `speech.audio_container:sniff_audio_ext`
fn sniff_audio_ext(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let fallback_ext = locals.take("fallback_ext");
        let fallback = if world
            .is_true(
                &world
                    .call(&fallback_ext, "startswith", Args::new([text(".")]))
                    .await?,
            )
            .await?
        {
            fallback_ext.clone()
        } else {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(".");
                shown_1 += &shown(world, &fallback_ext, ' ', "").await?;
                Val::from(shown_1)
            }
        };
        let container = call(
            world,
            "speech.audio_container:sniff_container",
            Args::new([data.clone()]),
        )
        .await?;
        if container.is_none() {
            return Ok(fallback.clone());
        }
        Ok(if equal(world, &container, &text("mp4")).await? {
            text(".m4a")
        } else {
            item(
                world,
                &world
                    .look_up("speech.audio_container:CONTAINER_TO_EXT")
                    .await?,
                &container,
            )
            .await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("speech.audio_container:sniff_container", sniff_container),
    code!("speech.audio_container:sniff_audio_ext", sniff_audio_ext),
];
