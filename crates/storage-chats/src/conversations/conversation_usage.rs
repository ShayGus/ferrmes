//! `persistence.conversation.usage` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.conversation.usage:TokenCounts.__post_init__`
fn token_counts_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("input_tokens"),
                text("output_tokens"),
                text("cache_read_tokens"),
                text("cache_write_tokens"),
                text("reasoning_tokens"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if ordered(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), name.clone()]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_lt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("TokenCounts.");
                            shown_3 += &shown(world, &name, ' ', "").await?;
                            shown_3.push_str(" must be >= 0");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.usage:UsageDelta.__post_init__`
fn usage_delta_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "api_call_count").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("UsageDelta.api_call_count must be >= 0")]),
                )
                .await?,
            )
            .await);
        }
        if (!world.get(&this, "source").await?.is_none())
            && !(world.is_true(&world.get(&this, "source").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("UsageDelta.source must be None or non-empty")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.usage:UsageTotalsQuery.__post_init__`
fn usage_totals_query_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "min_message_count").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("UsageTotalsQuery.min_message_count must be >= 0")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.conversation.usage:UsageRepository.record_auxiliary_usage`
fn usage_repository_record_auxiliary_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.set_billing_route`
fn usage_repository_set_billing_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.recent_route`
fn usage_repository_recent_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.usage_totals`
fn usage_repository_usage_totals(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.auxiliary_usage_by_task`
fn usage_repository_auxiliary_usage_by_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.prompt_cache_clock`
fn usage_repository_prompt_cache_clock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.prompt_cache_generation`
fn usage_repository_prompt_cache_generation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.queue_usage`
fn usage_repository_queue_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageRepository.flush_usage`
fn usage_repository_flush_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.daily_usage`
fn usage_analytics_daily_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.session_usage_by_model`
fn usage_analytics_session_usage_by_model(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.session_usage_totals`
fn usage_analytics_session_usage_totals(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.session_usage_by_route`
fn usage_analytics_session_usage_by_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.session_tool_calls_by_route`
fn usage_analytics_session_tool_calls_by_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.call_usage_by_route`
fn usage_analytics_call_usage_by_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.auxiliary_usage_by_model_task`
fn usage_analytics_auxiliary_usage_by_model_task(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_sessions`
fn usage_analytics_insight_sessions(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_tool_result_counts`
fn usage_analytics_insight_tool_result_counts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_tool_call_payloads`
fn usage_analytics_insight_tool_call_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_skill_call_payloads`
fn usage_analytics_insight_skill_call_payloads(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_message_stats`
fn usage_analytics_insight_message_stats(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.conversation.usage:UsageAnalytics.insight_model_usage`
fn usage_analytics_insight_model_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.conversation.usage:TokenCounts.__post_init__",
        token_counts_post_init
    ),
    code!(
        "persistence.conversation.usage:UsageDelta.__post_init__",
        usage_delta_post_init
    ),
    code!(
        "persistence.conversation.usage:UsageTotalsQuery.__post_init__",
        usage_totals_query_post_init
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.record_auxiliary_usage",
        usage_repository_record_auxiliary_usage
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.set_billing_route",
        usage_repository_set_billing_route
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.recent_route",
        usage_repository_recent_route
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.usage_totals",
        usage_repository_usage_totals
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.auxiliary_usage_by_task",
        usage_repository_auxiliary_usage_by_task
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.prompt_cache_clock",
        usage_repository_prompt_cache_clock
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.prompt_cache_generation",
        usage_repository_prompt_cache_generation
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.queue_usage",
        usage_repository_queue_usage
    ),
    code!(
        "persistence.conversation.usage:UsageRepository.flush_usage",
        usage_repository_flush_usage
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.daily_usage",
        usage_analytics_daily_usage
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.session_usage_by_model",
        usage_analytics_session_usage_by_model
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.session_usage_totals",
        usage_analytics_session_usage_totals
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.session_usage_by_route",
        usage_analytics_session_usage_by_route
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.session_tool_calls_by_route",
        usage_analytics_session_tool_calls_by_route
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.call_usage_by_route",
        usage_analytics_call_usage_by_route
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.auxiliary_usage_by_model_task",
        usage_analytics_auxiliary_usage_by_model_task
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_sessions",
        usage_analytics_insight_sessions
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_tool_result_counts",
        usage_analytics_insight_tool_result_counts
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_tool_call_payloads",
        usage_analytics_insight_tool_call_payloads
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_skill_call_payloads",
        usage_analytics_insight_skill_call_payloads
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_message_stats",
        usage_analytics_insight_message_stats
    ),
    code!(
        "persistence.conversation.usage:UsageAnalytics.insight_model_usage",
        usage_analytics_insight_model_usage
    ),
];
