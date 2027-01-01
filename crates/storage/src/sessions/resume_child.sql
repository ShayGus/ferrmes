-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT id FROM sessions AS child WHERE child.parent_session_id = ? AND json_extract((CASE WHEN
    json_valid(child.model_config) THEN child.model_config ELSE json_object() END), '$._branched_from') IS
    NULL AND json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object()
    END), '$._delegate_from') IS NULL AND json_extract((CASE WHEN json_valid(child.model_config) THEN
    child.model_config ELSE json_object() END), '$._reset_from') IS NULL AND NOT EXISTS (SELECT 1 FROM
    sessions p WHERE p.id = child.parent_session_id AND p.end_reason IN ('session_reset', 'session_switch',
    'idle', 'daily', 'suspended', 'resume_pending_expired') AND child.session_key IS NOT NULL AND
    child.session_key != '' AND child.session_key = p.session_key) AND COALESCE(child.source, '') != 'tool'
    AND NOT (((COALESCE(json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE
    json_object() END), '$._delegate_from'), '') <> '' OR COALESCE(child.created_source, '') = 'subagent') AND
    json_extract((CASE WHEN json_valid(child.model_config) THEN child.model_config ELSE json_object() END),
    '$._reset_from') IS NULL AND json_extract((CASE WHEN json_valid(child.model_config) THEN
    child.model_config ELSE json_object() END), '$._chat_adopted') IS NULL) AND NOT EXISTS (SELECT 1 FROM
    sessions parent WHERE parent.id = child.parent_session_id AND parent.end_reason = 'compression' AND
    ((COALESCE(parent.created_source, '') = 'subagent' OR COALESCE(parent.source, '') = 'subagent' OR
    COALESCE(json_extract((CASE WHEN json_valid(parent.model_config) THEN parent.model_config ELSE
    json_object() END), '$._delegate_from'), '') <> '') AND json_extract((CASE WHEN
    json_valid(parent.model_config) THEN parent.model_config ELSE json_object() END), '$._chat_adopted') IS
    NULL))) ORDER BY child.started_at DESC, child.id DESC LIMIT 1
