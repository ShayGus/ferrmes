
DROP TRIGGER IF EXISTS sessions_list_revision_insert;
CREATE TRIGGER IF NOT EXISTS sessions_list_revision_insert
AFTER INSERT ON sessions
BEGIN
    INSERT INTO state_meta(key, value) VALUES ('sessions_list_revision', 1)
    ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1;
    INSERT OR REPLACE INTO sessions_change_journal(revision, session_id) VALUES ((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision'), new.id);
    DELETE FROM sessions_change_journal
    WHERE revision <= (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision') - 4096 OR revision > (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision');
END;
DROP TRIGGER IF EXISTS sessions_list_revision_delete;
CREATE TRIGGER IF NOT EXISTS sessions_list_revision_delete
AFTER DELETE ON sessions
BEGIN
    INSERT INTO state_meta(key, value) VALUES ('sessions_list_revision', 1)
    ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1;
    INSERT OR REPLACE INTO sessions_change_journal(revision, session_id) VALUES ((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision'), old.id);
    DELETE FROM sessions_change_journal
    WHERE revision <= (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision') - 4096 OR revision > (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision');
END;
DROP TRIGGER IF EXISTS sessions_list_revision_update;
CREATE TRIGGER IF NOT EXISTS sessions_list_revision_update
AFTER UPDATE OF id, source, session_key, display_name, model, parent_session_id, started_at, ended_at, end_reason, message_count, tool_call_count, cwd, git_branch, git_repo_root, title, title_source, profile_name, archived, pinned, hidden, last_read_at, handoff_state, project_id ON sessions
WHEN old.id IS NOT new.id
  OR old.source IS NOT new.source
  OR old.session_key IS NOT new.session_key
  OR old.display_name IS NOT new.display_name
  OR old.model IS NOT new.model
  OR old.parent_session_id IS NOT new.parent_session_id
  OR old.started_at IS NOT new.started_at
  OR old.ended_at IS NOT new.ended_at
  OR old.end_reason IS NOT new.end_reason
  OR old.message_count IS NOT new.message_count
  OR old.tool_call_count IS NOT new.tool_call_count
  OR old.cwd IS NOT new.cwd
  OR old.git_branch IS NOT new.git_branch
  OR old.git_repo_root IS NOT new.git_repo_root
  OR old.title IS NOT new.title
  OR old.title_source IS NOT new.title_source
  OR old.profile_name IS NOT new.profile_name
  OR old.archived IS NOT new.archived
  OR old.pinned IS NOT new.pinned
  OR old.hidden IS NOT new.hidden
  OR old.last_read_at IS NOT new.last_read_at
  OR old.handoff_state IS NOT new.handoff_state
  OR old.project_id IS NOT new.project_id
BEGIN
    INSERT INTO state_meta(key, value) VALUES ('sessions_list_revision', 1)
    ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1;
    INSERT OR REPLACE INTO sessions_change_journal(revision, session_id) VALUES ((SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision'), new.id);
    DELETE FROM sessions_change_journal
    WHERE revision <= (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision') - 4096 OR revision > (SELECT CAST(value AS INTEGER) FROM state_meta WHERE key = 'sessions_list_revision');
END;
