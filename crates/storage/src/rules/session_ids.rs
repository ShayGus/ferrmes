//! `session_rules.session_ids` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.session_ids:is_known_session_id`
fn is_known_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("session_rules.session_ids:SESSION_ID_RECOGNIZERS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let pattern = thing_4;
                if world
                    .is_true(
                        &world
                            .call(&pattern, "match", Args::new([value.clone()]))
                            .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `session_rules.session_ids:new_session_id`
fn new_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        let hex_len = locals.take("hex_len");
        let stamp = world
            .call(
                &{
                    let first_1 = now.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &world.look_up("session_rules.session_ids:datetime").await?,
                                "now",
                                Args::default(),
                            )
                            .await?
                    }
                },
                "strftime",
                Args::new([text("%Y%m%d_%H%M%S")]),
            )
            .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &stamp, ' ', "").await?;
            shown_2.push_str("_");
            shown_2 += &shown(
                world,
                &item(
                    world,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                    &slice(world, Val::None, hex_len.clone(), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "session_rules.session_ids:is_known_session_id",
        is_known_session_id
    ),
    code!("session_rules.session_ids:new_session_id", new_session_id),
];
