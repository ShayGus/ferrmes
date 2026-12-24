//! `gateway.session_operator` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_operator:check_local_input`
fn check_local_input(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let row = locals.take("row");
        let mut source = locals.take("source");
        let payload = item(world, &row, &text("payload")).await?;
        let allowed = call(
            world,
            "builtins:set",
            Args::new([world
                .look_up("gateway.session_operator:LOCAL_INPUT_FIELDS")
                .await?]),
        )
        .await?;
        if contains(world, &payload, &text("local_operator_v1")).await? {
            world
                .call(&allowed, "add", Args::new([text("local_operator_v1")]))
                .await?;
            if !equal(
                world,
                &item(world, &payload, &text("local_operator_v1")).await?,
                &{
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("profile_id"),
                        world.get(&authority, "profile_id").await?,
                    );
                    new_1.put(text("session_id"), world.get(&ref_, "session_id").await?);
                    new_1.put(
                        text("principal_id"),
                        item(world, &row, &text("principal_id")).await?,
                    );
                    new_1.done()
                },
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_operator:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
        } else {
            source = {
                let first_2 = source.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    world
                        .get(
                            &item(
                                world,
                                &world.get(&authority, "sessions").await?,
                                &world.get(&ref_, "session_id").await?,
                            )
                            .await?,
                            "source",
                        )
                        .await?
                }
            };
            if !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_operator:same_owner",
                        Args::new([
                            world.get(&source, "user_id").await?,
                            item(world, &row, &text("principal_id")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_operator:AuthorityRefusal",
                        Args::new([text("permission_denied")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !('compare: {
            let side_5 = set(world, vec![text("text")]).await?;
            let side_3 = call(world, "builtins:set", Args::new([payload.clone()])).await?;
            if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_4 = allowed.clone();
            if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_operator:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "gateway.session_operator:check_local_input",
    check_local_input
)];
