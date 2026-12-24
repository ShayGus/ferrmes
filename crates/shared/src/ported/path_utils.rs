//! `terminal_backends.path_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.path_utils:sanitize_task_id_for_path`
fn sanitize_task_id_for_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let value = if world
            .is_instance(&task_id, &world.name("builtins:str")?)
            .await?
        {
            task_id.clone()
        } else {
            text("")
        };
        if !world.is_true(&value).await? {
            return Ok(text("default"));
        }
        let cleaned = world
            .call(
                &world
                    .look_up("terminal_backends.path_utils:_SANDBOX_DIR_UNSAFE_RE")
                    .await?,
                "sub",
                Args::new([text("_"), value.clone()]),
            )
            .await?;
        if (equal(world, &cleaned, &value).await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &world
                    .look_up("terminal_backends.path_utils:_SANDBOX_DIR_MAX_LEN")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
            && (!contains(
                world,
                &set(world, vec![text("."), text("..")]).await?,
                &value,
            )
            .await?)
            && !(world
                .is_true(
                    &world
                        .call(
                            &value,
                            "endswith",
                            Args::new([Val::tuple([text("."), text(" ")])]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(value.clone());
        }
        let digest = item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(&value, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(
                world,
                Val::None,
                world
                    .look_up("terminal_backends.path_utils:_SANDBOX_DIR_HASH_LEN")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        let stem = world
            .call(
                &item(
                    world,
                    &cleaned,
                    &slice(
                        world,
                        Val::None,
                        op(
                            world,
                            Op::Sub,
                            &op(
                                world,
                                Op::Sub,
                                &world
                                    .look_up("terminal_backends.path_utils:_SANDBOX_DIR_MAX_LEN")
                                    .await?,
                                &world
                                    .look_up("terminal_backends.path_utils:_SANDBOX_DIR_HASH_LEN")
                                    .await?,
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        Val::None,
                    )
                    .await?,
                )
                .await?,
                "strip",
                Args::new([text("._")]),
            )
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &{
                    let first_2 = stem.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("task")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("-");
            shown_1 += &shown(world, &digest, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[code!(
    "terminal_backends.path_utils:sanitize_task_id_for_path",
    sanitize_task_id_for_path
)];
