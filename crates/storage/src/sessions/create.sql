-- Adds a chat. If the chat is there, the values that it has stay, and only the missing ones are filled.
--
-- Three rules are special. `unknown` is the source of a chat that Hermes made only to count tokens, so a real source
-- replaces it. A route writes `local` as the source, so `local` never replaces the place where a chat was made. And
-- a chat that knows only which chat it replaced takes the other settings from the new ones.
--
-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, thread_id, model,
    model_config, system_prompt_hash, parent_session_id, cwd, profile_name, transport_profile, git_repo_root,
    origin_json, display_name, started_at)
VALUES (:id, :source, :source, :user_id, :session_key, :chat_id, :chat_type, :thread_id, :model,
    :model_config, :system_prompt_hash, :parent, :cwd, :profile_name, :transport_profile, :git_repo_root,
    :origin_json, :display_name, :started_at)
ON CONFLICT (id) DO UPDATE SET
    source = CASE WHEN sessions.source = 'unknown' THEN excluded.source ELSE sessions.source END,
    created_source = CASE
        WHEN COALESCE(sessions.created_source, '') IN ('', 'unknown', 'local')
        THEN COALESCE(NULLIF(excluded.created_source, 'local'), sessions.created_source)
        ELSE sessions.created_source
    END,
    model = COALESCE(sessions.model, excluded.model),
    model_config = CASE
        WHEN excluded.model_config IS NOT NULL
            AND json_type(sessions.model_config, '$._reset_from') IS NOT NULL
            AND json_remove(sessions.model_config, '$._reset_from') = '{}'
        THEN json_set(json_remove(excluded.model_config, '$._delegate_from'),
            '$._reset_from', json_extract(sessions.model_config, '$._reset_from'))
        ELSE COALESCE(sessions.model_config, excluded.model_config)
    END,
    system_prompt_hash = COALESCE(sessions.system_prompt_hash, excluded.system_prompt_hash),
    system_prompt = CASE
        WHEN sessions.system_prompt_hash IS NULL AND excluded.system_prompt_hash IS NOT NULL THEN NULL
        ELSE sessions.system_prompt
    END,
    session_key = COALESCE(sessions.session_key, excluded.session_key),
    chat_id = COALESCE(sessions.chat_id, excluded.chat_id),
    chat_type = COALESCE(sessions.chat_type, excluded.chat_type),
    thread_id = COALESCE(sessions.thread_id, excluded.thread_id),
    parent_session_id = COALESCE(sessions.parent_session_id, excluded.parent_session_id),
    cwd = COALESCE(sessions.cwd, excluded.cwd),
    profile_name = COALESCE(sessions.profile_name, excluded.profile_name),
    transport_profile = COALESCE(sessions.transport_profile, excluded.transport_profile),
    git_repo_root = COALESCE(sessions.git_repo_root, excluded.git_repo_root),
    origin_json = COALESCE(sessions.origin_json, excluded.origin_json),
    display_name = COALESCE(sessions.display_name, excluded.display_name)
