//! `persistence.workers.compression` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.compression:WorkerCompressionRepository.acquire_compression_lock`
fn worker_compression_repository_acquire_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.renew_compression_lock`
fn worker_compression_repository_renew_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.compression_lock_holder`
fn worker_compression_repository_compression_lock_holder(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.cleanup_compression_lock`
fn worker_compression_repository_cleanup_compression_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.record_compression_cooldown`
fn worker_compression_repository_record_compression_cooldown(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.restore_compression_cooldown`
fn worker_compression_repository_restore_compression_cooldown(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.clear_compression_cooldown`
fn worker_compression_repository_clear_compression_cooldown(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.set_compression_fallback_streak`
fn worker_compression_repository_set_compression_fallback_streak(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.set_compression_ineffective_count`
fn worker_compression_repository_set_compression_ineffective_count(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.set_compression_recovery_deadline`
fn worker_compression_repository_set_compression_recovery_deadline(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.compression_watermark`
fn worker_compression_repository_compression_watermark(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.reopen_orphaned_compression`
fn worker_compression_repository_reopen_orphaned_compression(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression:WorkerCompressionRepository.compression_boundary`
fn worker_compression_repository_compression_boundary(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.acquire_compression_lock",
        worker_compression_repository_acquire_compression_lock
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.renew_compression_lock",
        worker_compression_repository_renew_compression_lock
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.compression_lock_holder",
        worker_compression_repository_compression_lock_holder
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.cleanup_compression_lock",
        worker_compression_repository_cleanup_compression_lock
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.record_compression_cooldown",
        worker_compression_repository_record_compression_cooldown
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.restore_compression_cooldown",
        worker_compression_repository_restore_compression_cooldown
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.clear_compression_cooldown",
        worker_compression_repository_clear_compression_cooldown
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.set_compression_fallback_streak",
        worker_compression_repository_set_compression_fallback_streak
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.set_compression_ineffective_count",
        worker_compression_repository_set_compression_ineffective_count
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.set_compression_recovery_deadline",
        worker_compression_repository_set_compression_recovery_deadline
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.compression_watermark",
        worker_compression_repository_compression_watermark
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.reopen_orphaned_compression",
        worker_compression_repository_reopen_orphaned_compression
    ),
    code!(
        "persistence.workers.compression:WorkerCompressionRepository.compression_boundary",
        worker_compression_repository_compression_boundary
    ),
];
