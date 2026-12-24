//! `persistence.authority.vocabulary` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.vocabulary:admission_fingerprint`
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

/// `persistence.authority.vocabulary:retry_input`
fn retry_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let surface = if world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&payload, "get", Args::new([text("surface_v1")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&surface, &world.name("builtins:dict")?)
            .await?)
            || !world.is_true(&surface).await?
        {
            return Ok(payload.clone());
        }
        let rest = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&surface, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!equal(world, &key, &text("client")).await?) {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        if contains(
            world,
            &world
                .look_up("persistence.authority.vocabulary:REPLY_SURFACES")
                .await?,
            &world
                .call(&rest, "get", Args::new([text("surface")]))
                .await?,
        )
        .await?
        {
            remove_item(world, &rest, &text("surface")).await?;
        }
        op(
            world,
            Op::Or,
            &{
                let new_6 = NewDict::default();
                let mut each_7 = Each::of(
                    world,
                    &world.call(&payload, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let [part_9, part_10] = unpack(world, &thing_8).await?;
                    let key = part_9;
                    let value = part_10;
                    if !(!equal(world, &key, &text("surface_v1")).await?) {
                        continue;
                    }
                    new_6.put(key.clone(), value.clone());
                }
                new_6.done()
            },
            &if world.is_true(&rest).await? {
                {
                    let new_11 = NewDict::default();
                    new_11.put(text("surface_v1"), rest.clone());
                    new_11.done()
                }
            } else {
                NewDict::default().done()
            },
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.authority.vocabulary:admission_fingerprint",
        admission_fingerprint
    ),
    code!("persistence.authority.vocabulary:retry_input", retry_input),
];
