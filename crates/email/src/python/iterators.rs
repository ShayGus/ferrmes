//! `email.iterators` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.iterators:walk`
fn walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        locals.give(this.clone()).await?;
        if world
            .is_true(&world.call(&this, "is_multipart", Args::default()).await?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &world.call(&this, "get_payload", Args::default()).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let subpart = thing_2;
                drop({
                    let mut each_3 =
                        Each::of(world, &world.call(&subpart, "walk", Args::default()).await?)
                            .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        locals.give(thing_4).await?;
                    }
                    Val::None
                });
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("email.iterators:walk", walk)];
