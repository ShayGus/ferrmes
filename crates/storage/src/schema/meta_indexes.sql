
CREATE INDEX IF NOT EXISTS idx_state_meta_local_lineage ON state_meta((CASE WHEN key GLOB 'gateway.local_policy.v1:*' AND json_valid(value) THEN json_array_length(value, '$.lineage') END))
;

CREATE INDEX IF NOT EXISTS idx_state_meta_local_policy_target
    ON state_meta(key, (CASE WHEN json_valid(value) THEN json_extract(value, '$.entry.session_id') END))
    WHERE key GLOB 'gateway.local_policy.v1:*'
;

CREATE INDEX IF NOT EXISTS idx_state_meta_local_target ON state_meta (
    CAST(CASE WHEN json_valid(value) THEN json_extract(value, '$.entry.session_id') END AS TEXT)
) WHERE key GLOB 'gateway.local_policy.v1:*'
;
