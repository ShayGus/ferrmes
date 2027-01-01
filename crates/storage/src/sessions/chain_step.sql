-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
SELECT child.id
FROM sessions parent
JOIN sessions child ON child.parent_session_id = parent.id
WHERE parent.id = ?
  AND /*is_next_part*/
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
