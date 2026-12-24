//! `persistence.sqlite.conversation._store.prompt_refresh` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.prompt_refresh:request_prompt_refresh`
fn request_prompt_refresh(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let key = Shared::of(if session_id.is_none() {
            world
                .look_up("persistence.sqlite.conversation._store.prompt_refresh:PROFILE_KEY")
                .await?
        } else {
            op(
                world,
                Op::Add,
                &world
                    .look_up(
                        "persistence.sqlite.conversation._store.prompt_refresh:SESSION_KEY_PREFIX",
                    )
                    .await?,
                &session_id,
            )
            .await?
        });
        let do_ = world.closure("persistence.sqlite.conversation._store.prompt_refresh:request_prompt_refresh.<locals>._do", &[], request_prompt_refresh_do, vec![Param { name: "conn", kind: "", default: None }], &[("key", &key)]);
        world
            .call(&holder, "_execute_write", Args::new([do_.clone()]))
            .await
    })
}

/// `persistence.sqlite.conversation._store.prompt_refresh:request_prompt_refresh.<locals>._do`
fn request_prompt_refresh_do(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let key = locals.shared("key");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT MAX(CAST(value AS INTEGER)) FROM state_meta WHERE key = ? OR substr(key, 1, ?) = ?"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.prompt_refresh:PROFILE_KEY").await?, call(world, "builtins:len", Args::new([world.look_up("persistence.sqlite.conversation._store.prompt_refresh:SESSION_KEY_PREFIX").await?])).await?, world.look_up("persistence.sqlite.conversation._store.prompt_refresh:SESSION_KEY_PREFIX").await?])])).await?, "fetchone", Args::default()).await?;
        let epoch = op(
            world,
            Op::Add,
            &call(
                world,
                "builtins:int",
                Args::new([{
                    let first_1 = item(world, &row, &Val::Int(0)).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), Val::tuple([key.get(), call(world, "builtins:str", Args::new([epoch.clone()])).await?])])).await?;
        Ok(epoch.clone())
    })
}

/// `persistence.sqlite.conversation._store.prompt_refresh:prompt_refresh_epoch`
fn prompt_refresh_epoch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT MAX(CAST(value AS INTEGER)) FROM state_meta WHERE key IN (?, ?)"), Val::tuple([world.look_up("persistence.sqlite.conversation._store.prompt_refresh:PROFILE_KEY").await?, op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.prompt_refresh:SESSION_KEY_PREFIX").await?, &session_id).await?])])).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "builtins:int",
                Args::new([{
                    let first_1 = item(world, &row, &Val::Int(0)).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Int(0)
                    }
                }]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

/// `persistence.sqlite.conversation._store.prompt_refresh:count_sessions_with_stored_prompt`
fn count_sessions_with_stored_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let row = world.call(&holder, "_read_one", Args::new([text("SELECT COUNT(*) FROM sessions WHERE system_prompt_hash IS NOT NULL OR system_prompt IS NOT NULL")])).await?;
        Ok(if world.is_true(&row).await? {
            call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &Val::Int(0)).await?]),
            )
            .await?
        } else {
            Val::Int(0)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.prompt_refresh:request_prompt_refresh",
        request_prompt_refresh
    ),
    code!(
        "persistence.sqlite.conversation._store.prompt_refresh:request_prompt_refresh.<locals>._do",
        request_prompt_refresh_do
    ),
    code!(
        "persistence.sqlite.conversation._store.prompt_refresh:prompt_refresh_epoch",
        prompt_refresh_epoch
    ),
    code!(
        "persistence.sqlite.conversation._store.prompt_refresh:count_sessions_with_stored_prompt",
        count_sessions_with_stored_prompt
    ),
];
