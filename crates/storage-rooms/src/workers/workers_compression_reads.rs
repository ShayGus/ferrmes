//! `persistence.workers.compression_reads` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.compression_reads:WorkerCompressionReads.compression_session_context`
fn worker_compression_reads_compression_session_context(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression_reads:WorkerCompressionReads.compression_lineage_view`
fn worker_compression_reads_compression_lineage_view(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compression_reads:WorkerCompressionReads.compression_history`
fn worker_compression_reads_compression_history(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.compression_reads:WorkerCompressionReads.compression_session_context",
        worker_compression_reads_compression_session_context
    ),
    code!(
        "persistence.workers.compression_reads:WorkerCompressionReads.compression_lineage_view",
        worker_compression_reads_compression_lineage_view
    ),
    code!(
        "persistence.workers.compression_reads:WorkerCompressionReads.compression_history",
        worker_compression_reads_compression_history
    ),
];
