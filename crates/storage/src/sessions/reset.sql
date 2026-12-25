-- Adds the next part of a chat. It has the place of the part before it, and none of its messages.
INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, thread_id, display_name,
    origin_json, transport_profile, model, model_config, parent_session_id, cwd, profile_name, started_at)
SELECT :next, COALESCE(created_source, source), COALESCE(created_source, source), user_id, session_key, chat_id,
    chat_type, thread_id, display_name, origin_json, transport_profile, model, :model_config, id, cwd, profile_name,
    :started_at
FROM sessions WHERE id = :part
