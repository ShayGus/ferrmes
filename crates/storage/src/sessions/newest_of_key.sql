-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT s.id, (COALESCE(s.message_count, 0) > 0 OR EXISTS ( SELECT 1 FROM messages WHERE messages.session_id =
    s.id LIMIT 1 )) AS _has_messages FROM sessions s WHERE 1=1 AND s.session_key = ? AND s.source = ? AND NOT
    ((COALESCE(json_extract((CASE WHEN json_valid(s.model_config) THEN s.model_config ELSE json_object() END),
    '$._delegate_from'), '') <> '' OR COALESCE(s.created_source, '') = 'subagent') AND json_extract((CASE WHEN
    json_valid(s.model_config) THEN s.model_config ELSE json_object() END), '$._reset_from') IS NULL AND
    json_extract((CASE WHEN json_valid(s.model_config) THEN s.model_config ELSE json_object() END),
    '$._chat_adopted') IS NULL) AND (s.ended_at IS NULL OR s.end_reason IN ('agent_close', 'ws_orphan_reap',
    'superseded_by_resume', 'startup_orphan_reap') OR (s.handoff_state = 'completed')) AND NOT EXISTS ( SELECT
    1 FROM sessions b WHERE b.session_key = s.session_key AND b.source = s.source AND b.ended_at IS NOT NULL
    AND b.end_reason IN ('session_reset', 'session_switch', 'idle', 'daily', 'suspended',
    'resume_pending_expired') AND b.ended_at > COALESCE(s.last_activity_at, s.started_at) ) ORDER BY
    _has_messages DESC, COALESCE(s.last_activity_at, s.started_at) DESC LIMIT 1
