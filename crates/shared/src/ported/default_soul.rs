//! `hermes_cli.default_soul` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.default_soul:_normalize_soul`
fn normalize_soul(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(&text_, "replace", Args::new([text("\r\n"), text("\n")]))
                                    .await?,
                                "replace",
                                Args::new([text("\r"), text("\n")]),
                            )
                            .await?,
                        "lstrip",
                        Args::new([text("\u{feff}")]),
                    )
                    .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.default_soul:is_legacy_template_soul`
fn is_legacy_template_soul(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let normalized = call(
            world,
            "hermes_cli.default_soul:_normalize_soul",
            Args::new([text_.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.default_soul:_LEGACY_TEMPLATE_SOULS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let t = thing_4;
                if (equal(
                    world,
                    &normalized,
                    &call(
                        world,
                        "hermes_cli.default_soul:_normalize_soul",
                        Args::new([t.clone()]),
                    )
                    .await?,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.default_soul:_normalize_soul", normalize_soul),
    code!(
        "hermes_cli.default_soul:is_legacy_template_soul",
        is_legacy_template_soul
    ),
];
