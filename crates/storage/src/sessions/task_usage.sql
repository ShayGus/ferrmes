-- Adds what a question beside the turns used, such as the one for a title. The row of the chat keeps its own numbers.
--
-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
INSERT INTO session_model_usage (
    session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count,
    input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, first_seen, last_seen
)
SELECT
    id, :model, :provider, :base_url, '', :task, :calls,
    :input, :output, :cache_read, :cache_write, :reasoning, :now, :now
FROM sessions WHERE id = :id
ON CONFLICT (session_id, model, billing_provider, billing_base_url, billing_mode, task) DO UPDATE SET
    api_call_count = api_call_count + excluded.api_call_count,
    input_tokens = input_tokens + excluded.input_tokens,
    output_tokens = output_tokens + excluded.output_tokens,
    cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens,
    cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
    reasoning_tokens = reasoning_tokens + excluded.reasoning_tokens,
    last_seen = excluded.last_seen
