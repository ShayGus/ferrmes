//! `persistence.sqlite.conversation._store.media` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.media:retire_media`
fn retire_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let payload = locals.take("payload");
        let request_id = locals.take("request_id");
        let media_root = locals.take("media_root");
        let admission_media_references = world
            .look_up("session_rules.media:admission_media_references")
            .await?;
        let hosted_document_references = world
            .look_up("session_rules.media:hosted_document_references")
            .await?;
        let hosted = if !media_root.is_none() {
            world
                .call(
                    &hosted_document_references,
                    "__call__",
                    Args::new([request_id.clone(), payload.clone(), media_root.clone()]),
                )
                .await?
        } else {
            list(vec![])
        };
        let references = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .call(
                                &admission_media_references,
                                "__call__",
                                Args::new([payload.clone()]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1.extend(world.items(&hosted).await?);
            all_1.extend(
                world
                    .items(
                        &world
                            .call(
                                &world
                                    .call(
                                        &payload,
                                        "get",
                                        Args::new([text("api_turn_v1"), NewDict::default().done()]),
                                    )
                                    .await?,
                                "get",
                                Args::new([text("media"), list(vec![])]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1
        });
        let mut each_2 = Each::of(world, &references).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let reference = thing_3;
            let key = op(
                world,
                Op::Add,
                &world
                    .look_up("persistence.sqlite.conversation._store.media:PREFIX")
                    .await?,
                &world
                    .call(
                        &call(
                            world,
                            "hashlib:sha256",
                            Args::new([world
                                .call(
                                    &item(world, &reference, &text("path")).await?,
                                    "encode",
                                    Args::new([text("utf-8"), text("surrogatepass")]),
                                )
                                .await?]),
                        )
                        .await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("INSERT OR IGNORE INTO state_meta(key,value) VALUES(?,?)"),
                        Val::tuple([
                            key.clone(),
                            call(world, "json:dumps", Args::new([reference.clone()])).await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.conversation._store.media:retire_spillover`
fn retire_spillover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let session_ids = locals.take("session_ids");
        let id_chunks = world
            .look_up("persistence.sqlite.conversation._store.sql_common:_id_chunks")
            .await?;
        let placeholders = world
            .look_up("persistence.sqlite.conversation._store.sql_common:_placeholders")
            .await?;
        let spillover_sql_filter = world
            .look_up("persistence.sqlite.conversation._store.rules:SPILLOVER_SQL_FILTER")
            .await?;
        let retirement_candidates_in_text = world
            .look_up("session_rules.media:retirement_candidates_in_text")
            .await?;
        let mut content = Val::None;
        let mut api_content = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &id_chunks,
                    "__call__",
                    Args::new([
                        call(world, "builtins:list", Args::new([session_ids.clone()])).await?,
                    ]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let chunk = thing_2;
            let mut each_3 = Each::of(world, &world.call(&world.call(&conn, "execute", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("SELECT content, api_content FROM messages WHERE session_id IN (");
shown_7 += &shown(world, &world.call(&placeholders, "__call__", Args::new([chunk.clone()])).await?, ' ', "").await?;
shown_7.push_str(") AND ");
shown_7 += &shown(world, &spillover_sql_filter, ' ', "").await?;
Val::from(shown_7) }, chunk.clone()])).await?, "fetchall", Args::default()).await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                content = part_5;
                api_content = part_6;
                world.call(&conn, "executemany", Args::new([text("INSERT OR IGNORE INTO state_meta(key,value) VALUES(?,?)"), list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.call(&retirement_candidates_in_text, "__call__", Args::new([content.clone(), api_content.clone()])).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let n = thing_10;
all_8.push(Val::tuple([op(world, Op::Add, &world.look_up("persistence.sqlite.conversation._store.media:SPILLOVER_PREFIX").await?, &n).await?, call(world, "json:dumps", Args::new([n.clone()])).await?]));
}
all_8 })])).await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.conversation._store.media:retire_media",
        retire_media
    ),
    code!(
        "persistence.sqlite.conversation._store.media:retire_spillover",
        retire_spillover
    ),
];
