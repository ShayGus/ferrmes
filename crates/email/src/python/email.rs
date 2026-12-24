//! `email` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email:message_from_bytes`
fn message_from_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        let args_ = locals.take("args");
        let kws = locals.take("kws");
        let bytesparser = world.look_up("email.parser:BytesParser").await?;
        world
            .call(
                &world
                    .call(
                        &bytesparser,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kws, world)
                            .await?,
                    )
                    .await?,
                "parsebytes",
                Args::new([s.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!("email:message_from_bytes", message_from_bytes)];
