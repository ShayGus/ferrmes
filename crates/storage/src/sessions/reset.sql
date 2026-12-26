-- Adds the next part of a chat. It has the place of the part before it, and none of its messages.
INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, thread_id, display_name,
    origin_json, model, model_config, tool_names, parent_session_id, cwd, git_branch, git_repo_root,
    profile_name, started_at)
SELECT :next, :source, COALESCE(created_source, :source), user_id, session_key, chat_id, chat_type, thread_id,
    display_name, origin_json, COALESCE(:model, model), :model_config, tool_names, id,
    COALESCE(:cwd, cwd), git_branch, git_repo_root, profile_name, :started_at
FROM sessions WHERE id = :part
