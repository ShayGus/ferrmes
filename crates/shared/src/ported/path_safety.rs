//! `utils.path_safety` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `utils.path_safety:validate_within_dir`
fn validate_within_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let root = locals.take("root");
        let mut done_1 = block(async {
            world
                .call(
                    &world.call(&path, "resolve", Args::default()).await?,
                    "relative_to",
                    Args::new([world.call(&root, "resolve", Args::default()).await?]),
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
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_3 = String::new();
                        shown_3.push_str("Path escapes allowed directory: ");
                        shown_3 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_3)
                    }));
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

/// `utils.path_safety:has_traversal_component`
fn has_traversal_component(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_str = locals.take("path_str");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .get(
                        &call(
                            world,
                            "utils.path_safety:Path",
                            Args::new([path_str.clone()]),
                        )
                        .await?,
                        "parts",
                    )
                    .await?,
                &text(".."),
            )
            .await?,
        ))
    })
}

/// `utils.path_safety:has_unsafe_path_chars`
fn has_unsafe_path_chars(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path_str = locals.take("path_str");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &world
                        .look_up("utils.path_safety:_UNSAFE_PATH_CHARS")
                        .await?,
                    "search",
                    Args::new([path_str.clone()]),
                )
                .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("utils.path_safety:validate_within_dir", validate_within_dir),
    code!(
        "utils.path_safety:has_traversal_component",
        has_traversal_component
    ),
    code!(
        "utils.path_safety:has_unsafe_path_chars",
        has_unsafe_path_chars
    ),
];
