//! `persistence.workers.compaction` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.workers.compaction:_rows`
fn rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        Ok(if rows.is_none() {
            Val::None
        } else {
            list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    all_1.push(call(world, "builtins:dict", Args::new([row.clone()])).await?);
                }
                all_1
            })
        })
    })
}

/// `persistence.workers.compaction:WorkerCompaction.payload`
fn worker_compaction_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("messages"),
                call(
                    world,
                    "persistence.workers.compaction:_rows",
                    Args::new([world.get(&this, "messages").await?]),
                )
                .await?,
            );
            new_1.put(
                text("model_config_patch"),
                if world.get(&this, "model_config_patch").await?.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&this, "model_config_patch").await?]),
                    )
                    .await?
                },
            );
            new_1.put(text("watermark"), world.get(&this, "watermark").await?);
            new_1.put(text("lock_holder"), world.get(&this, "lock_holder").await?);
            new_1.put(text("tail_count"), world.get(&this, "tail_count").await?);
            new_1.put(
                text("carried_messages"),
                call(
                    world,
                    "persistence.workers.compaction:_rows",
                    Args::new([world.get(&this, "carried_messages").await?]),
                )
                .await?,
            );
            new_1.put(
                text("covered_ids"),
                if world.get(&this, "covered_ids").await?.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:list",
                        Args::new([world.get(&this, "covered_ids").await?]),
                    )
                    .await?
                },
            );
            new_1.put(
                text("unresolved_held"),
                call(
                    world,
                    "persistence.workers.compaction:_rows",
                    Args::new([world.get(&this, "unresolved_held").await?]),
                )
                .await?,
            );
            new_1.put(
                text("held_for_cas"),
                call(
                    world,
                    "persistence.workers.compaction:_rows",
                    Args::new([world.get(&this, "held_for_cas").await?]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.workers.compaction:WorkerCompressionPublication.payload`
fn worker_compression_publication_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("child_session_id"),
                world.get(&this, "child_session_id").await?,
            );
            new_1.put(text("source"), world.get(&this, "source").await?);
            new_1.put(
                text("messages"),
                call(
                    world,
                    "persistence.workers.compaction:_rows",
                    Args::new([world.get(&this, "messages").await?]),
                )
                .await?,
            );
            new_1.put(text("model"), world.get(&this, "model").await?);
            new_1.put(
                text("model_config"),
                if world.get(&this, "model_config").await?.is_none() {
                    Val::None
                } else {
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&this, "model_config").await?]),
                    )
                    .await?
                },
            );
            new_1.put(
                text("system_prompt"),
                world.get(&this, "system_prompt").await?,
            );
            new_1.put(text("cwd"), world.get(&this, "cwd").await?);
            new_1.put(
                text("profile_name"),
                world.get(&this, "profile_name").await?,
            );
            new_1.put(
                text("compression_lock_holder"),
                world.get(&this, "compression_lock_holder").await?,
            );
            new_1.put(
                text("require_compression_lease"),
                world.get(&this, "require_compression_lease").await?,
            );
            new_1.put(
                text("require_lease_refresh"),
                world.get(&this, "require_lease_refresh").await?,
            );
            new_1.put(
                text("lease_ttl_seconds"),
                world.get(&this, "lease_ttl_seconds").await?,
            );
            new_1.put(text("watermark"), world.get(&this, "watermark").await?);
            new_1.put(
                text("watermark_ceiling"),
                world.get(&this, "watermark_ceiling").await?,
            );
            new_1.done()
        })
    })
}

/// `persistence.workers.compaction:WorkerCompactionVerbs.compact_transcript`
fn worker_compaction_verbs_compact_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compaction:WorkerCompactionVerbs.publish_compression_child`
fn worker_compaction_verbs_publish_compression_child(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.workers.compaction:WorkerCompactionVerbs.append_compression_transcript`
fn worker_compaction_verbs_append_compression_transcript(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!("persistence.workers.compaction:_rows", rows),
    code!(
        "persistence.workers.compaction:WorkerCompaction.payload",
        worker_compaction_payload
    ),
    code!(
        "persistence.workers.compaction:WorkerCompressionPublication.payload",
        worker_compression_publication_payload
    ),
    code!(
        "persistence.workers.compaction:WorkerCompactionVerbs.compact_transcript",
        worker_compaction_verbs_compact_transcript
    ),
    code!(
        "persistence.workers.compaction:WorkerCompactionVerbs.publish_compression_child",
        worker_compaction_verbs_publish_compression_child
    ),
    code!(
        "persistence.workers.compaction:WorkerCompactionVerbs.append_compression_transcript",
        worker_compaction_verbs_append_compression_transcript
    ),
];
