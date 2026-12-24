//! `persistence.workers.executions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.executions:WorkerExecutionRecord.__post_init__`
fn worker_execution_record_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if ordered(
            world,
            &world.get(&this, "last_sequence").await?,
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
                    Args::new([text("WorkerExecutionRecord.last_sequence must be >= 0")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.workers.executions:WorkerExecutionRepository.detached_reservations`
fn worker_execution_repository_detached_reservations(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.detached_holds`
fn worker_execution_repository_detached_holds(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.recheck_detached_hold`
fn worker_execution_repository_recheck_detached_hold(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.record_hold_stop`
fn worker_execution_repository_record_hold_stop(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.register`
fn worker_execution_repository_register(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.adopt`
fn worker_execution_repository_adopt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.reserve_for_admission`
fn worker_execution_repository_reserve_for_admission(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.lose_reservation`
fn worker_execution_repository_lose_reservation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.reserve_child`
fn worker_execution_repository_reserve_child(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.persist_operation`
fn worker_execution_repository_persist_operation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.finish`
fn worker_execution_repository_finish(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.record_usage`
fn worker_execution_repository_record_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.record_auxiliary_usage`
fn worker_execution_repository_record_auxiliary_usage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.acquire_turn_lease`
fn worker_execution_repository_acquire_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.renew_turn_lease`
fn worker_execution_repository_renew_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.cleanup_turn_lease`
fn worker_execution_repository_cleanup_turn_lease(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.verify_claim`
fn worker_execution_repository_verify_claim(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.execution_session`
fn worker_execution_repository_execution_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.executions:WorkerExecutionRepository.has_live_worker`
fn worker_execution_repository_has_live_worker(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.executions:WorkerExecutionRecord.__post_init__",
        worker_execution_record_post_init
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.detached_reservations",
        worker_execution_repository_detached_reservations
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.detached_holds",
        worker_execution_repository_detached_holds
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.recheck_detached_hold",
        worker_execution_repository_recheck_detached_hold
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.record_hold_stop",
        worker_execution_repository_record_hold_stop
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.register",
        worker_execution_repository_register
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.adopt",
        worker_execution_repository_adopt
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.reserve_for_admission",
        worker_execution_repository_reserve_for_admission
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.lose_reservation",
        worker_execution_repository_lose_reservation
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.reserve_child",
        worker_execution_repository_reserve_child
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.persist_operation",
        worker_execution_repository_persist_operation
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.finish",
        worker_execution_repository_finish
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.record_usage",
        worker_execution_repository_record_usage
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.record_auxiliary_usage",
        worker_execution_repository_record_auxiliary_usage
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.acquire_turn_lease",
        worker_execution_repository_acquire_turn_lease
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.renew_turn_lease",
        worker_execution_repository_renew_turn_lease
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.cleanup_turn_lease",
        worker_execution_repository_cleanup_turn_lease
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.verify_claim",
        worker_execution_repository_verify_claim
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.execution_session",
        worker_execution_repository_execution_session
    ),
    code!(
        "persistence.workers.executions:WorkerExecutionRepository.has_live_worker",
        worker_execution_repository_has_live_worker
    ),
];
