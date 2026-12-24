//! `persistence.sqlite.conversation._store.telegram` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.telegram:_normalize_telegram_topic_profile_name`
fn normalize_telegram_topic_profile_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_name = locals.take("profile_name");
        let name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = profile_name.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        Ok(if world.is_true(&name).await? {
            name.clone()
        } else {
            text("default")
        })
    })
}

/// `persistence.sqlite.conversation._store.telegram:list_unlinked_telegram_sessions_for_user`
fn list_unlinked_telegram_sessions_for_user(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let user_id = locals.take("user_id");
        let mut profile_name = locals.take("profile_name");
        let limit = locals.take("limit");
        profile_name = call(world, "persistence.sqlite.conversation._store.telegram:_normalize_telegram_topic_profile_name", Args::new([profile_name.clone()])).await?;
        let mut rows = Val::None;
        let scope_1 = world.call(&holder, "_read_ctx", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
let mut done_4 = block(async {
rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.telegram:_UNLINKED_SELECT_HEAD").await?, &world.look_up("persistence.sqlite.conversation._store.telegram:_UNLINKED_SCOPE_CLAUSES").await?).await?, &world.look_up("persistence.sqlite.conversation._store.telegram:_UNLINKED_SELECT_TAIL").await?).await?, Val::tuple([call(world, "builtins:str", Args::new([user_id.clone()])).await?, profile_name.clone(), call(world, "builtins:int", Args::new([limit.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.look_up("sqlite3:OperationalError").await?).await? {
done_4 = block(async {
rows = world.call(&world.call(&conn, "execute", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.telegram:_UNLINKED_SELECT_HEAD").await?, &world.look_up("persistence.sqlite.conversation._store.telegram:_UNLINKED_SELECT_TAIL").await?).await?, Val::tuple([call(world, "builtins:str", Args::new([user_id.clone()])).await?, call(world, "builtins:int", Args::new([limit.clone()])).await?])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
}
}
done_4?;
Ok(Flow::Next)
}).await;
        leave(world, &scope_1, done_2).await?;
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &rows).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let row = thing_8;
                all_6.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.telegram:_rich_row",
                        Args::new([row.clone()]),
                    )
                    .await?,
                );
            }
            all_6
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.telegram:_normalize_telegram_topic_profile_name",
        normalize_telegram_topic_profile_name
    ),
    code!(
        "persistence.sqlite.conversation._store.telegram:list_unlinked_telegram_sessions_for_user",
        list_unlinked_telegram_sessions_for_user
    ),
];
