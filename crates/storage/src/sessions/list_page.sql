-- A page of the list of chats, the one with the last activity first. A chat that Hermes made shorter is one chat with the
-- time of its last part. The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
WITH RECURSIVE chain(root_id, cur_id) AS (
    SELECT s.id, s.id FROM sessions s /*seed*/
    UNION ALL
    SELECT c.root_id, child.id
    FROM chain c
    JOIN sessions parent ON parent.id = c.cur_id
    JOIN sessions child ON child.parent_session_id = c.cur_id
    WHERE /*is_next_part*/
),
chain_max AS (
    SELECT root_id,
        MAX(COALESCE((SELECT MAX(_act_v.v) FROM (SELECT (SELECT last_activity_at FROM sessions _act_s WHERE _act_s.id = cur_id) AS v UNION ALL SELECT (SELECT MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = cur_id AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0), (SELECT _win.v FROM (SELECT (SELECT started_at FROM sessions _act_s WHERE _act_s.id = cur_id) AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0))) AS effective_last_active
    FROM chain
    GROUP BY root_id
),
page AS (
    SELECT s.id AS page_id,
        COALESCE(cm.effective_last_active, COALESCE((SELECT MAX(_act_v.v) FROM (SELECT s.last_activity_at AS v UNION ALL SELECT (SELECT MAX(_act_m.timestamp) FROM messages _act_m INDEXED BY idx_messages_session WHERE _act_m.session_id = s.id AND _act_m.timestamp BETWEEN 0.0 AND 4200000000.0)) _act_v WHERE _act_v.v BETWEEN 0.0 AND 4200000000.0), (SELECT _win.v FROM (SELECT s.started_at AS v) _win WHERE _win.v BETWEEN 0.0 AND 4200000000.0))) AS effective_last_active
    FROM sessions s
    LEFT JOIN chain_max cm ON cm.root_id = s.id
    /*where*/
    ORDER BY effective_last_active DESC, s.started_at DESC, s.id DESC
    LIMIT :limit OFFSET :offset
)
/*columns*/
FROM page
JOIN sessions s ON s.id = page.page_id
LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash
ORDER BY page.effective_last_active DESC, s.started_at DESC, s.id DESC
