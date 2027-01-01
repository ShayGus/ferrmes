-- Whether `child` goes on with the chat of `parent`. The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
parent.end_reason = 'compression'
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
