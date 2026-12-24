//! `email.base64mime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.base64mime:header_length`
fn header_length(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let bytearray = locals.take("bytearray");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([
                    call(world, "builtins:len", Args::new([bytearray.clone()])).await?,
                    Val::Int(3),
                ]),
            )
            .await?,
        )
        .await?;
        let groups_of_3 = part_1;
        let leftover = part_2;
        let mut n = op(world, Op::Mul, &groups_of_3, &Val::Int(4)).await?;
        if world.is_true(&leftover).await? {
            n = change(world, Op::Add, &n, &Val::Int(4)).await?;
        }
        Ok(n.clone())
    })
}

/// `email.base64mime:body_encode`
fn body_encode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let maxlinelen = locals.take("maxlinelen");
        let eol = locals.take("eol");
        if !world.is_true(&s).await? {
            return Ok(text(""));
        }
        let encvec = list(vec![]);
        let max_unencoded = op(
            world,
            Op::Floor,
            &op(world, Op::Mul, &maxlinelen, &Val::Int(3)).await?,
            &Val::Int(4),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:range",
                Args::new([
                    Val::Int(0),
                    call(world, "builtins:len", Args::new([s.clone()])).await?,
                    max_unencoded.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let i = thing_2;
            let mut enc = world
                .call(
                    &call(
                        world,
                        "email.base64mime:b2a_base64",
                        Args::new([item(
                            world,
                            &s,
                            &slice(
                                world,
                                i.clone(),
                                op(world, Op::Add, &i, &max_unencoded).await?,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?]),
                    )
                    .await?,
                    "decode",
                    Args::new([text("ascii")]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &enc,
                            "endswith",
                            Args::new([world.look_up("email.base64mime:NL").await?]),
                        )
                        .await?,
                )
                .await?
                && (!equal(world, &eol, &world.look_up("email.base64mime:NL").await?).await?)
            {
                enc = op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &enc,
                        &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                    )
                    .await?,
                    &eol,
                )
                .await?;
            }
            world
                .call(&encvec, "append", Args::new([enc.clone()]))
                .await?;
        }
        world
            .call(
                &world.look_up("email.base64mime:EMPTYSTRING").await?,
                "join",
                Args::new([encvec.clone()]),
            )
            .await
    })
}

/// `email.base64mime:decode`
fn decode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let string = locals.take("string");
        if !world.is_true(&string).await? {
            return call(world, "builtins:bytes", Args::default()).await;
        } else if world
            .is_instance(&string, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "email.base64mime:a2b_base64",
                Args::new([world
                    .call(&string, "encode", Args::new([text("raw-unicode-escape")]))
                    .await?]),
            )
            .await;
        } else {
            return call(
                world,
                "email.base64mime:a2b_base64",
                Args::new([string.clone()]),
            )
            .await;
        }
    })
}

pub(super) static NAMES: Names = &[
    code!("email.base64mime:header_length", header_length),
    code!("email.base64mime:body_encode", body_encode),
    code!("email.base64mime:decode", decode),
];
