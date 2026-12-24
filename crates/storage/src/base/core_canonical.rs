//! `persistence.core.canonical` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{
    code,
    code::{
        Args, BoxFuture, Flow, Locals, Names, Result, Val, block, call, raised, raised_from, takes,
        text,
    },
};

/// `persistence.core.canonical:canonical_dumps`
fn canonical_dumps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "json:dumps",
            Args::new([value.clone()])
                .with("ensure_ascii", Val::Bool(false))
                .with("sort_keys", Val::Bool(true))
                .with("separators", Val::tuple([text(","), text(":")]))
                .with("allow_nan", Val::Bool(false)),
        )
        .await
    })
}

/// `persistence.core.canonical:canonical_json`
fn canonical_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.core.canonical:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.core.canonical:canonical_dumps",
                    Args::new([value.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:UnicodeError")?,
                ]),
            )
            .await?
            {
                let exc = error_2.clone().into();
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "persistence.core.canonical:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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

pub(super) static NAMES: Names = &[
    code!(
        "persistence.core.canonical:canonical_dumps",
        canonical_dumps
    ),
    code!("persistence.core.canonical:canonical_json", canonical_json),
];
