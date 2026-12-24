//! `persistence.sqlite.admin._base` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.admin._base:AdminFile.__init__`
fn admin_file_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let db_path = locals.take("db_path");
        let read_only = locals.take("read_only");
        world
            .set(
                &this,
                "db_path",
                call(
                    world,
                    "persistence.sqlite.admin._base:Path",
                    Args::new([db_path.clone()]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "read_only", read_only.clone()).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._base:AdminFile._require_writable`
fn admin_file_require_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        if world.is_true(&world.get(&this, "read_only").await?).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.admin._base:PermanentStoreError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &operation, ' ', "").await?;
                        shown_1.push_str(" needs a writable store admin for ");
                        shown_1 +=
                            &shown(world, &world.get(&this, "db_path").await?, ' ', "").await?;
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

/// `persistence.sqlite.admin._base:AdminFile._writer`
fn admin_file_writer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let operation = locals.take("operation");
        world
            .call(&this, "_require_writable", Args::new([operation.clone()]))
            .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.admin._base:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holder = world
                .call(
                    &world
                        .look_up("persistence.sqlite.admin._base:_registry")
                        .await?,
                    "acquire",
                    Args::new([world.get(&this, "db_path").await?]),
                )
                .await?;
            let done_3 = block(async {
                locals.give(holder.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite.admin._base:_registry")
                            .await?,
                        "release_or_close",
                        Args::new([holder.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            done_3?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.admin._base:AdminFile._reader`
fn admin_file_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut holder = Val::None;
        if !(world.is_true(&world.get(&this, "read_only").await?).await?) {
            let scope_1 = world
                .call(&this, "_writer", Args::new([text("read")]))
                .await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                holder = entered_3;
                locals.give(holder.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
            return Ok(Val::None);
        }
        let scope_4 = call(
            world,
            "persistence.sqlite.admin._base:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            holder = call(
                world,
                "persistence.sqlite.admin._base:StoreHolder",
                Args::new([world.get(&this, "db_path").await?]).with("read_only", Val::Bool(true)),
            )
            .await?;
            let done_6 = block(async {
                locals.give(holder.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                world.call(&holder, "close", Args::default()).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_6?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_4, done_5).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.admin._base:AdminFile.__init__",
        admin_file_init
    ),
    code!(
        "persistence.sqlite.admin._base:AdminFile._require_writable",
        admin_file_require_writable
    ),
    code!(
        "persistence.sqlite.admin._base:AdminFile._writer",
        admin_file_writer
    ),
    code!(
        "persistence.sqlite.admin._base:AdminFile._reader",
        admin_file_reader
    ),
];
