-- `_ORPHAN_CONTIGUITY_DONORS_SQL` of Hermes (MIT, see test-kit/HERMES-LICENSE).
WITH quiet AS (
  SELECT d.id, d.session_key, d.source, d.user_id, d.profile_name,
    COALESCE((SELECT MAX(_act_v.v) FROM (SELECT d.last_activity_at AS v UNION ALL SELECT (SELECT
        MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = d.id
        AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0),
      (SELECT _win.v FROM (SELECT d.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0)) AS last_active
  FROM sessions d
  WHERE d.session_key IS NOT NULL AND d.id != :orphan AND COALESCE(d.source, '') = COALESCE(:source, '')
    AND (COALESCE(d.user_id, '') = '' OR COALESCE(:user, '') = '' OR d.user_id = :user)
    AND (:owner IS NULL OR COALESCE(d.profile_name, :owner) = :profile)
)
SELECT id, session_key FROM quiet
WHERE last_active BETWEEN :from AND :to AND last_active < :last_active
ORDER BY last_active DESC
LIMIT 2
