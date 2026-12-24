-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT child.id
FROM sessions parent
JOIN sessions child ON child.parent_session_id = parent.id
WHERE parent.id = ?
  AND parent.end_reason = 'compression'
  AND json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object() END),
      '$._branched_from') IS NULL
  AND json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object() END),
      '$._delegate_from') IS NULL
  AND NOT (json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object()
      END), '$._reset_from') IS NOT NULL OR EXISTS (SELECT 1 FROM sessions p WHERE p.id =
      child.parent_session_id AND p.end_reason IN ('session_reset', 'session_switch', 'idle', 'daily',
      'suspended', 'resume_pending_expired') AND child.session_key IS NOT NULL AND child.session_key != '' AND
      child.session_key = p.session_key))
  AND COALESCE(child.source, '') != 'tool'
  AND NOT (NOT ((COALESCE(parent.created_source, '') = 'subagent' OR COALESCE(parent.source, '') = 'subagent'
      OR COALESCE(json_extract((CASE WHEN json_valid(parent.model_config) THEN parent.model_config ELSE
      json_object() END), '$._delegate_from'), '') <> '') AND json_extract((CASE WHEN
      json_valid(parent.model_config) THEN parent.model_config ELSE json_object() END), '$._chat_adopted') IS
      NULL) AND ((COALESCE(json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE
      json_object() END), '$._delegate_from'), '') <> '' OR COALESCE(child.created_source, '') = 'subagent')
      AND json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object()
      END), '$._reset_from') IS NULL AND json_extract((CASE WHEN json_valid(child.model_config) THEN
      child.model_config ELSE json_object() END), '$._chat_adopted') IS NULL))
ORDER BY
  CASE
    WHEN child.end_reason = 'compression' THEN 0
    WHEN child.ended_at IS NULL THEN 1
    ELSE 2
  END,
  COALESCE((SELECT MAX(_act_v.v) FROM (SELECT child.last_activity_at AS v UNION ALL SELECT (SELECT
      MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id =
      child.id AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND
      4200000000.0), (SELECT _win.v FROM (SELECT child.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND
      4200000000.0)) DESC,
  child.started_at DESC,
  child.id DESC
LIMIT 1
