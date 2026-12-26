-- Adds what a turn used to its chat. A chat of an older program that has no `created_source` gets one.
--
-- The text of the statement is from Hermes (MIT, see test-kit/HERMES-LICENSE).
UPDATE sessions SET
    created_source = CASE
        WHEN COALESCE(created_source, '') NOT IN ('', 'unknown', 'local') THEN created_source
        WHEN source IN ('tool', 'oneshot') THEN 'cli'
        WHEN source = 'gui' THEN 'desktop'
        ELSE COALESCE(NULLIF(source, 'local'), created_source)
    END,
    input_tokens = input_tokens + :input,
    output_tokens = output_tokens + :output,
    cache_read_tokens = cache_read_tokens + :cache_read,
    cache_write_tokens = cache_write_tokens + :cache_write,
    reasoning_tokens = reasoning_tokens + :reasoning,
    estimated_cost_usd = COALESCE(estimated_cost_usd, 0),
    cost_status = 'unknown',
    cost_source = 'none',
    billing_provider = COALESCE(billing_provider, :provider),
    billing_base_url = COALESCE(billing_base_url, :base_url),
    model = COALESCE(model, :model),
    api_call_count = COALESCE(api_call_count, 0) + :calls
WHERE id = :id
