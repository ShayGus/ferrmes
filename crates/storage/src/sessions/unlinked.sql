-- The chats of a person on Telegram that no topic has, the newest first. The text of the SELECT is from Hermes Agent
-- v1.0.8 (MIT, see test-kit/HERMES-LICENSE): `persistence/sqlite/conversation/_store/telegram.py`.
SELECT s.id, s.title,
    /*preview*/ AS _preview_raw,
    COALESCE((SELECT MAX(_act_v.v) FROM (SELECT s.last_activity_at AS v UNION ALL SELECT (SELECT MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = s.id AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0), (SELECT _win.v FROM (SELECT s.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0)) AS last_active
FROM sessions s
WHERE s.source = 'telegram'
  AND s.user_id = :user
  /*scope*/
ORDER BY last_active DESC, s.started_at DESC
LIMIT :limit
