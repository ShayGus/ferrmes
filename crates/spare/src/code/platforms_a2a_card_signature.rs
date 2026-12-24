//! `plugins.platforms.a2a.card_signature` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.a2a.card_signature:canonicalize`
fn canonicalize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let card = locals.take("card");
        let payload = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&card, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(!equal(world, &k, &text("signatures")).await?) {
                    continue;
                }
                new_1.put(k.clone(), v.clone());
            }
            new_1.done()
        };
        call(
            world,
            "plugins.platforms.a2a.card_signature:_reject_floats",
            Args::new([payload.clone()]),
        )
        .await?;
        world
            .call(
                &call(
                    world,
                    "json:dumps",
                    Args::new([payload.clone()])
                        .with("sort_keys", Val::Bool(true))
                        .with("separators", Val::tuple([text(","), text(":")]))
                        .with("ensure_ascii", Val::Bool(false))
                        .with("allow_nan", Val::Bool(false)),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]),
            )
            .await
    })
}

/// `plugins.platforms.a2a.card_signature:_verify_one`
fn verify_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let payload_b64 = locals.take("payload_b64");
        let trusted = locals.take("trusted");
        let protected_b64 = world
            .call(&entry, "get", Args::new([text("protected")]))
            .await?;
        let signature_b64 = world
            .call(&entry, "get", Args::new([text("signature")]))
            .await?;
        if !(world
            .is_instance(&protected_b64, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_instance(&signature_b64, &world.name("builtins:str")?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut header = Val::None;
        let mut signature = Val::None;
        let mut done_1 = block(async {
            header = call(
                world,
                "json:loads",
                Args::new([call(
                    world,
                    "plugins.platforms.a2a.card_signature:_b64url_decode",
                    Args::new([protected_b64.clone()]),
                )
                .await?]),
            )
            .await?;
            signature = call(
                world,
                "plugins.platforms.a2a.card_signature:_b64url_decode",
                Args::new([signature_b64.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&header, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let alg = world.call(&header, "get", Args::new([text("alg")])).await?;
        if !(world
            .is_instance(&alg, &world.name("builtins:str")?)
            .await?)
            || (!contains(
                world,
                &world
                    .look_up("plugins.platforms.a2a.card_signature:_ALLOWED_ALGS")
                    .await?,
                &alg,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let algorithms = world.look_up("jwt.algorithms").await?;
        let registry = world
            .call(&algorithms, "get_default_algorithms", Args::default())
            .await?;
        if !contains(world, &registry, &alg).await? {
            return Ok(Val::Bool(false));
        }
        let algo = item(world, &registry, &alg).await?;
        let signing_input = world
            .call(
                &op(
                    world,
                    Op::Add,
                    &op(world, Op::Add, &protected_b64, &text(".")).await?,
                    &payload_b64,
                )
                .await?,
                "encode",
                Args::new([text("ascii")]),
            )
            .await?;
        let kid = world.call(&header, "get", Args::new([text("kid")])).await?;
        let candidates = list(vec![]);
        if world
            .is_instance(&kid, &world.name("builtins:str")?)
            .await?
            && (contains(world, &trusted, &kid).await?)
        {
            world
                .call(
                    &candidates,
                    "append",
                    Args::new([item(world, &trusted, &kid).await?]),
                )
                .await?;
        }
        world
            .call(
                &candidates,
                "extend",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world.call(&trusted, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let k = part_6;
                        let jwk_2 = part_7;
                        if !(!equal(world, &k, &kid).await?) {
                            continue;
                        }
                        all_3.push(jwk_2.clone());
                    }
                    all_3
                })]),
            )
            .await?;
        let mut key = Val::None;
        let mut each_8 = Each::of(world, &candidates).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let jwk = thing_9;
            if !(world
                .is_instance(&jwk, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            if world
                .is_instance(
                    &world.call(&jwk, "get", Args::new([text("alg")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?
                && (!equal(world, &item(world, &jwk, &text("alg")).await?, &alg).await?)
            {
                continue;
            }
            let mut done_10 = block(async {
                key = world
                    .call(
                        &algo,
                        "from_jwk",
                        Args::new([call(world, "json:dumps", Args::new([jwk.clone()])).await?]),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &algo,
                                "verify",
                                Args::new([signing_input.clone(), key.clone(), signature.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_10 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:Exception")?).await? {
                    done_10 = block(async {
world.call(&world.look_up("plugins.platforms.a2a.card_signature:logger").await?, "warning", Args::new([text("A2A: trusted signer %r could not verify the card signature"), kid.clone()]).with("exc_info", error_11.clone())).await?;
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_10? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `plugins.platforms.a2a.card_signature:verify_card_signatures`
fn verify_card_signatures(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let card = locals.take("card");
        let trusted_signers = locals.take("trusted_signers");
        let require = locals.take("require");
        if !(world
            .is_instance(&card, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([
                Val::Bool(!world.is_true(&require).await?),
                text("the Agent Card could not be fetched, so no signature can be verified"),
            ]));
        }
        let signatures = world
            .call(&card, "get", Args::new([text("signatures")]))
            .await?;
        let has_signatures = {
            let first_1 = Val::Bool(
                world
                    .is_instance(&signatures, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    ordered(
                        world,
                        &call(world, "builtins:len", Args::new([signatures.clone()])).await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        };
        if !world.is_true(&trusted_signers).await? {
            if world.is_true(&require).await? {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    text(
                        "A2A_REQUIRE_CARD_SIGNATURE is set but no A2A_TRUSTED_SIGNERS are configured",
                    ),
                ]));
            }
            if world.is_true(&has_signatures).await? {
                world.call(&world.look_up("plugins.platforms.a2a.card_signature:logger").await?, "warning", Args::new([text("A2A: peer Agent Card carries a signature but A2A_TRUSTED_SIGNERS is not configured; the signature was not verified")])).await?;
                return Ok(Val::tuple([
                    Val::Bool(true),
                    text("unverified: no trusted signers configured"),
                ]));
            }
            return Ok(Val::tuple([
                Val::Bool(true),
                text("no signature to verify"),
            ]));
        }
        if !world.is_true(&has_signatures).await? {
            if world.is_true(&require).await? {
                return Ok(Val::tuple([
                    Val::Bool(false),
                    text("card has no signatures and A2A_TRUSTED_SIGNERS is configured"),
                ]));
            }
            return Ok(Val::tuple([
                Val::Bool(true),
                text("unsigned card accepted (A2A_REQUIRE_CARD_SIGNATURE is off)"),
            ]));
        }
        let mut payload_b64 = Val::None;
        let mut done_2 = block(async {
            payload_b64 = call(
                world,
                "plugins.platforms.a2a.card_signature:_b64url_encode",
                Args::new([call(
                    world,
                    "plugins.platforms.a2a.card_signature:canonicalize",
                    Args::new([card.clone()]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Ok(Flow::Return(Val::tuple([Val::Bool(false), {
                        let mut shown_4 = String::new();
                        shown_4.push_str("card could not be canonicalised: ");
                        shown_4 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_4)
                    }])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_5 = Each::of(world, &signatures).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_true(
                        &call(
                            world,
                            "plugins.platforms.a2a.card_signature:_verify_one",
                            Args::new([
                                entry.clone(),
                                payload_b64.clone(),
                                trusted_signers.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                return Ok(Val::tuple([
                    Val::Bool(true),
                    text("signature verified against a trusted signer"),
                ]));
            }
        }
        Ok(Val::tuple([
            Val::Bool(false),
            text("no signature verified against a trusted signer (forged card or unknown key)"),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.a2a.card_signature:canonicalize",
        canonicalize
    ),
    code!(
        "plugins.platforms.a2a.card_signature:_verify_one",
        verify_one
    ),
    code!(
        "plugins.platforms.a2a.card_signature:verify_card_signatures",
        verify_card_signatures
    ),
];
