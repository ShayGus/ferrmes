-- The rows of a list of chats. The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved,
    /*preview*/ AS _preview_raw,
    COALESCE((SELECT MAX(_act_v.v) FROM (SELECT s.last_activity_at AS v UNION ALL SELECT (SELECT MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = s.id AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0), (SELECT _win.v FROM (SELECT s.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0)) AS last_active
