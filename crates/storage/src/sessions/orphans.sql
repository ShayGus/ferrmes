-- `_ORPHANS_SQL` of Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT o.id, o.source, o.user_id, o.started_at, o.parent_session_id, o.profile_name,
  COALESCE((SELECT MAX(_act_v.v) FROM (SELECT o.last_activity_at AS v UNION ALL SELECT (SELECT
      MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = o.id
      AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0),
    (SELECT _win.v FROM (SELECT o.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0)) AS last_active,
  (SELECT COUNT(*) FROM messages m WHERE m.session_id = o.id) AS message_count
FROM sessions o
WHERE o.session_key IS NULL
  AND EXISTS (SELECT 1 FROM messages m WHERE m.session_id = o.id)
  AND COALESCE(o.source, '') != 'tool'
  AND json_extract((CASE WHEN json_valid(o.model_config) THEN o.model_config ELSE json_object() END),
    '$._branched_from') IS NULL
  AND json_extract((CASE WHEN json_valid(o.model_config) THEN o.model_config ELSE json_object() END),
    '$._delegate_from') IS NULL
ORDER BY o.started_at ASC
