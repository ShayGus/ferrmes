//! `plugins.platforms.telegram.telegram_latex` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.telegram_latex:normalize_latex_macros`
fn normalize_latex_macros(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prose = locals.take("prose");
        if !contains(world, &prose, &text("\\")).await? {
            return Ok(prose.clone());
        }
        call(world, "plugins.platforms.telegram.telegram_latex:_outside_urls", Args::new([prose.clone(), world.closure("plugins.platforms.telegram.telegram_latex:normalize_latex_macros.<locals>.<lambda>", &[], normalize_latex_macros_lambda, vec![Param { name: "part", kind: "", default: None }], &[])])).await
    })
}

/// `plugins.platforms.telegram.telegram_latex:normalize_latex_macros.<locals>.<lambda>`
fn normalize_latex_macros_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        Ok(call(
            world,
            "plugins.platforms.telegram.telegram_latex:_map_prose_macros",
            Args::new([world
                .call(
                    &world
                        .look_up("plugins.platforms.telegram.telegram_latex:_INLINE_MATH_RE")
                        .await?,
                    "sub",
                    Args::new([
                        world
                            .look_up("plugins.platforms.telegram.telegram_latex:_inline_math")
                            .await?,
                        part.clone(),
                    ]),
                )
                .await?]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.telegram.telegram_latex:normalize_latex_macros",
    normalize_latex_macros
)];
