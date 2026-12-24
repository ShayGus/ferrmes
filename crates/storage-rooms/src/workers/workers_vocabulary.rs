//! `persistence.workers.vocabulary` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.vocabulary:row_annotations`
fn row_annotations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let messages = locals.take("messages");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &messages).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let message = thing_3;
                all_1.push({
                    let new_4 = NewDict::default();
                    let mut each_5 = Each::of(
                        world,
                        &world
                            .look_up("persistence.workers.vocabulary:ROW_ANNOTATION_KEYS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let key = thing_6;
                        new_4.put(
                            key.clone(),
                            world
                                .call(&message, "get", Args::new([key.clone()]))
                                .await?,
                        );
                    }
                    new_4.done()
                });
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.workers.vocabulary:row_annotations",
    row_annotations
)];
