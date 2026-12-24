//! `email.errors` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.errors:MessageDefect.__init__`
fn message_defect_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let line = locals.take("line");
        if !line.is_none() {
            world
                .call(
                    &call(
                        world,
                        "builtins:super",
                        Args::new([
                            world.class_value("email.errors:MessageDefect"),
                            this.clone(),
                        ]),
                    )
                    .await?,
                    "__init__",
                    Args::new([line.clone()]),
                )
                .await?;
        }
        world.set(&this, "line", line.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.errors:HeaderDefect.__init__`
fn header_defect_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([world.class_value("email.errors:HeaderDefect"), this.clone()]),
                )
                .await?,
                "__init__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kw, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("email.errors:MessageDefect.__init__", message_defect_init),
    code!("email.errors:HeaderDefect.__init__", header_defect_init),
];
