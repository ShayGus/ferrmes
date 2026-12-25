-- The word index before version 3 of its form: it reads the messages themselves. From `_install_raw_messages_base` in
-- tests/persistence_sqlite/core/test_fts_layout_drift.py of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).
DROP TRIGGER messages_fts_insert;
DROP TRIGGER messages_fts_delete;
DROP TRIGGER messages_fts_update;
DROP TABLE messages_fts;
DROP VIEW IF EXISTS messages_fts_src;
CREATE VIRTUAL TABLE messages_fts USING fts5(content, tool_name, tool_calls, content='messages', content_rowid='id');
INSERT INTO messages_fts(messages_fts) VALUES('rebuild');
UPDATE state_meta SET value = '2' WHERE key = 'fts_storage_version';
