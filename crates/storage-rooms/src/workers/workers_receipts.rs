//! `persistence.workers.receipts` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.receipts:WorkerReceiptReads.claim_origin`
fn worker_receipt_reads_claim_origin(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.receipts:WorkerReceiptReads.publication_target`
fn worker_receipt_reads_publication_target(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.receipts:WorkerReceiptReads.tool_dispatches`
fn worker_receipt_reads_tool_dispatches(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.workers.receipts:WorkerReceiptReads.claim_origin",
        worker_receipt_reads_claim_origin
    ),
    code!(
        "persistence.workers.receipts:WorkerReceiptReads.publication_target",
        worker_receipt_reads_publication_target
    ),
    code!(
        "persistence.workers.receipts:WorkerReceiptReads.tool_dispatches",
        worker_receipt_reads_tool_dispatches
    ),
];
