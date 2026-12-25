-- Writes the route of a chat with a person at this computer into its newest part, after a turn.
--
-- A chat that the gateway made has the source `local` from now on. Two kinds keep theirs, because the lists of chats
-- hide them. A chat of an older program keeps its source too.
UPDATE sessions SET
    source = CASE
        WHEN :chat LIKE 'local-%' AND first.source NOT IN ('tool', 'oneshot') THEN 'local'
        ELSE first.source
    END,
    profile_name = COALESCE(sessions.profile_name, :profile),
    session_key = :session_key,
    user_id = :user_id,
    chat_id = :chat_id,
    chat_type = :chat_type,
    thread_id = NULL,
    origin_json = :origin
FROM (SELECT source FROM sessions WHERE id = :chat) AS first
WHERE sessions.id = :part
