-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
WITH RECURSIVE up(pid, n) AS (
    SELECT parent_session_id, 1 FROM sessions WHERE id = ?
    UNION ALL
    SELECT s.parent_session_id, up.n + 1 FROM up JOIN sessions s ON s.id = up.pid
    WHERE s.end_reason = 'compression' AND s.created_source = ? AND up.n < ?
)
SELECT 1 FROM up CROSS JOIN sessions s ON s.id = up.pid
WHERE s.end_reason = 'compression' AND COALESCE(s.created_source, '') IN ('', 'unknown', 'local')
LIMIT 1
