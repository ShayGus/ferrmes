-- A file with the columns of the first Hermes, and the first form of the search index. The columns are those of
-- persistence/sqlite/admin/_schema_history.py of Hermes v1.0.8.
CREATE TABLE schema_version (version INTEGER NOT NULL);
INSERT INTO schema_version VALUES (1);
CREATE TABLE sessions (
    id TEXT PRIMARY KEY, source TEXT NOT NULL, user_id TEXT, model TEXT, model_config TEXT, system_prompt TEXT,
    parent_session_id TEXT, started_at REAL NOT NULL, ended_at REAL, end_reason TEXT, message_count INTEGER DEFAULT 0,
    tool_call_count INTEGER DEFAULT 0, input_tokens INTEGER DEFAULT 0, output_tokens INTEGER DEFAULT 0,
    FOREIGN KEY (parent_session_id) REFERENCES sessions(id)
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT, session_id TEXT NOT NULL REFERENCES sessions(id), role TEXT NOT NULL,
    content TEXT, tool_call_id TEXT, tool_calls TEXT, tool_name TEXT, timestamp REAL NOT NULL, token_count INTEGER
);
CREATE INDEX idx_messages_session ON messages(session_id, timestamp);
CREATE VIRTUAL TABLE messages_fts USING fts5(content, content=messages, content_rowid=id);
CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
END;
CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content);
END;
CREATE TRIGGER messages_fts_update AFTER UPDATE ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, content) VALUES('delete', old.id, old.content);
    INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
END;
INSERT INTO sessions (id, source, model, system_prompt, started_at, ended_at, end_reason, message_count, input_tokens, output_tokens)
VALUES ('one', 'cli', 'm', 'Be kind.', 100.5, 200.5, 'cli_close', 2, 7, 9),
       ('two', 'telegram', NULL, 'Be kind.', 300.5, NULL, NULL, 1, 0, 0);
INSERT INTO messages (session_id, role, content, tool_calls, tool_name, timestamp)
VALUES ('one', 'user', 'hello from the first one', NULL, NULL, 101.5),
       ('one', 'assistant', 'hello back', '[{"id": "c1", "function": {"name": "terminal", "arguments": "{}"}}]', NULL, 102.5),
       ('two', 'user', 'another chat', NULL, NULL, 301.5);
