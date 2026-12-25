-- The index for Chinese text that an earlier Hermes made. Its triggers need a tokenizer that no program has any more, so
-- each new message fails. From tests/persistence_sqlite/core/test_fts_cjk_index_retirement.py of Hermes v1.0.8 (MIT, see
-- test-kit/HERMES-LICENSE).
CREATE VIEW messages_fts_cjk_src AS SELECT id, role, content, tool_name, tool_calls FROM messages WHERE role <> 'tool';
CREATE VIRTUAL TABLE messages_fts_cjk USING fts5(content, tool_name, tool_calls,
    content='messages_fts_cjk_src', content_rowid='id', tokenize='unicode61');
INSERT INTO messages_fts_cjk(messages_fts_cjk) VALUES('rebuild');
INSERT INTO state_meta (key, value) VALUES ('fts_cjk_rebuild_high_water', '1'), ('fts_cjk_rebuild_progress', '0'),
    ('fts_cjk_stale', '1');
CREATE TRIGGER messages_fts_cjk_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts_cjk(rowid, content) VALUES (new.id, new.content);
END;
CREATE TRIGGER messages_fts_cjk_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts_cjk(rowid, content) VALUES (old.id, old.content);
END;
CREATE TRIGGER messages_fts_cjk_update AFTER UPDATE ON messages BEGIN
    INSERT INTO messages_fts_cjk(rowid, content) VALUES (new.id, new.content);
END;
PRAGMA writable_schema=ON;
UPDATE sqlite_master SET sql = replace(sql, '''unicode61''', '''cjk_unicode61''') WHERE name = 'messages_fts_cjk';
PRAGMA writable_schema=RESET;
