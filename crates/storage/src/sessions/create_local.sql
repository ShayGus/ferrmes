-- Adds a chat with a person at this computer. A chat that is there stays as it is.
--
-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
INSERT INTO sessions (id, source, created_source, user_id, session_key, chat_id, chat_type, model, cwd,
    profile_name, origin_json, started_at)
VALUES (:id, :source, :source, :user_id, :session_key, :chat_id, :chat_type, :model, :cwd,
    :profile_name, :origin_json, :started_at)
ON CONFLICT (id) DO NOTHING
