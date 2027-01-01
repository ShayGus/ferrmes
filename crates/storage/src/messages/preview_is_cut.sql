-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
-- A result without a name can be a card, so it stays whole. The ids count through all chats: "the same turn" ends at
-- the next message of the user in this chat.
(message.role = 'tool'
    AND typeof(message.content) = 'text'
    AND length(message.content) > :preview
    AND substr(message.content, 1, 6) != (char(0) || 'json:')
    AND COALESCE(message.tool_name, '') NOT IN ('', 'browser_take_screenshot', 'clarify', 'delegate_task', 'edit_file',
        'image_generate', 'manage_catalog', 'manage_connections', 'message_agent', 'patch', 'set_theme', 'setup_beat',
        'setup_mcp', 'text_to_speech', 'todo', 'todo_list', 'tool_call', 'vision_analyze', 'web_search', 'write_file')
    AND instr(message.content, 'MEDIA:') = 0
    AND NOT (message.tool_name = 'terminal' AND message.tool_call_id IS NOT NULL AND EXISTS (
        SELECT 1 FROM messages AS answer
        WHERE answer.id = (
                SELECT earlier.id FROM messages AS earlier
                WHERE earlier.session_id = message.session_id AND earlier.id < message.id AND earlier.role = 'assistant'
                ORDER BY earlier.id DESC LIMIT 1
            )
            AND answer.tool_calls IS NOT NULL
            AND CASE WHEN answer.tool_calls LIKE '%-p %chat%-q%Message from%' AND json_valid(answer.tool_calls)
                THEN EXISTS (
                    SELECT 1 FROM json_each(answer.tool_calls) AS call
                    WHERE EXISTS (
                            SELECT 1 FROM json_each(json_array(/*ids of the call*/)) AS named
                            JOIN json_each(json_array(/*ids of the result*/)) AS answered ON named.value = answered.value
                            WHERE named.value <> ''
                        )
                        AND call.value LIKE '%-p %chat%-q%Message from%'
                )
                ELSE 0 END
    ))
    AND NOT (COALESCE(message.tool_name, '') NOT IN ('terminal', 'execute_code', 'read_file', 'search_files',
            'list_files', 'web_extract', 'browser_exec', 'browser_snapshot', 'skill_view', 'session_search')
        AND EXISTS (
            SELECT 1 FROM messages AS answer
            WHERE answer.session_id = message.session_id
                AND answer.id > message.id
                AND answer.id < COALESCE((
                    SELECT question.id FROM messages AS question
                    WHERE question.session_id = message.session_id AND question.id > message.id AND question.role = 'user'
                    ORDER BY question.id LIMIT 1
                ), 9223372036854775807)
                AND answer.role = 'assistant'
                AND answer.content IS NOT NULL
                AND instr(answer.content, 'MEDIA:') > 0
        )))
