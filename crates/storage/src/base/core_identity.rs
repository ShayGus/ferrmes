//! `persistence.core.identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.identity:PageRequest.__post_init__`
fn page_request_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "limit").await?,
            &Val::Int(1),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("PageRequest.limit must be >= 1, got ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "limit").await?, ' ', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.core.identity:PageRequest.__post_init__",
    page_request_post_init
)];
