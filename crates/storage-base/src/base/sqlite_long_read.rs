//! `persistence.sqlite.long_read` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.long_read:side_reader`
fn side_reader(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db_path = locals.take("db_path");
        let open_reader = locals.take("open_reader");
        let reader_store = locals.take("reader_store");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("persistence.sqlite.long_read:_registry")
                            .await?,
                        "wal_active",
                        Args::new([db_path.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let budget = call(
            world,
            "persistence.sqlite.long_read:_read_budget_for",
            Args::new([db_path.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "persistence.sqlite.long_read:ExitStack",
            Args::default(),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let held = entered_3;
let mut reader = Val::None;
if world.is_true(&world.call(&budget, "admit_long_read", Args::default()).await?).await? {
world.call(&held, "callback", Args::new([world.get(&budget, "release_long_read").await?])).await?;
let mut done_4 = block(async {
reader = world.call(&held, "enter_context", Args::new([world.call(&open_reader, "__call__", Args::default()).await?])).await?;
world.call(&reader, "ready", Args::default()).await?;
let store = world.call(&reader_store, "__call__", Args::new([reader.clone()])).await?;
let holder = if world.is_true(&call(world, "builtins:hasattr", Args::new([store.clone(), text("holder")])).await?).await? { world.call(&store, "holder", Args::default()).await? } else { Val::None };
let identity = if !holder.is_none() { world.get(&holder, "_db_file_identity").await? } else { Val::None };
let app_id = if !holder.is_none() { call(world, "builtins:int", Args::new([{ let first_5 = world.get(&holder, "_db_file_application_id").await?;
if world.is_true(&first_5).await? { first_5 } else { Val::Int(0) } }])).await? } else { Val::Int(0) };
if !(world.is_true(&world.call(&world.look_up("persistence.sqlite.long_read:_registry").await?, "wal_active_on", Args::new([db_path.clone(), identity.clone()]).with("application_id", app_id.clone())).await?).await?) {
world.call(&world.look_up("persistence.sqlite.long_read:logger").await?, "debug", Args::new([text("long-read handle for %s opened a file its writer does not hold, reading the shared store"), db_path.clone()])).await?;
reader = Val::None;
}
Ok(Flow::Next)
}).await;
if let Err(error_6) = &done_4 {
let error_6 = error_6.clone();
if takes(world, &error_6, &Val::tuple([world.look_up("persistence.sqlite.long_read:PersistenceError").await?, world.look_up("sqlite3:Error").await?, world.name("builtins:OSError")?, world.name("builtins:ValueError")?])).await? {
let exc = Val::from(error_6.clone());
done_4 = block(async {
world.call(&world.look_up("persistence.sqlite.long_read:logger").await?, "debug", Args::new([text("long-read handle for %s unavailable, reading the shared store: %s"), db_path.clone(), exc.clone()])).await?;
reader = Val::None;
Ok(Flow::Next)
}).await;
}
}
block(async {
let done_8 = block(async {
if reader.is_none() {
world.call(&held, "close", Args::default()).await?;
}
Ok(Flow::Next)
}).await;
block(async {
world.call(&budget, "long_read_opened", Args::default()).await?;
Ok(Flow::Next)
}).await?;
done_8?;
Ok(Flow::Next)
}).await?;
done_4?;
}
locals.give(reader.clone()).await?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.long_read:side_reader",
    side_reader
)];
