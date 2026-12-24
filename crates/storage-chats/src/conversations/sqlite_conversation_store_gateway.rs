//! `persistence.sqlite.conversation._store.gateway` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.gateway:list_gateway_sessions`
fn list_gateway_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let platform = locals.take("platform");
        let active_only = locals.take("active_only");
        world
            .call(&holder, "flush_for_read", Args::default())
            .await?;
        let mut query = {
            let mut shown_1 = String::new();
            shown_1.push_str("\n            SELECT sessions.*,\n                   COALESCE(sp.prompt, sessions.system_prompt)\n                       AS _system_prompt_resolved,\n                   ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.gateway:_sql_session_last_active",
                    Args::new([text("sessions")]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" AS last_active\n            FROM sessions\n            LEFT JOIN system_prompts sp\n              ON sp.hash = sessions.system_prompt_hash\n            WHERE session_key IS NOT NULL\n              AND started_at = (\n                  SELECT MAX(s2.started_at) FROM sessions s2\n                  WHERE s2.session_key = sessions.session_key\n              )\n        ");
            Val::from(shown_1)
        };
        let params = if world.is_true(&platform).await? {
            list(vec![platform.clone()])
        } else {
            list(vec![])
        };
        query = change(
            world,
            Op::Add,
            &query,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &if world.is_true(&platform).await? {
                        text(" AND LOWER(source) = LOWER(?)")
                    } else {
                        text("")
                    },
                    &if world.is_true(&active_only).await? {
                        text(" AND ended_at IS NULL")
                    } else {
                        text("")
                    },
                )
                .await?,
                &text(" ORDER BY last_active DESC"),
            )
            .await?,
        )
        .await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &holder,
                        "_read_all",
                        Args::new([query.clone(), params.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let r = thing_4;
                all_2.push(
                    call(
                        world,
                        "persistence.sqlite.conversation._store.gateway:_session_row_dict",
                        Args::new([r.clone()]),
                    )
                    .await?,
                );
            }
            all_2
        }))
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.gateway:list_gateway_sessions",
    list_gateway_sessions
)];
