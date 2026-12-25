-- The file of `test_a_jsonl_converted_store_with_text_ids_opens_and_backfills` in
-- tests/persistence_sqlite/conversation_store/test_message_uid.py of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).
CREATE TABLE schema_version (version INTEGER NOT NULL);
INSERT INTO schema_version VALUES (30);
CREATE TABLE messages (id TEXT, session_id TEXT, role TEXT, content TEXT, tool_call_id TEXT,
  tool_calls TEXT, tool_name TEXT, timestamp TEXT, token_count TEXT, finish_reason TEXT,
  reasoning TEXT, reasoning_content TEXT, reasoning_details TEXT, codex_reasoning_items TEXT,
  codex_message_items TEXT, platform_message_id TEXT, observed TEXT, active TEXT,
  compacted INTEGER NOT NULL DEFAULT 0, effect_disposition TEXT, api_content TEXT,
  display_kind TEXT, display_metadata TEXT, _compressed_summary INTEGER NOT NULL DEFAULT 0,
  display_identity BLOB, display_order INTEGER, message_uid TEXT,
  absorbed_message_uids TEXT, tool_call_uids TEXT, tool_call_uid TEXT);
INSERT INTO messages (id, session_id, role, content, timestamp) VALUES
  ('11022', 's', 'user', 'hi', '1779587405.0'),
  ('11023', 's', 'assistant', 'hello', '1779587406.0'),
  ('5078', 's', 'user', 'older row whose text id sorts last', '1779587300.0');
