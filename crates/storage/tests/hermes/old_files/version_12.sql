-- The file of `test_startup_heals_null_active_rows` in
-- tests/persistence_sqlite/conversation_store/test_session_messages.py of Hermes v1.0.8 (MIT, see
-- test-kit/HERMES-LICENSE). The column `active` has no default, so an older Hermes saved messages without it.
CREATE TABLE schema_version (version INTEGER);
INSERT INTO schema_version VALUES (12);
CREATE TABLE sessions (
    id TEXT PRIMARY KEY, source TEXT, started_at REAL, ended_at REAL, message_count INTEGER DEFAULT 0,
    tool_call_count INTEGER DEFAULT 0, title TEXT, parent_session_id TEXT, model_config TEXT
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT, session_id TEXT NOT NULL, role TEXT NOT NULL, content TEXT, tool_call_id TEXT,
    tool_calls TEXT, tool_name TEXT, timestamp REAL NOT NULL, token_count INTEGER, finish_reason TEXT, reasoning TEXT,
    reasoning_content TEXT, reasoning_details TEXT, codex_reasoning_items TEXT, codex_message_items TEXT,
    platform_message_id TEXT, observed INTEGER DEFAULT 0
);
CREATE TABLE state_meta (key TEXT PRIMARY KEY, value TEXT);
ALTER TABLE messages ADD COLUMN active INTEGER;
ALTER TABLE messages ADD COLUMN compacted INTEGER DEFAULT 0;
INSERT INTO sessions (id, source, started_at) VALUES ('s1', 'discord', 1.0);
INSERT INTO messages (session_id, role, content, timestamp, active)
VALUES ('s1', 'user', 'old hidden turn', 1.0, NULL),
       ('s1', 'assistant', 'an answer that a person took back', 2.0, 0),
       ('s1', 'user', 'a visible turn', 3.0, 1);
