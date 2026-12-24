//! `persistence.sqlite.conversation._store.display_writes` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.display_writes:merge_message_display_metadata`
fn merge_message_display_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let session_id = locals.take("session_id");
        let row_id = locals.take("row_id");
        let display_kind = locals.take("display_kind");
        let display_metadata = locals.take("display_metadata");
        if !world.is_true(&session_id).await?
            || world
                .is_instance(&row_id, &world.name("builtins:bool")?)
                .await?
            || !(world
                .is_instance(&row_id, &world.name("builtins:int")?)
                .await?)
            || (ordered(world, &row_id, &Val::Int(0), std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::Int(0));
        }
        let sets = list(vec![]);
        let params = list(vec![]);
        if world.is_true(&display_kind).await? {
            world
                .call(&sets, "append", Args::new([text("display_kind = ?")]))
                .await?;
            world
                .call(
                    &params,
                    "append",
                    Args::new([call(
                        world,
                        "persistence.sqlite.conversation._store.display_writes:_scrub_surrogates",
                        Args::new([display_kind.clone()]),
                    )
                    .await?]),
                )
                .await?;
        }
        if world.is_true(&display_metadata).await? {
            world.call(&sets, "append", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("display_metadata = ");
shown_1 += &shown(world, &world.look_up("persistence.sqlite.conversation._store.display_writes:_MERGE_DISPLAY_META").await?, ' ', "").await?;
Val::from(shown_1) }])).await?;
            world.call(&params, "append", Args::new([call(world, "persistence.sqlite.conversation._store.display_writes:_encode_display_metadata", Args::new([display_metadata.clone()])).await?])).await?;
        }
        if !world.is_true(&sets).await? {
            return Ok(Val::Int(0));
        }
        world
            .call(
                &holder,
                "_write_rowcount",
                Args::new([
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str("UPDATE messages SET ");
                        shown_2 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([sets.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str(" WHERE id = ? AND session_id = ? AND active = 1");
                        Val::from(shown_2)
                    },
                    Val::tuple({
                        let mut all_3 = Vec::new();
                        all_3.extend(world.items(&params).await?);
                        all_3.push(row_id.clone());
                        all_3.push(session_id.clone());
                        all_3
                    }),
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.display_writes:merge_message_display_metadata",
    merge_message_display_metadata
)];
