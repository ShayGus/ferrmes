//! `gateway.delivery_ledger` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.delivery_ledger:_claimed_dict`
fn claimed_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let head = {
            let new_1 = NewDict::default();
            new_1.put(
                text("obligation_id"),
                world.get(&row, "obligation_id").await?,
            );
            new_1.put(text("session_key"), world.get(&row, "session_key").await?);
            new_1.put(text("platform"), world.get(&row, "platform").await?);
            new_1.put(text("chat_id"), world.get(&row, "chat_id").await?);
            new_1.put(text("thread_id"), world.get(&row, "thread_id").await?);
            new_1.put(text("content"), world.get(&row, "content").await?);
            new_1.done()
        };
        if world.is_true(&world.get(&row, "adopted").await?).await? {
            return Ok({
                let new_2 = NewDict::default();
                new_2.all(&head, world).await?;
                new_2.put(text("profile"), world.get(&row, "profile").await?);
                new_2.put(text("attempts"), world.get(&row, "attempts").await?);
                new_2.put(text("adopted"), Val::Bool(true));
                new_2.put(text("not_before"), world.get(&row, "not_before").await?);
                new_2.done()
            });
        }
        Ok({
            let new_3 = NewDict::default();
            new_3.all(&head, world).await?;
            new_3.put(text("needs_marker"), world.get(&row, "needs_marker").await?);
            new_3
                .all(
                    &if world.is_true(&world.get(&row, "marker").await?).await? {
                        {
                            let new_4 = NewDict::default();
                            new_4.put(text("marker"), world.get(&row, "marker").await?);
                            new_4.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_3.put(text("profile"), world.get(&row, "profile").await?);
            new_3
                .all(
                    &if world
                        .is_true(&world.get(&row, "runtime_recovery").await?)
                        .await?
                    {
                        {
                            let new_5 = NewDict::default();
                            new_5.put(text("runtime_recovery"), Val::Bool(true));
                            new_5.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_3
                .all(
                    &if world.is_true(&world.get(&row, "last_error").await?).await? {
                        {
                            let new_6 = NewDict::default();
                            new_6.put(text("last_error"), world.get(&row, "last_error").await?);
                            new_6.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                    world,
                )
                .await?;
            new_3.put(text("attempts"), world.get(&row, "attempts").await?);
            new_3.put(
                text("routing_metadata"),
                call(
                    world,
                    "gateway.delivery_ledger:_decode_routing_snapshot",
                    Args::new([world.get(&row, "routing_metadata").await?]),
                )
                .await?,
            );
            new_3.done()
        })
    })
}

pub(super) static NAMES: Names = &[code!("gateway.delivery_ledger:_claimed_dict", claimed_dict)];
