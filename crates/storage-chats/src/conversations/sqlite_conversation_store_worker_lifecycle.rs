//! `persistence.sqlite.conversation._store.worker_lifecycle` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction`
fn insert_session_row_in_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let conn = locals.take("conn");
        let session_id = locals.take("session_id");
        let source = locals.take("source");
        let model = locals.take("model");
        let mut model_config = locals.take("model_config");
        let system_prompt = locals.take("system_prompt");
        let user_id = locals.take("user_id");
        let session_key = locals.take("session_key");
        let chat_id = locals.take("chat_id");
        let chat_type = locals.take("chat_type");
        let thread_id = locals.take("thread_id");
        let parent_session_id = locals.take("parent_session_id");
        let cwd = locals.take("cwd");
        let mut profile_name = locals.take("profile_name");
        let git_repo_root = locals.take("git_repo_root");
        let origin_json = locals.take("origin_json");
        let display_name = locals.take("display_name");
        let transport_profile = locals.take("transport_profile");
        let upsert_keep_existing_sql = world
            .look_up("persistence.sqlite.conversation._store.sessions:_UPSERT_KEEP_EXISTING_SQL")
            .await?;
        let retired_prefix = world
            .look_up("persistence.sqlite.conversation._store.retirement:RETIRED_PREFIX")
            .await?;
        let prior = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT parent_session_id FROM sessions WHERE id=?"),
                            Val::tuple([session_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if prior.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .call(
                                    &conn,
                                    "execute",
                                    Args::new([
                                        text("SELECT 1 FROM state_meta WHERE key=?"),
                                        Val::tuple([op(
                                            world,
                                            Op::Add,
                                            &retired_prefix,
                                            &session_id,
                                        )
                                        .await?]),
                                    ]),
                                )
                                .await?,
                            "fetchone",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.conversation._store.worker_lifecycle:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &{
                            let first_1 = profile_name.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            profile_name = call(
                world,
                "persistence.sqlite.conversation._store.worker_lifecycle:_own_profile_name",
                Args::new([holder.clone()]),
            )
            .await?;
        }
        if world.is_true(&session_key).await?
            && world
                .is_instance(&model_config, &world.name("builtins:dict")?)
                .await?
            && (!world
                .call(&model_config, "get", Args::new([text("_reset_from")]))
                .await?
                .is_none())
            && (!world
                .call(&model_config, "get", Args::new([text("_delegate_from")]))
                .await?
                .is_none())
        {
            model_config = {
                let new_2 = NewDict::default();
                let mut each_3 = Each::of(
                    world,
                    &world.call(&model_config, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let key = part_5;
                    let value = part_6;
                    if !(!equal(world, &key, &text("_delegate_from")).await?) {
                        continue;
                    }
                    new_2.put(key.clone(), value.clone());
                }
                new_2.done()
            };
        }
        let system_prompt_hash = world
            .call(
                &holder,
                "_store_system_prompt",
                Args::new([conn.clone(), system_prompt.clone()]),
            )
            .await?;
        world.call(&conn, "execute", Args::new([op(world, Op::Add, &text("INSERT INTO sessions (\n           id, source, created_source, user_id, session_key, chat_id, chat_type, thread_id,\n           model, model_config, system_prompt, system_prompt_hash,\n           parent_session_id, cwd, profile_name, transport_profile, git_repo_root,\n           origin_json, display_name, started_at\n        )\n           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?)\n           ON CONFLICT(id) DO UPDATE SET\n               source = CASE\n                   WHEN sessions.source = 'unknown'\n                   THEN COALESCE(excluded.source, 'unknown')\n                   ELSE sessions.source\n               END,\n               model = COALESCE(sessions.model, excluded.model),\n               model_config = CASE\n                   WHEN excluded.model_config IS NOT NULL\n                        AND json_type(\n                            sessions.model_config, '$._reset_from'\n                        ) IS NOT NULL\n                        AND json_remove(\n                            sessions.model_config, '$._reset_from'\n                        ) = '{}'\n                   THEN json_set(\n                       -- a reset row is the chat itself: a delegate marker riding the incoming\n                       -- config would hide it from every list while it keeps the route (#109073)\n                       json_remove(excluded.model_config, '$._delegate_from'),\n                       '$._reset_from',\n                       json_extract(\n                           sessions.model_config, '$._reset_from'\n                       )\n                   )\n                   ELSE COALESCE(\n                       sessions.model_config, excluded.model_config\n                   )\n               END,\n               system_prompt_hash = COALESCE(\n                   sessions.system_prompt_hash,\n                   excluded.system_prompt_hash\n               ),\n               system_prompt = CASE\n                   WHEN sessions.system_prompt_hash IS NULL\n                        AND excluded.system_prompt_hash IS NOT NULL\n                   THEN NULL\n                   ELSE sessions.system_prompt\n               END,\n"), &upsert_keep_existing_sql).await?, Val::tuple([session_id.clone(), source.clone(), source.clone(), user_id.clone(), session_key.clone(), chat_id.clone(), chat_type.clone(), thread_id.clone(), model.clone(), if world.is_true(&model_config).await? { call(world, "json:dumps", Args::new([model_config.clone()])).await? } else { Val::None }, system_prompt_hash.clone(), parent_session_id.clone(), cwd.clone(), profile_name.clone(), transport_profile.clone(), git_repo_root.clone(), origin_json.clone(), display_name.clone(), call(world, "time:time", Args::default()).await?])])).await?;
        if !system_prompt_hash.is_none() {
            call(world, "persistence.sqlite.conversation._store.worker_lifecycle:_delete_unreferenced_system_prompts", Args::new([conn.clone()])).await?;
        }
        if world.is_true(&parent_session_id).await? {
            call(world, "persistence.sqlite.conversation._store.worker_lifecycle:_inherit_parent_session_metadata", Args::new([conn.clone(), session_id.clone()]).with("inherit_project", Val::Bool(prior.is_none() || (item(world, &prior, &Val::Int(0)).await?.is_none())))).await?;
        }
        let stamp_compression_ancestors = world
            .look_up(
                "persistence.sqlite.conversation._store.compression:stamp_compression_ancestors",
            )
            .await?;
        world
            .call(
                &stamp_compression_ancestors,
                "__call__",
                Args::new([conn.clone(), session_id.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "persistence.sqlite.conversation._store.worker_lifecycle:insert_session_row_in_transaction",
    insert_session_row_in_transaction
)];
