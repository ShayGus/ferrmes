//! `persistence.sqlite.gateway.hosted_room_attachments` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.gateway.hosted_room_attachments:_initialize`
fn initialize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS hosted_room_attachment_blobs (\n                blob_id TEXT PRIMARY KEY,\n                sha256 TEXT NOT NULL UNIQUE,\n                size INTEGER NOT NULL CHECK (size > 0),\n                ref_count INTEGER NOT NULL CHECK (ref_count > 0),\n                created_at REAL NOT NULL\n            )")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE TABLE IF NOT EXISTS hosted_room_attachments (\n                attachment_id TEXT PRIMARY KEY,\n                upload_id TEXT NOT NULL,\n                room_id TEXT NOT NULL,\n                event_id TEXT,\n                kind TEXT NOT NULL,\n                name TEXT NOT NULL,\n                size INTEGER NOT NULL CHECK (size > 0),\n                mime TEXT NOT NULL,\n                sha256 TEXT NOT NULL,\n                blob_id TEXT NOT NULL,\n                recipient_member_ids_json TEXT NOT NULL DEFAULT '[]',\n                viewer_access INTEGER NOT NULL DEFAULT 0 CHECK (viewer_access IN (0, 1)),\n                state TEXT NOT NULL CHECK (state IN ('uploaded', 'committed', 'disbanded')),\n                created_at REAL NOT NULL,\n                updated_at REAL NOT NULL,\n                expires_at REAL,\n                UNIQUE (room_id, upload_id),\n                FOREIGN KEY (blob_id) REFERENCES hosted_room_attachment_blobs(blob_id)\n            )")])).await?;
        let columns = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("PRAGMA table_info(hosted_room_attachments)")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row = thing_3;
                all_1.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("name")).await?]),
                    )
                    .await?,
                );
            }
            all_1
        })
        .await?;
        if !contains(world, &columns, &text("viewer_access")).await? {
            world.call(&conn, "execute", Args::new([text("ALTER TABLE hosted_room_attachments\n                   ADD COLUMN viewer_access INTEGER NOT NULL DEFAULT 0")])).await?;
        }
        if !contains(world, &columns, &text("catalog_name")).await? {
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([text(
                        "ALTER TABLE hosted_room_attachments ADD COLUMN catalog_name TEXT",
                    )]),
                )
                .await?;
            let reader = world
                .call(
                    &conn,
                    "execute",
                    Args::new([text(
                        "SELECT attachment_id, name FROM hosted_room_attachments",
                    )]),
                )
                .await?;
            let mut rows = Val::None;
            while world
                .is_true(&{
                    rows = world
                        .call(&reader, "fetchmany", Args::new([Val::Int(512)]))
                        .await?;
                    rows.clone()
                })
                .await?
            {
                world.call(&conn, "executemany", Args::new([text("UPDATE hosted_room_attachments SET catalog_name=? WHERE attachment_id=?"), list({ let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &rows).await?;
while let Some(thing_6) = each_5.next(world).await? {
let row = thing_6;
all_4.push(Val::tuple([call(world, "persistence.sqlite.gateway.hosted_room_attachments:fold_catalog_text", Args::new([call(world, "builtins:str", Args::new([item(world, &row, &text("name")).await?])).await?])).await?, item(world, &row, &text("attachment_id")).await?]));
}
all_4 })])).await?;
            }
        }
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_hosted_room_attachments_room_state\n               ON hosted_room_attachments(room_id, state, created_at)")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_hosted_room_attachments_expiry\n               ON hosted_room_attachments(expires_at)")])).await?;
        world.call(&conn, "execute", Args::new([text("CREATE INDEX IF NOT EXISTS idx_hosted_room_attachments_event\n               ON hosted_room_attachments(room_id, event_id)")])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_blob_path`
fn blob_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blob_root = locals.take("blob_root");
        let blob_id = locals.take("blob_id");
        if world
            .call(
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_attachments:_BLOB_ID_RE")
                    .await?,
                "fullmatch",
                Args::new([blob_id.clone()]),
            )
            .await?
            .is_none()
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentIntegrityError",
                    Args::new([text("stored blob id is invalid")]),
                )
                .await?,
            )
            .await);
        }
        op(world, Op::Div, &blob_root, &blob_id).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_write_blob`
fn write_blob(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let data = locals.take("data");
        let atomic_write_bytes = world.look_up("utils:atomic_write_bytes").await?;
        world
            .call(
                &atomic_write_bytes,
                "__call__",
                Args::new([target.clone(), data.clone()])
                    .with("tmp_prefix", text(".tmp-"))
                    .with("mode", Val::Int(384))
                    .with("fsync_dir", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_open_blob`
fn open_blob(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blob_root = locals.take("blob_root");
        let blob_id = locals.take("blob_id");
        let size = locals.take("size");
        let path = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_blob_path",
            Args::new([blob_root.clone(), blob_id.clone()]),
        )
        .await?;
        let flags = op(
            world,
            Op::Or,
            &world.look_up("os:O_RDONLY").await?,
            &call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("os").await?, text("O_NOFOLLOW"), Val::Int(0)]),
            )
            .await?,
        )
        .await?;
        let mut descriptor = Val::None;
        let mut done_1 = block(async {
            descriptor = call(world, "os:open", Args::new([path.clone(), flags.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
return Err(raised_from(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentIntegrityError", Args::new([text("canonical attachment blob is unavailable")])).await?, &exc).await);
}).await;
            }
        }
        done_1?;
        let mut done_3 = block(async {
let info = call(world, "os:fstat", Args::new([descriptor.clone()])).await?;
if !(world.is_true(&call(world, "stat:S_ISREG", Args::new([world.get(&info, "st_mode").await?])).await?).await?) || (!equal(world, &world.get(&info, "st_size").await?, &size).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentIntegrityError", Args::new([text("canonical attachment blob size changed")])).await?).await);
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:BaseException")?).await? {
                done_3 = block(async {
                    call(world, "os:close", Args::new([descriptor.clone()])).await?;
                    return Err(error_4.clone());
                })
                .await;
            }
        }
        done_3?;
        Ok(descriptor.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_read_blob`
fn read_blob(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blob_root = locals.take("blob_root");
        let blob_id = locals.take("blob_id");
        let size = locals.take("size");
        let sha256 = locals.take("sha256");
        let descriptor = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_open_blob",
            Args::new([blob_root.clone()])
                .with("blob_id", blob_id.clone())
                .with("size", size.clone()),
        )
        .await?;
        let mut data = Val::None;
        let done_1 = block(async {
let scope_2 = call(world, "os:fdopen", Args::new([descriptor.clone(), text("rb")]).with("closefd", Val::Bool(false))).await?;
let entered_4 = enter(world, &scope_2).await?;
let done_3 = block(async {
let handle = entered_4;
data = world.call(&handle, "read", Args::new([op(world, Op::Add, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:MAX_ATTACHMENT_BYTES").await?, &Val::Int(1)).await?])).await?;
Ok(Flow::Next)
}).await;
leave(world, &scope_2, done_3).await?;
Ok(Flow::Next)
}).await;
        block(async {
            call(world, "os:close", Args::new([descriptor.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        if (!equal(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &size,
        )
        .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &call(world, "hashlib:sha256", Args::new([data.clone()])).await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?,
                &sha256,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentIntegrityError",
                    Args::new([text("canonical attachment blob failed SHA-256 validation")]),
                )
                .await?,
            )
            .await);
        }
        Ok(data.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_read_blob_range`
fn read_blob_range(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blob_root = locals.take("blob_root");
        let blob_id = locals.take("blob_id");
        let size = locals.take("size");
        let offset = locals.take("offset");
        let length = locals.take("length");
        let descriptor = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_open_blob",
            Args::new([blob_root.clone()])
                .with("blob_id", blob_id.clone())
                .with("size", size.clone()),
        )
        .await?;
        let mut data = Val::None;
        let done_1 = block(async {
            let scope_2 = call(
                world,
                "os:fdopen",
                Args::new([descriptor.clone(), text("rb")]).with("closefd", Val::Bool(false)),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let handle = entered_4;
                world
                    .call(&handle, "seek", Args::new([offset.clone()]))
                    .await?;
                data = world
                    .call(&handle, "read", Args::new([length.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            call(world, "os:close", Args::new([descriptor.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &call(
                world,
                "builtins:min",
                Args::new([length.clone(), op(world, Op::Sub, &size, &offset).await?]),
            )
            .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentIntegrityError",
                    Args::new([text("canonical attachment blob size changed")]),
                )
                .await?,
            )
            .await);
        }
        Ok(data.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_metadata`
fn metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let idempotent = locals.take("idempotent");
        let result = {
            let new_1 = NewDict::default();
            new_1.put(
                text("attachment_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("attachment_id")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("kind"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("kind")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("name"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("name")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("size"),
                call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &row, &text("size")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("mime"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("mime")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("sha256"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("sha256")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("state"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("state")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("created_at"),
                call(
                    world,
                    "builtins:float",
                    Args::new([item(world, &row, &text("created_at")).await?]),
                )
                .await?,
            );
            new_1.put(text("idempotent"), idempotent.clone());
            new_1.done()
        };
        if !item(world, &row, &text("event_id")).await?.is_none() {
            put_item(
                world,
                &result,
                &text("event_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("event_id")).await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_require_viewer_room`
fn require_viewer_room(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let authority_gateway_id = locals.take("authority_gateway_id");
        let authority_epoch = locals.take("authority_epoch");
        if !(world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:table_exists",
                    Args::new([conn.clone(), text("hosted_rooms")]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("Group Chat is unavailable to viewers")]),
                )
                .await?,
            )
            .await);
        }
        let room = world.call(&world.call(&conn, "execute", Args::new([text("SELECT authority_gateway_id, authority_epoch, disbanded_at\n           FROM hosted_rooms WHERE room_id=?"), Val::tuple([room_id.clone()])])).await?, "fetchone", Args::default()).await?;
        if room.is_none()
            || (!item(world, &room, &text("disbanded_at")).await?.is_none())
            || (!equal(
                world,
                &item(world, &room, &text("authority_gateway_id")).await?,
                &authority_gateway_id,
            )
            .await?)
            || (!equal(
                world,
                &item(world, &room, &text("authority_epoch")).await?,
                &authority_epoch,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("Group Chat viewer authority changed")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                text("hosted_room_quarantine"),
                text("hosted_room_disband_fences"),
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let table = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_attachments:table_exists",
                        Args::new([conn.clone(), table.clone()]),
                    )
                    .await?,
                )
                .await?
                && (!world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([
                                    {
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("SELECT 1 FROM ");
                                        shown_3 += &shown(world, &table, ' ', "").await?;
                                        shown_3.push_str(" WHERE room_id=?");
                                        Val::from(shown_3)
                                    },
                                    Val::tuple([room_id.clone()]),
                                ]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?
                    .is_none())
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("Group Chat is unavailable to viewers")])).await?).await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row`
fn read_committed_row(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let attachment_id = locals.take("attachment_id");
        let recipient_member_id = locals.take("recipient_member_id");
        let normalized_event = locals.take("normalized_event");
        let viewer = locals.take("viewer");
        let now = locals.take("now");
        let reconciled = locals.take("reconciled");
        let row = if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:table_exists",
                    Args::new([conn.clone(), text("hosted_room_attachments")]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_attachments WHERE attachment_id=? AND room_id=?"), Val::tuple([attachment_id.clone(), room_id.clone()])])).await?, "fetchone", Args::default()).await?
        } else {
            Val::None
        };
        if row.is_none()
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("state")).await?]),
                )
                .await?,
                &text("committed"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("attachment is not committed for this room")]),
                )
                .await?,
            )
            .await);
        }
        if (!item(world, &row, &text("expires_at")).await?.is_none()) && (ordered(world, &call(world, "builtins:float", Args::new([item(world, &row, &text("expires_at")).await?])).await?, &now, std::cmp::Ordering::is_le).await?) && (world.is_true(&reconciled).await? || !(world.is_true(&call(world, "persistence.sqlite.gateway.hosted_room_attachments:_named_by_owner_event", Args::new([conn.clone(), row.clone()])).await?).await?)) {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment has expired")])).await?).await);
}
        if !normalized_event.is_none()
            && (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = item(world, &row, &text("event_id")).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &normalized_event,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("attachment is not owned by this room event")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_6 = item(world, &row, &text("viewer_access")).await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
            )
            .await?
        {
            if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='hosted_room_events'")])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment is not published in this room")])).await?).await);
}
            let owner = world.call(&world.call(&conn, "execute", Args::new([text("SELECT payload_json FROM hosted_room_events\n                   WHERE room_id=? AND event_id=? AND kind IN ('message.user', 'message.member')"), Val::tuple([room_id.clone(), call(world, "builtins:str", Args::new([{ let first_2 = item(world, &row, &text("event_id")).await?;
if world.is_true(&first_2).await? { first_2 } else { text("") } }])).await?])])).await?, "fetchone", Args::default()).await?;
            let manifest = {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple([
                        text("attachment_id"),
                        text("kind"),
                        text("name"),
                        text("size"),
                        text("mime"),
                    ]),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key = thing_5;
                    new_3.put(key.clone(), item(world, &row, &key).await?);
                }
                new_3.done()
            };
            let payload = if !owner.is_none() {
                call(
                    world,
                    "json:loads",
                    Args::new([item(world, &owner, &text("payload_json")).await?]),
                )
                .await?
            } else {
                Val::None
            };
            let published = if world
                .is_instance(
                    &payload,
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_room_attachments:Mapping")
                        .await?,
                )
                .await?
            {
                world
                    .call(&payload, "get", Args::new([text("attachments")]))
                    .await?
            } else {
                Val::None
            };
            if !(world
                .is_instance(&published, &world.name("builtins:list")?)
                .await?)
                || (!contains(world, &published, &manifest).await?)
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment is not published in this room")])).await?).await);
            }
        }
        let recipients = call(
            world,
            "json:loads",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("recipient_member_ids_json")).await?]),
            )
            .await?]),
        )
        .await?;
        if world.is_true(&viewer).await? {
            if !equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_7 = item(world, &row, &text("viewer_access")).await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment is unavailable to Group Chat viewers")])).await?).await);
            }
        } else if !contains(world, &recipients, &recipient_member_id).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("attachment is unavailable to this recipient")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_owner_event`
fn owner_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let event_id = locals.take("event_id");
        if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='hosted_room_events'")])).await?, "fetchone", Args::default()).await?.is_none() {
return Ok(Val::None);
}
        world.call(&world.call(&conn, "execute", Args::new([text("SELECT payload_json FROM hosted_room_events WHERE room_id=? AND event_id=?"), Val::tuple([room_id.clone(), event_id.clone()])])).await?, "fetchone", Args::default()).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:_named_by_owner_event`
fn named_by_owner_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = locals.take("row");
        let owner = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_owner_event",
            Args::new([
                conn.clone(),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("room_id")).await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = item(world, &row, &text("event_id")).await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            ]),
        )
        .await?;
        if owner.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut done_2 = block(async {
let payload = call(world, "json:loads", Args::new([call(world, "builtins:str", Args::new([item(world, &owner, &text("payload_json")).await?])).await?])).await?;
return Ok(Flow::Return(Val::Bool(contains(world, &set(world, { let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&payload, "get", Args::new([text("attachments"), list(vec![])])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let item_ = thing_5;
if !(world.is_instance(&item_, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:Mapping").await?).await?) { continue; }
all_3.push(call(world, "builtins:str", Args::new([{ let first_6 = world.call(&item_, "get", Args::new([text("attachment_id")])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("") } }])).await?);
}
all_3 }).await?, &call(world, "builtins:str", Args::new([item(world, &row, &text("attachment_id")).await?])).await?).await?)));
}).await;
        if let Err(error_7) = &done_2 {
            let error_7 = error_7.clone();
            if takes(
                world,
                &error_7,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:RecursionError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:retain_message_attachments`
fn retain_message_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let room_id = locals.take("room_id");
        let event_id = locals.take("event_id");
        let manifest = locals.take("manifest");
        let now = locals.take("now");
        let normalized = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:validate_manifest",
            Args::new([manifest.clone()]),
        )
        .await?;
        if !world.is_true(&normalized).await? {
            return Ok(Val::None);
        }
        if !equal(world, &normalized, &manifest).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentError",
                    Args::new([text("published attachment metadata must be canonical")]),
                )
                .await?,
            )
            .await);
        }
        if world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master WHERE type='table' AND name='hosted_room_attachments'")])).await?, "fetchone", Args::default()).await?.is_none() {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:EventAttachmentConflictError", Args::new([text("message attachments are not committed")])).await?).await);
}
        let mut each_1 = Each::of(world, &normalized).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM hosted_room_attachments WHERE attachment_id=?"),
                                Val::tuple([item(world, &entry, &text("attachment_id")).await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none()
                || (!equal(world, &item(world, &row, &text("room_id")).await?, &room_id).await?)
                || (!equal(
                    world,
                    &item(world, &row, &text("event_id")).await?,
                    &event_id,
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &row, &text("state")).await?,
                    &text("committed"),
                )
                .await?)
                || (!equal(
                    world,
                    &item(world, &row, &text("viewer_access")).await?,
                    &Val::Int(1),
                )
                .await?)
                || ((!item(world, &row, &text("expires_at")).await?.is_none())
                    && (ordered(
                        world,
                        &call(
                            world,
                            "builtins:float",
                            Args::new([item(world, &row, &text("expires_at")).await?]),
                        )
                        .await?,
                        &now,
                        std::cmp::Ordering::is_le,
                    )
                    .await?))
                || {
                    let mut found_3 = false;
                    let mut each_5 =
                        Each::of(world, &world.call(&entry, "items", Args::default()).await?)
                            .await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let key = part_7;
                        let value = part_8;
                        if !equal(world, &item(world, &row, &key).await?, &value).await? {
                            found_3 = true;
                            break 'search_4;
                        }
                    }
                    found_3
                }
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:EventAttachmentConflictError", Args::new([text("attachment commitment changed before event publication")])).await?).await);
            }
        }
        world.call(&conn, "executemany", Args::new([text("UPDATE hosted_room_attachments SET expires_at=NULL, updated_at=?\n           WHERE attachment_id=?"), list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &normalized).await?;
while let Some(thing_11) = each_10.next(world).await? {
let entry_2 = thing_11;
all_9.push(Val::tuple([now.clone(), item(world, &entry_2, &text("attachment_id")).await?]));
}
all_9 })])).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.__init__`
fn sqlite_hosted_room_attachment_repository_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let store = locals.take("store");
        world.set(&this, "_store", store.clone()).await?;
        world
            .set(
                &this,
                "_files",
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:HostedFiles",
                    Args::new([store.clone()]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._blob_root`
fn sqlite_hosted_room_attachment_repository_blob_root(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        op(
            world,
            Op::Div,
            &world
                .call(
                    &world.get(&this, "_files").await?,
                    "attachment_root",
                    Args::new([placement.clone()]),
                )
                .await?,
            &text("blobs"),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_root`
fn sqlite_hosted_room_attachment_repository_read_root(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.take("now");
        Ok(
            if world
                .is_true(&world.get(&this, "_store.read_only").await?)
                .await?
            {
                world
                    .call(&this, "_blob_root", Args::new([placement.clone()]))
                    .await?
            } else {
                world
                    .call(&this, "_open", Args::new([placement.clone(), now.clone()]))
                    .await?
            },
        )
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_rows`
fn sqlite_hosted_room_attachment_repository_read_rows(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let placement = locals.shared("placement");
        let fn_ = locals.shared("fn");
        if !(world
            .is_true(&world.get(&this.get(), "_store.read_only").await?)
            .await?)
        {
            return world
                .call(
                    &world.get(&this.get(), "_files").await?,
                    "_hosted_read",
                    Args::new([placement.get(), fn_.get()]),
                )
                .await;
        }
        let current = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_rows.<locals>._current", &[], sqlite_hosted_room_attachment_repository_read_rows_current, vec![Param { name: "conn", kind: "", default: None }], &[("fn", &fn_), ("placement", &placement), ("self", &this)]);
        world
            .call(
                &world.get(&this.get(), "_files").await?,
                "_hosted_read",
                Args::new([placement.get(), current.clone()]),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_rows.<locals>._current`
fn sqlite_hosted_room_attachment_repository_read_rows_current(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let fn_ = locals.shared("fn");
        let placement = locals.shared("placement");
        let this = locals.shared("self");
        if world
            .is_true(
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:table_exists",
                    Args::new([conn.clone(), text("hosted_room_attachments")]),
                )
                .await?,
            )
            .await?
            && !(ordered(
                world,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_attachments:_CURRENT_COLUMNS")
                    .await?,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:table_columns",
                    Args::new([conn.clone(), text("hosted_room_attachments")]),
                )
                .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:PermanentStoreError", Args::new([{ let mut shown_1 = String::new();
shown_1 += &shown(world, &world.call(&world.get(&this.get(), "_files").await?, "path", Args::new([placement.get()])).await?, ' ', "").await?;
shown_1.push_str(" is not set up for this version; a read-only store handle never migrates it");
Val::from(shown_1) }])).await?).await);
        }
        world
            .call(&fn_.get(), "__call__", Args::new([conn.clone()]))
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._open`
fn sqlite_hosted_room_attachment_repository_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.take("now");
        world
            .call(
                &world.get(&this, "_files").await?,
                "refuse_read_only",
                Args::default(),
            )
            .await?;
        let root = world
            .call(
                &world.get(&this, "_files").await?,
                "attachment_root",
                Args::new([placement.clone()]),
            )
            .await?;
        let blob_root = op(world, Op::Div, &root, &text("blobs")).await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:make_user_dir",
            Args::new([root.clone()])
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true))
                .with("mode", Val::Int(448)),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:make_user_dir",
            Args::new([blob_root.clone()])
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true))
                .with("mode", Val::Int(448)),
        )
        .await?;
        let mut each_1 = Each::of(world, &Val::tuple([root.clone(), blob_root.clone()])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            let mut done_3 = block(async {
                call(world, "os:chmod", Args::new([path.clone(), Val::Int(448)])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_3?;
        }
        let scope_5 = world
            .look_up("persistence.sqlite.gateway.hosted_room_attachments:_STARTED_LOCK")
            .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            if contains(
                world,
                &world
                    .look_up("persistence.sqlite.gateway.hosted_room_attachments:_STARTED")
                    .await?,
                &world
                    .call(
                        &this,
                        "_startup_key",
                        Args::new([placement.clone(), root.clone()]),
                    )
                    .await?,
            )
            .await?
            {
                return Ok(Flow::Return(blob_root.clone()));
            }
            world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([
                        placement.clone(),
                        world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_attachments:_initialize",
                            )
                            .await?,
                    ])
                    .with("immediate", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &this,
                    "_reconcile_room_events",
                    Args::new([placement.clone(), now.clone()]),
                )
                .await?;
            world
                .call(&this, "_prune", Args::new([placement.clone(), now.clone()]))
                .await?;
            world
                .call(
                    &world
                        .look_up("persistence.sqlite.gateway.hosted_room_attachments:_STARTED")
                        .await?,
                    "add",
                    Args::new([world
                        .call(
                            &this,
                            "_startup_key",
                            Args::new([placement.clone(), root.clone()]),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(blob_root.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._startup_key`
fn sqlite_hosted_room_attachment_repository_startup_key(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let root = locals.take("root");
        let db_path = world
            .call(
                &world.get(&this, "_files").await?,
                "path",
                Args::new([placement.clone()]),
            )
            .await?;
        let mut info = Val::None;
        let mut done_1 = block(async {
            info = world.call(&db_path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            call(
                world,
                "builtins:str",
                Args::new([world.call(&db_path, "resolve", Args::default()).await?]),
            )
            .await?,
            call(
                world,
                "builtins:str",
                Args::new([world.call(&root, "resolve", Args::default()).await?]),
            )
            .await?,
            world.get(&info, "st_dev").await?,
            world.get(&info, "st_ino").await?,
        ]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._reconcile_room_events`
fn sqlite_hosted_room_attachment_repository_reconcile_room_events(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.shared("now");
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._reconcile_room_events.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_reconcile_room_events_txn, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        world
            .call(
                &world.get(&this, "_files").await?,
                "_hosted_write",
                Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(true)),
            )
            .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._reconcile_room_events.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_reconcile_room_events_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        let mut changed = Val::Int(0);
        let has_events = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master\n                    WHERE type='table' AND name='hosted_room_events'")])).await?, "fetchone", Args::default()).await?;
        if has_events.is_none() {
            return Ok(Val::Int(0));
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT attachment.attachment_id, attachment.event_id,\n                          event.payload_json\n                     FROM hosted_room_attachments AS attachment\n                     JOIN hosted_room_events AS event\n                       ON event.room_id=attachment.room_id\n                      AND event.event_id=attachment.event_id\n                    WHERE attachment.state='committed'\n                      AND attachment.expires_at IS NOT NULL")])).await?, "fetchall", Args::default()).await?;
        let mut payload = Val::None;
        let mut ids = Val::None;
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            let mut done_3 = block(async {
payload = call(world, "json:loads", Args::new([call(world, "builtins:str", Args::new([item(world, &row, &text("payload_json")).await?])).await?])).await?;
ids = set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&payload, "get", Args::new([text("attachments"), list(vec![])])).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let item_ = thing_6;
if !(world.is_instance(&item_, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:Mapping").await?).await?) { continue; }
all_4.push(call(world, "builtins:str", Args::new([{ let first_7 = world.call(&item_, "get", Args::new([text("attachment_id")])).await?;
if world.is_true(&first_7).await? { first_7 } else { text("") } }])).await?);
}
all_4 }).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_8) = &done_3 {
                let error_8 = error_8.clone();
                if takes(
                    world,
                    &error_8,
                    &Val::tuple([
                        world.name("builtins:ValueError")?,
                        world.name("builtins:TypeError")?,
                        world.name("builtins:AttributeError")?,
                        world.name("builtins:RecursionError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if !contains(
                world,
                &ids,
                &call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &row, &text("attachment_id")).await?]),
                )
                .await?,
            )
            .await?
            {
                continue;
            }
            changed = change(world, Op::Add, &changed, &world.get(&world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_attachments\n                          SET expires_at=NULL, updated_at=?\n                        WHERE attachment_id=? AND state='committed'"), Val::tuple([now.get(), call(world, "builtins:str", Args::new([item(world, &row, &text("attachment_id")).await?])).await?])])).await?, "rowcount").await?).await?;
        }
        call(world, "builtins:int", Args::new([changed.clone()])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._prune`
fn sqlite_hosted_room_attachment_repository_prune(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.shared("now");
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._prune.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_prune_txn, vec![Param { name: "conn", kind: "", default: None }], &[("now", &now)]);
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let removed = part_1;
        let removed_blob_ids = part_2;
        let blob_root = world
            .call(&this, "_blob_root", Args::new([placement.clone()]))
            .await?;
        let mut each_3 = Each::of(world, &removed_blob_ids).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let blob_id = thing_4;
            world
                .call(
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_attachments:_blob_path",
                        Args::new([blob_root.clone(), blob_id.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
        }
        world
            .call(&this, "_sweep_orphans", Args::new([placement.clone()]))
            .await?;
        Ok(removed.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._prune.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_prune_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let now = locals.shared("now");
        let removed_blob_ids = list(vec![]);
        let mut removed = Val::Int(0);
        let has_rooms = world.call(&world.call(&conn, "execute", Args::new([text("SELECT 1 FROM sqlite_master\n                    WHERE type='table' AND name='hosted_rooms'")])).await?, "fetchone", Args::default()).await?;
        if !has_rooms.is_none() {
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_attachments\n                          SET state='disbanded',\n                              expires_at=(\n                                SELECT room.disbanded_at + ? FROM hosted_rooms AS room\n                                 WHERE room.room_id=hosted_room_attachments.room_id\n                              ),\n                              updated_at=?\n                        WHERE state='committed' AND EXISTS (\n                            SELECT 1 FROM hosted_rooms AS room\n                             WHERE room.room_id=hosted_room_attachments.room_id\n                               AND room.disbanded_at IS NOT NULL\n                        )"), Val::tuple([world.look_up("persistence.sqlite.gateway.hosted_room_attachments:DISBANDED_GRACE_SECONDS").await?, now.get()])])).await?;
        }
        let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT attachment_id, blob_id FROM hosted_room_attachments\n                    WHERE expires_at IS NOT NULL AND expires_at <= ?"), Val::tuple([now.get()])])).await?, "fetchall", Args::default()).await?;
        let released = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:Counter",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &rows).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row_2 = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row_2, &text("blob_id")).await?]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let row = thing_5;
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("DELETE FROM hosted_room_attachments WHERE attachment_id=?"),
                        Val::tuple([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("attachment_id")).await?]),
                        )
                        .await?]),
                    ]),
                )
                .await?;
            removed = change(world, Op::Add, &removed, &Val::Int(1)).await?;
        }
        let mut each_6 = Each::of(
            world,
            &world.call(&released, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let blob_id = part_8;
            let count = part_9;
            let blob = world.call(&world.call(&conn, "execute", Args::new([text("SELECT ref_count FROM hosted_room_attachment_blobs WHERE blob_id=?"), Val::tuple([blob_id.clone()])])).await?, "fetchone", Args::default()).await?;
            if blob.is_none() {
                continue;
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &blob, &text("ref_count")).await?]),
                )
                .await?,
                &count,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                world
                    .call(&removed_blob_ids, "append", Args::new([blob_id.clone()]))
                    .await?;
            } else {
                world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_attachment_blobs\n                              SET ref_count=ref_count-?\n                            WHERE blob_id=?"), Val::tuple([count.clone(), blob_id.clone()])])).await?;
            }
        }
        if world.is_true(&removed_blob_ids).await? {
            world
                .call(
                    &conn,
                    "executemany",
                    Args::new([
                        text("DELETE FROM hosted_room_attachment_blobs WHERE blob_id=?"),
                        list({
                            let mut all_10 = Vec::new();
                            let mut each_11 = Each::of(world, &removed_blob_ids).await?;
                            while let Some(thing_12) = each_11.next(world).await? {
                                let blob_id_2 = thing_12;
                                all_10.push(Val::tuple([blob_id_2.clone()]));
                            }
                            all_10
                        }),
                    ]),
                )
                .await?;
        }
        Ok(Val::tuple([removed.clone(), removed_blob_ids.clone()]))
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._sweep_orphans`
fn sqlite_hosted_room_attachment_repository_sweep_orphans(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let blob_root = Shared::of(
            world
                .call(&this, "_blob_root", Args::new([placement.clone()]))
                .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._sweep_orphans.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_sweep_orphans_txn, vec![Param { name: "conn", kind: "", default: None }], &[("blob_root", &blob_root)]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&this, "_files").await?,
                    "_hosted_write",
                    Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let path = thing_2;
            world
                .call(
                    &path,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._sweep_orphans.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_sweep_orphans_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let blob_root = locals.shared("blob_root");
        let mut candidates = Val::None;
        let mut done_1 = block(async {
            candidates = call(
                world,
                "builtins:tuple",
                Args::new([world
                    .call(&blob_root.get(), "iterdir", Args::default())
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let quarantined = list(vec![]);
        let live = set(world, {
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([text("SELECT blob_id FROM hosted_room_attachment_blobs")]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let row = thing_5;
                all_3.push(
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("blob_id")).await?]),
                    )
                    .await?,
                );
            }
            all_3
        })
        .await?;
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([candidates.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let index = part_8;
            let path = part_9;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&path, "name").await?,
                            "startswith",
                            Args::new([Val::tuple([text(".tmp-"), text(".prune-")])]),
                        )
                        .await?,
                )
                .await?
                || ((!world
                    .call(
                        &world
                            .look_up(
                                "persistence.sqlite.gateway.hosted_room_attachments:_BLOB_ID_RE",
                            )
                            .await?,
                        "fullmatch",
                        Args::new([world.get(&path, "name").await?]),
                    )
                    .await?
                    .is_none())
                    && (!contains(world, &live, &world.get(&path, "name").await?).await?)))
            {
                continue;
            }
            let quarantine = op(world, Op::Div, &blob_root.get(), &{
                let mut shown_10 = String::new();
                shown_10.push_str(".prune-");
                shown_10 += &shown(
                    world,
                    &call(world, "os:getpid", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str("-");
                shown_10 += &shown(
                    world,
                    &call(world, "threading:get_ident", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str("-");
                shown_10 += &shown(
                    world,
                    &call(world, "time:time_ns", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_10.push_str("-");
                shown_10 += &shown(world, &index, ' ', "").await?;
                Val::from(shown_10)
            })
            .await?;
            let mut done_11 = block(async {
                call(
                    world,
                    "os:replace",
                    Args::new([path.clone(), quarantine.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                    done_11 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_11? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            world
                .call(&quarantined, "append", Args::new([quarantine.clone()]))
                .await?;
        }
        Ok(quarantined.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.prepare`
fn sqlite_hosted_room_attachment_repository_prepare(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let now = locals.take("now");
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "_open",
                    Args::new([
                        placement.clone(),
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:clock",
                            Args::new([now.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.put`
fn sqlite_hosted_room_attachment_repository_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let upload_id = locals.shared("upload_id");
        let kind = locals.shared("kind");
        let name = locals.shared("name");
        let mime = locals.shared("mime");
        let data = locals.shared("data");
        let now = locals.shared("now");
        let digest = Shared::of(
            world
                .call(
                    &call(world, "hashlib:sha256", Args::new([data.get()])).await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
        );
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let blob_root = Shared::of(world.call(&this, "_open", Args::new([placement.clone(), now.get()])).await?);
world.call(&this, "_prune", Args::new([placement.clone(), now.get()])).await?;
let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.put.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_put_txn, vec![Param { name: "conn", kind: "", default: None }], &[("blob_root", &blob_root), ("data", &data), ("digest", &digest), ("kind", &kind), ("mime", &mime), ("name", &name), ("now", &now), ("room_id", &room_id), ("upload_id", &upload_id)]);
return Ok(Flow::Return(world.call(&world.get(&this, "_files").await?, "_hosted_write", Args::new([placement.clone(), txn.clone()]).with("immediate", Val::Bool(true))).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.put.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_put_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let blob_root = locals.shared("blob_root");
        let data = locals.shared("data");
        let digest = locals.shared("digest");
        let kind = locals.shared("kind");
        let mime = locals.shared("mime");
        let name = locals.shared("name");
        let now = locals.shared("now");
        let room_id = locals.shared("room_id");
        let upload_id = locals.shared("upload_id");
        let existing = world.call(&world.call(&conn, "execute", Args::new([text("SELECT * FROM hosted_room_attachments WHERE room_id=? AND upload_id=?"), Val::tuple([room_id.get(), upload_id.get()])])).await?, "fetchone", Args::default()).await?;
        if !existing.is_none() {
            if (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &existing, &text("kind")).await?]),
                )
                .await?,
                &kind.get(),
            )
            .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &existing, &text("name")).await?]),
                    )
                    .await?,
                    &name.get(),
                )
                .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &existing, &text("mime")).await?]),
                    )
                    .await?,
                    &mime.get(),
                )
                .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &existing, &text("size")).await?]),
                    )
                    .await?,
                    &call(world, "builtins:len", Args::new([data.get()])).await?,
                )
                .await?)
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &existing, &text("sha256")).await?]),
                    )
                    .await?,
                    &digest.get(),
                )
                .await?)
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentConflictError", Args::new([text("upload_id was already used for different attachment content")])).await?).await);
            }
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
                Args::new([blob_root.get()])
                    .with(
                        "blob_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &existing, &text("blob_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &existing, &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "sha256",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &existing, &text("sha256")).await?]),
                        )
                        .await?,
                    ),
            )
            .await?;
            return call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                Args::new([existing.clone()]).with("idempotent", Val::Bool(true)),
            )
            .await;
        }
        let room_totals = world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(SUM(size), 0) AS bytes, COUNT(*) AS count\n                         FROM hosted_room_attachments\n                        WHERE room_id=? AND state!='disbanded'"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        let uncommitted = world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(SUM(size), 0) AS bytes, COUNT(*) AS count\n                         FROM hosted_room_attachments\n                        WHERE room_id=? AND state='uploaded'"), Val::tuple([room_id.get()])])).await?, "fetchone", Args::default()).await?;
        if ordered(
            world,
            &op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:int",
                    Args::new([item(world, &room_totals, &text("bytes")).await?]),
                )
                .await?,
                &call(world, "builtins:len", Args::new([data.get()])).await?,
            )
            .await?,
            &world
                .look_up(
                    "persistence.sqlite.gateway.hosted_room_attachments:MAX_ROOM_ATTACHMENT_BYTES",
                )
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentQuotaError",
                    Args::new([text("room attachment quota exceeded")]),
                )
                .await?,
            )
            .await);
        }
        if ordered(
            world,
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &room_totals, &text("count")).await?]),
            )
            .await?,
            &world
                .look_up(
                    "persistence.sqlite.gateway.hosted_room_attachments:MAX_ROOM_ATTACHMENT_COUNT",
                )
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentQuotaError",
                    Args::new([text("room attachment count quota exceeded")]),
                )
                .await?,
            )
            .await);
        }
        let total_count = call(
            world,
            "builtins:int",
            Args::new([item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &conn,
                                "execute",
                                Args::new([text("SELECT COUNT(*) FROM hosted_room_attachments")]),
                            )
                            .await?,
                        "fetchone",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await?;
        if ordered(world, &total_count, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:MAX_GATEWAY_ATTACHMENT_COUNT").await?, std::cmp::Ordering::is_ge).await? {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentQuotaError", Args::new([text("gateway attachment count quota exceeded")])).await?).await);
}
        if (ordered(world, &op(world, Op::Add, &call(world, "builtins:int", Args::new([item(world, &uncommitted, &text("bytes")).await?])).await?, &call(world, "builtins:len", Args::new([data.get()])).await?).await?, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:MAX_ROOM_UNCOMMITTED_BYTES").await?, std::cmp::Ordering::is_gt).await?) || (ordered(world, &op(world, Op::Add, &call(world, "builtins:int", Args::new([item(world, &uncommitted, &text("count")).await?])).await?, &Val::Int(1)).await?, &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:MAX_ROOM_UNCOMMITTED_COUNT").await?, std::cmp::Ordering::is_gt).await?) {
return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentQuotaError", Args::new([text("room uncommitted upload quota exceeded")])).await?).await);
}
        let blob = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM hosted_room_attachment_blobs WHERE sha256=?"),
                            Val::tuple([digest.get()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        let mut blob_id = Val::None;
        if blob.is_none() {
            let physical = call(world, "builtins:int", Args::new([item(world, &world.call(&world.call(&conn, "execute", Args::new([text("SELECT COALESCE(SUM(size), 0) FROM hosted_room_attachment_blobs")])).await?, "fetchone", Args::default()).await?, &Val::Int(0)).await?])).await?;
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &physical,
                    &call(world, "builtins:len", Args::new([data.get()])).await?,
                )
                .await?,
                &world
                    .look_up(
                        "persistence.sqlite.gateway.hosted_room_attachments:MAX_GATEWAY_BLOB_BYTES",
                    )
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.sqlite.gateway.hosted_room_attachments:AttachmentQuotaError",
                        Args::new([text("gateway attachment quota exceeded")]),
                    )
                    .await?,
                )
                .await);
            }
            blob_id = {
                let mut shown_1 = String::new();
                shown_1.push_str("blob_");
                shown_1 += &shown(
                    world,
                    &call(world, "secrets:token_hex", Args::new([Val::Int(16)])).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            };
            let target = call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_blob_path",
                Args::new([blob_root.get(), blob_id.clone()]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_write_blob",
                Args::new([target.clone(), data.get()]),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_attachment_blobs\n                           (blob_id, sha256, size, ref_count, created_at)\n                           VALUES (?, ?, ?, 1, ?)"), Val::tuple([blob_id.clone(), digest.get(), call(world, "builtins:len", Args::new([data.get()])).await?, now.get()])])).await?;
        } else {
            blob_id = call(
                world,
                "builtins:str",
                Args::new([item(world, &blob, &text("blob_id")).await?]),
            )
            .await?;
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
                Args::new([blob_root.get()])
                    .with("blob_id", blob_id.clone())
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &blob, &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with("sha256", digest.get()),
            )
            .await?;
            world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_attachment_blobs SET ref_count=ref_count+1 WHERE blob_id=?"), Val::tuple([blob_id.clone()])])).await?;
        }
        let attachment_id = {
            let mut shown_2 = String::new();
            shown_2.push_str("att_");
            shown_2 += &shown(
                world,
                &call(world, "secrets:token_hex", Args::new([Val::Int(16)])).await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        };
        world.call(&conn, "execute", Args::new([text("INSERT INTO hosted_room_attachments\n                       (attachment_id, upload_id, room_id, event_id, kind, name, catalog_name, size,\n                        mime, sha256, blob_id, recipient_member_ids_json, state,\n                        created_at, updated_at, expires_at)\n                       VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, '[]', 'uploaded', ?, ?, ?)"), Val::tuple([attachment_id.clone(), upload_id.get(), room_id.get(), kind.get(), name.get(), call(world, "persistence.sqlite.gateway.hosted_room_attachments:fold_catalog_text", Args::new([name.get()])).await?, call(world, "builtins:len", Args::new([data.get()])).await?, mime.get(), digest.get(), blob_id.clone(), now.get(), now.get(), op(world, Op::Add, &now.get(), &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:UNCOMMITTED_TTL_SECONDS").await?).await?])])).await?;
        let row = world
            .call(
                &world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("SELECT * FROM hosted_room_attachments WHERE attachment_id=?"),
                            Val::tuple([attachment_id.clone()]),
                        ]),
                    )
                    .await?,
                "fetchone",
                Args::default(),
            )
            .await?;
        if row.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("stored attachment could not be reloaded")]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
            Args::new([row.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.commit_message_with_receipt`
fn sqlite_hosted_room_attachment_repository_commit_message_with_receipt(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let manifest = locals.take("manifest");
        let recipient_member_ids = locals.take("recipient_member_ids");
        let viewer_access = locals.shared("viewer_access");
        let retention_seconds = locals.take("retention_seconds");
        let hold_until_event = locals.take("hold_until_event");
        let now = locals.shared("now");
        let normalized = Shared::of(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &manifest).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                all_1.push(call(world, "builtins:dict", Args::new([entry.clone()])).await?);
            }
            all_1
        }));
        let recipients_json = Shared::of(
            call(
                world,
                "json:dumps",
                Args::new([call(
                    world,
                    "builtins:sorted",
                    Args::new([recipient_member_ids.clone()]),
                )
                .await?])
                .with("separators", Val::tuple([text(","), text(":")])),
            )
            .await?,
        );
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let expires_at = Shared::of(if world.is_true(&hold_until_event).await? {
            op(world, Op::Add, &now.get(), &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:UNCOMMITTED_TTL_SECONDS").await?).await?
        } else {
            if retention_seconds.is_none() {
                Val::None
            } else {
                op(
                    world,
                    Op::Add,
                    &now.get(),
                    &call(
                        world,
                        "builtins:float",
                        Args::new([retention_seconds.clone()]),
                    )
                    .await?,
                )
                .await?
            }
        });
        let blob_root = Shared::of(Val::None);
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.commit_message_with_receipt.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_commit_message_with_receipt_txn, vec![Param { name: "conn", kind: "", default: None }], &[("blob_root", &blob_root), ("event_id", &event_id), ("expires_at", &expires_at), ("normalized", &normalized), ("now", &now), ("recipients_json", &recipients_json), ("room_id", &room_id), ("viewer_access", &viewer_access)]);
        let scope_4 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            blob_root.set(
                world
                    .call(&this, "_open", Args::new([placement.clone(), now.get()]))
                    .await?,
            );
            return Ok(Flow::Return(Val::tuple([
                normalized.get(),
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ])));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.commit_message_with_receipt.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_commit_message_with_receipt_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let blob_root = locals.shared("blob_root");
        let event_id = locals.shared("event_id");
        let expires_at = locals.shared("expires_at");
        let normalized = locals.shared("normalized");
        let now = locals.shared("now");
        let recipients_json = locals.shared("recipients_json");
        let room_id = locals.shared("room_id");
        let viewer_access = locals.shared("viewer_access");
        let transitioned = list(vec![]);
        let mut entry = Val::None;
        let mut each_1 = Each::of(world, &normalized.get()).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            entry = thing_2;
            let row = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT * FROM hosted_room_attachments WHERE attachment_id=?"),
                                Val::tuple([item(world, &entry, &text("attachment_id")).await?]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if row.is_none()
                || (!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("room_id")).await?]),
                    )
                    .await?,
                    &room_id.get(),
                )
                .await?)
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment is not uploaded for this room")])).await?).await);
            }
            let durable = {
                let new_3 = NewDict::default();
                new_3.put(
                    text("attachment_id"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("attachment_id")).await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("kind"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("kind")).await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("name"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("name")).await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("size"),
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &row, &text("size")).await?]),
                    )
                    .await?,
                );
                new_3.put(
                    text("mime"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &row, &text("mime")).await?]),
                    )
                    .await?,
                );
                new_3.done()
            };
            if !equal(world, &durable, &entry).await? {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentConflictError", Args::new([text("attachment manifest metadata does not match the uploaded bytes")])).await?).await);
            }
            if (!item(world, &row, &text("expires_at")).await?.is_none())
                && (ordered(
                    world,
                    &call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &row, &text("expires_at")).await?]),
                    )
                    .await?,
                    &now.get(),
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment has expired")])).await?).await);
            }
            let state = call(
                world,
                "builtins:str",
                Args::new([item(world, &row, &text("state")).await?]),
            )
            .await?;
            if equal(world, &state, &text("disbanded")).await? {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError", Args::new([text("attachment belongs to a disbanded room")])).await?).await);
            }
            if (equal(world, &state, &text("committed")).await?)
                && ((!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 = item(world, &row, &text("event_id")).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    &event_id.get(),
                )
                .await?)
                    || (!equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([
                                item(world, &row, &text("recipient_member_ids_json")).await?
                            ]),
                        )
                        .await?,
                        &recipients_json.get(),
                    )
                    .await?)
                    || (!equal(
                        world,
                        &call(
                            world,
                            "builtins:bool",
                            Args::new([item(world, &row, &text("viewer_access")).await?]),
                        )
                        .await?,
                        &call(world, "builtins:bool", Args::new([viewer_access.get()])).await?,
                    )
                    .await?))
            {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentConflictError", Args::new([text("attachment is already owned by a different room event")])).await?).await);
            }
            if equal(world, &state, &text("uploaded")).await? {
                world
                    .call(
                        &transitioned,
                        "append",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &entry, &text("attachment_id")).await?]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
                Args::new([blob_root.get()])
                    .with(
                        "blob_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("blob_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "sha256",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("sha256")).await?]),
                        )
                        .await?,
                    ),
            )
            .await?;
        }
        let mut each_5 = Each::of(world, &normalized.get()).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            entry = thing_6;
            if !contains(
                world,
                &transitioned,
                &item(world, &entry, &text("attachment_id")).await?,
            )
            .await?
            {
                continue;
            }
            let updated = world.call(&conn, "execute", Args::new([text("UPDATE hosted_room_attachments\n                          SET event_id=?, recipient_member_ids_json=?, viewer_access=?, state='committed',\n                              updated_at=?, expires_at=?\n                        WHERE attachment_id=? AND state='uploaded'"), Val::tuple([event_id.get(), recipients_json.get(), if world.is_true(&viewer_access.get()).await? { Val::Int(1) } else { Val::Int(0) }, now.get(), expires_at.get(), item(world, &entry, &text("attachment_id")).await?])])).await?;
            if !equal(world, &world.get(&updated, "rowcount").await?, &Val::Int(1)).await? {
                return Err(raised(world, &call(world, "persistence.sqlite.gateway.hosted_room_attachments:AttachmentConflictError", Args::new([text("attachment changed during message commitment")])).await?).await);
            }
        }
        call(world, "builtins:tuple", Args::new([transitioned.clone()])).await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.abort_message_commit`
fn sqlite_hosted_room_attachment_repository_abort_message_commit(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let event_id = locals.shared("event_id");
        let attachment_ids = locals.shared("attachment_ids");
        let now = locals.shared("now");
        attachment_ids.set(call(world, "builtins:list", Args::new([attachment_ids.get()])).await?);
        if !world.is_true(&attachment_ids.get()).await? {
            return Ok(Val::Int(0));
        }
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let txn = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.abort_message_commit.<locals>._txn", &[], sqlite_hosted_room_attachment_repository_abort_message_commit_txn, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_ids", &attachment_ids), ("event_id", &event_id), ("now", &now), ("room_id", &room_id)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&this, "_open", Args::new([placement.clone(), now.get()]))
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_files").await?,
                        "_hosted_write",
                        Args::new([placement.clone(), txn.clone()])
                            .with("immediate", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.abort_message_commit.<locals>._txn`
fn sqlite_hosted_room_attachment_repository_abort_message_commit_txn(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_ids = locals.shared("attachment_ids");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let room_id = locals.shared("room_id");
        let mut ids = attachment_ids.get();
        let owner = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_owner_event",
            Args::new([conn.clone(), room_id.get(), event_id.get()]),
        )
        .await?;
        if !owner.is_none() {
            let published_ids = set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "json:loads",
                                Args::new([item(world, &owner, &text("payload_json")).await?]),
                            )
                            .await?,
                            "get",
                            Args::new([text("attachments"), list(vec![])]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let item_ = thing_3;
                    if !(world
                        .is_instance(
                            &item_,
                            &world
                                .look_up(
                                    "persistence.sqlite.gateway.hosted_room_attachments:Mapping",
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(&item_, "get", Args::new([text("attachment_id")]))
                            .await?,
                    );
                }
                all_1
            })
            .await?;
            ids = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &ids).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let value = thing_6;
                    if !(!contains(world, &published_ids, &value).await?) {
                        continue;
                    }
                    all_4.push(value.clone());
                }
                all_4
            });
        }
        if !world.is_true(&ids).await? {
            return Ok(Val::Int(0));
        }
        let placeholders = world
            .call(
                &text(","),
                "join",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &ids).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let _unused = thing_9;
                        all_7.push(text("?"));
                    }
                    all_7
                })]),
            )
            .await?;
        let changed = world.call(&conn, "execute", Args::new([{ let mut shown_10 = String::new();
shown_10.push_str("UPDATE hosted_room_attachments\n                        SET event_id=NULL, recipient_member_ids_json='[]', viewer_access=0,\n                            state='uploaded', updated_at=?, expires_at=?\n                      WHERE room_id=? AND event_id=? AND state='committed'\n                        AND attachment_id IN (");
shown_10 += &shown(world, &placeholders, ' ', "").await?;
shown_10.push_str(")");
Val::from(shown_10) }, Val::tuple({ let mut all_11 = Vec::new();
all_11.push(now.get());
all_11.push(op(world, Op::Add, &now.get(), &world.look_up("persistence.sqlite.gateway.hosted_room_attachments:UNCOMMITTED_TTL_SECONDS").await?).await?);
all_11.push(room_id.get());
all_11.push(event_id.get());
all_11.extend(world.items(&ids).await?);
all_11 })])).await?;
        call(
            world,
            "builtins:int",
            Args::new([world.get(&changed, "rowcount").await?]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read`
fn sqlite_hosted_room_attachment_repository_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let attachment_id = locals.shared("attachment_id");
        let recipient_member_id = locals.shared("recipient_member_id");
        let event_id = locals.shared("event_id");
        let viewer = locals.shared("viewer");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let read = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read.<locals>._read", &[], sqlite_hosted_room_attachment_repository_read_read, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_id", &attachment_id), ("event_id", &event_id), ("now", &now), ("recipient_member_id", &recipient_member_id), ("room_id", &room_id), ("self", &this), ("viewer", &viewer)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let blob_root = world
                .call(
                    &this.get(),
                    "_read_root",
                    Args::new([placement.clone(), now.get()]),
                )
                .await?;
            let row = world
                .call(
                    &this.get(),
                    "_read_rows",
                    Args::new([placement.clone(), read.clone()]),
                )
                .await?;
            let data = call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
                Args::new([blob_root.clone()])
                    .with(
                        "blob_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("blob_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "sha256",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("sha256")).await?]),
                        )
                        .await?,
                    ),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentData",
                    Args::new([
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                            Args::new([row.clone()]),
                        )
                        .await?,
                        data.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read.<locals>._read`
fn sqlite_hosted_room_attachment_repository_read_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.shared("attachment_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let recipient_member_id = locals.shared("recipient_member_id");
        let room_id = locals.shared("room_id");
        let this = locals.shared("self");
        let viewer = locals.shared("viewer");
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("attachment_id", attachment_id.get())
                .with("recipient_member_id", {
                    let first_1 = recipient_member_id.get();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                })
                .with("normalized_event", event_id.get())
                .with("viewer", viewer.get())
                .with("now", now.get())
                .with(
                    "reconciled",
                    Val::Bool(
                        !(world
                            .is_true(&world.get(&this.get(), "_store.read_only").await?)
                            .await?),
                    ),
                ),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.describe`
fn sqlite_hosted_room_attachment_repository_describe(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let attachment_id = locals.shared("attachment_id");
        let recipient_member_id = locals.shared("recipient_member_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let read = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.describe.<locals>._read", &[], sqlite_hosted_room_attachment_repository_describe_read, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_id", &attachment_id), ("event_id", &event_id), ("now", &now), ("recipient_member_id", &recipient_member_id), ("room_id", &room_id), ("self", &this)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this.get(),
                    "_read_root",
                    Args::new([placement.clone(), now.get()]),
                )
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &this.get(),
                        "_read_rows",
                        Args::new([placement.clone(), read.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.describe.<locals>._read`
fn sqlite_hosted_room_attachment_repository_describe_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.shared("attachment_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let recipient_member_id = locals.shared("recipient_member_id");
        let room_id = locals.shared("room_id");
        let this = locals.shared("self");
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("attachment_id", attachment_id.get())
                .with("recipient_member_id", recipient_member_id.get())
                .with("normalized_event", event_id.get())
                .with("viewer", Val::Bool(false))
                .with("now", now.get())
                .with(
                    "reconciled",
                    Val::Bool(
                        !(world
                            .is_true(&world.get(&this.get(), "_store.read_only").await?)
                            .await?),
                    ),
                ),
        )
        .await?;
        call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
            Args::new([row.clone()]),
        )
        .await
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_range`
fn sqlite_hosted_room_attachment_repository_read_range(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let attachment_id = locals.shared("attachment_id");
        let recipient_member_id = locals.shared("recipient_member_id");
        let event_id = locals.shared("event_id");
        let offset = locals.shared("offset");
        let length = locals.take("length");
        let now = locals.shared("now");
        now.set(
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                Args::new([now.get()]),
            )
            .await?,
        );
        let read = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_range.<locals>._read", &[], sqlite_hosted_room_attachment_repository_read_range_read, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_id", &attachment_id), ("event_id", &event_id), ("now", &now), ("offset", &offset), ("recipient_member_id", &recipient_member_id), ("room_id", &room_id), ("self", &this)]);
        let scope_1 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let blob_root = world
                .call(
                    &this.get(),
                    "_read_root",
                    Args::new([placement.clone(), now.get()]),
                )
                .await?;
            let row = world
                .call(
                    &this.get(),
                    "_read_rows",
                    Args::new([placement.clone(), read.clone()]),
                )
                .await?;
            let data = call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob_range",
                Args::new([blob_root.clone()])
                    .with(
                        "blob_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row, &text("blob_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row, &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with("offset", offset.get())
                    .with("length", length.clone()),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentData",
                    Args::new([
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                            Args::new([row.clone()]),
                        )
                        .await?,
                        data.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_range.<locals>._read`
fn sqlite_hosted_room_attachment_repository_read_range_read(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.shared("attachment_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let offset = locals.shared("offset");
        let recipient_member_id = locals.shared("recipient_member_id");
        let room_id = locals.shared("room_id");
        let this = locals.shared("self");
        let row = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
            Args::new([conn.clone()])
                .with("room_id", room_id.get())
                .with("attachment_id", attachment_id.get())
                .with("recipient_member_id", recipient_member_id.get())
                .with("normalized_event", event_id.get())
                .with("viewer", Val::Bool(false))
                .with("now", now.get())
                .with(
                    "reconciled",
                    Val::Bool(
                        !(world
                            .is_true(&world.get(&this.get(), "_store.read_only").await?)
                            .await?),
                    ),
                ),
        )
        .await?;
        if ordered(
            world,
            &offset.get(),
            &call(
                world,
                "builtins:int",
                Args::new([item(world, &row, &text("size")).await?]),
            )
            .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentError",
                    Args::new([text("attachment range starts past the end")]),
                )
                .await?,
            )
            .await);
        }
        Ok(row.clone())
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer`
fn sqlite_hosted_room_attachment_repository_read_viewer(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let placement = locals.take("placement");
        let room_id = locals.shared("room_id");
        let attachment_id = locals.shared("attachment_id");
        let event_id = locals.shared("event_id");
        let recipient_member_id = locals.take("recipient_member_id");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let authority_epoch = locals.shared("authority_epoch");
        let now = locals.shared("now");
        let recipient = Shared::of({
            let first_1 = recipient_member_id.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        });
        let reconciled = Shared::of(Val::Bool(
            !(world
                .is_true(&world.get(&this, "_store.read_only").await?)
                .await?),
        ));
        let first = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._first", &[], sqlite_hosted_room_attachment_repository_read_viewer_first, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_id", &attachment_id), ("authority_epoch", &authority_epoch), ("authority_gateway_id", &authority_gateway_id), ("event_id", &event_id), ("now", &now), ("recipient", &recipient), ("reconciled", &reconciled), ("room_id", &room_id)]);
        let row = Shared::of(Val::None);
        let second = world.closure("persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._second", &[], sqlite_hosted_room_attachment_repository_read_viewer_second, vec![Param { name: "conn", kind: "", default: None }], &[("attachment_id", &attachment_id), ("authority_epoch", &authority_epoch), ("authority_gateway_id", &authority_gateway_id), ("event_id", &event_id), ("now", &now), ("recipient", &recipient), ("reconciled", &reconciled), ("room_id", &room_id), ("row", &row)]);
        let scope_2 = call(
            world,
            "persistence.sqlite.gateway.hosted_room_attachments:translated",
            Args::default(),
        )
        .await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let blob_root = world
                .call(
                    &this,
                    "_read_root",
                    Args::new([
                        placement.clone(),
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:clock",
                            Args::new([now.get()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            row.set(
                world
                    .call(
                        &this,
                        "_read_rows",
                        Args::new([placement.clone(), first.clone()]),
                    )
                    .await?,
            );
            let data = call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
                Args::new([blob_root.clone()])
                    .with(
                        "blob_id",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row.get(), &text("blob_id")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "size",
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &row.get(), &text("size")).await?]),
                        )
                        .await?,
                    )
                    .with(
                        "sha256",
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &row.get(), &text("sha256")).await?]),
                        )
                        .await?,
                    ),
            )
            .await?;
            let current = world
                .call(
                    &this,
                    "_read_rows",
                    Args::new([placement.clone(), second.clone()]),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentData",
                    Args::new([
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                            Args::new([current.clone()]),
                        )
                        .await?,
                        data.clone(),
                    ]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._first`
fn sqlite_hosted_room_attachment_repository_read_viewer_first(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.shared("attachment_id");
        let authority_epoch = locals.shared("authority_epoch");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let recipient = locals.shared("recipient");
        let reconciled = locals.shared("reconciled");
        let room_id = locals.shared("room_id");
        world
            .call(&conn, "execute", Args::new([text("BEGIN")]))
            .await?;
        let done_1 = block(async {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_require_viewer_room",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with("authority_gateway_id", authority_gateway_id.get())
                    .with("authority_epoch", authority_epoch.get()),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
                    Args::new([conn.clone()])
                        .with("room_id", room_id.get())
                        .with("attachment_id", attachment_id.get())
                        .with("recipient_member_id", recipient.get())
                        .with("normalized_event", event_id.get())
                        .with("viewer", Val::Bool(true))
                        .with("reconciled", reconciled.get())
                        .with(
                            "now",
                            call(
                                world,
                                "persistence.sqlite.gateway.hosted_room_attachments:clock",
                                Args::new([now.get()]),
                            )
                            .await?,
                        ),
                )
                .await?,
            ));
        })
        .await;
        block(async {
            world.call(&conn, "rollback", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._second`
fn sqlite_hosted_room_attachment_repository_read_viewer_second(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let attachment_id = locals.shared("attachment_id");
        let authority_epoch = locals.shared("authority_epoch");
        let authority_gateway_id = locals.shared("authority_gateway_id");
        let event_id = locals.shared("event_id");
        let now = locals.shared("now");
        let recipient = locals.shared("recipient");
        let reconciled = locals.shared("reconciled");
        let room_id = locals.shared("room_id");
        let row = locals.shared("row");
        world
            .call(&conn, "execute", Args::new([text("BEGIN")]))
            .await?;
        let mut current = Val::None;
        let done_1 = block(async {
            call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_require_viewer_room",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with("authority_gateway_id", authority_gateway_id.get())
                    .with("authority_epoch", authority_epoch.get()),
            )
            .await?;
            current = call(
                world,
                "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
                Args::new([conn.clone()])
                    .with("room_id", room_id.get())
                    .with("attachment_id", attachment_id.get())
                    .with("recipient_member_id", recipient.get())
                    .with("normalized_event", event_id.get())
                    .with("viewer", Val::Bool(true))
                    .with("reconciled", reconciled.get())
                    .with(
                        "now",
                        call(
                            world,
                            "persistence.sqlite.gateway.hosted_room_attachments:clock",
                            Args::new([now.get()]),
                        )
                        .await?,
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world.call(&conn, "rollback", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        if (!equal(
            world,
            &item(world, &current, &text("blob_id")).await?,
            &item(world, &row.get(), &text("blob_id")).await?,
        )
        .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                    Args::new([current.clone()]),
                )
                .await?,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
                    Args::new([row.get()]),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.sqlite.gateway.hosted_room_attachments:AttachmentNotFoundError",
                    Args::new([text("attachment changed during viewer read")]),
                )
                .await?,
            )
            .await);
        }
        Ok(current.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_initialize",
        initialize
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_blob_path",
        blob_path
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_write_blob",
        write_blob
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_open_blob",
        open_blob
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_read_blob",
        read_blob
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_read_blob_range",
        read_blob_range
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_metadata",
        metadata
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_require_viewer_room",
        require_viewer_room
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_read_committed_row",
        read_committed_row
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_owner_event",
        owner_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:_named_by_owner_event",
        named_by_owner_event
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:retain_message_attachments",
        retain_message_attachments
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.__init__",
        sqlite_hosted_room_attachment_repository_init
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._blob_root",
        sqlite_hosted_room_attachment_repository_blob_root
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_root",
        sqlite_hosted_room_attachment_repository_read_root
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_rows",
        sqlite_hosted_room_attachment_repository_read_rows
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._read_rows.<locals>._current",
        sqlite_hosted_room_attachment_repository_read_rows_current
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._open",
        sqlite_hosted_room_attachment_repository_open
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._startup_key",
        sqlite_hosted_room_attachment_repository_startup_key
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._reconcile_room_events",
        sqlite_hosted_room_attachment_repository_reconcile_room_events
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._reconcile_room_events.<locals>._txn",
        sqlite_hosted_room_attachment_repository_reconcile_room_events_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._prune",
        sqlite_hosted_room_attachment_repository_prune
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._prune.<locals>._txn",
        sqlite_hosted_room_attachment_repository_prune_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._sweep_orphans",
        sqlite_hosted_room_attachment_repository_sweep_orphans
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository._sweep_orphans.<locals>._txn",
        sqlite_hosted_room_attachment_repository_sweep_orphans_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.prepare",
        sqlite_hosted_room_attachment_repository_prepare
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.put",
        sqlite_hosted_room_attachment_repository_put
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.put.<locals>._txn",
        sqlite_hosted_room_attachment_repository_put_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.commit_message_with_receipt",
        sqlite_hosted_room_attachment_repository_commit_message_with_receipt
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.commit_message_with_receipt.<locals>._txn",
        sqlite_hosted_room_attachment_repository_commit_message_with_receipt_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.abort_message_commit",
        sqlite_hosted_room_attachment_repository_abort_message_commit
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.abort_message_commit.<locals>._txn",
        sqlite_hosted_room_attachment_repository_abort_message_commit_txn
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read",
        sqlite_hosted_room_attachment_repository_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read.<locals>._read",
        sqlite_hosted_room_attachment_repository_read_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.describe",
        sqlite_hosted_room_attachment_repository_describe
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.describe.<locals>._read",
        sqlite_hosted_room_attachment_repository_describe_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_range",
        sqlite_hosted_room_attachment_repository_read_range
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_range.<locals>._read",
        sqlite_hosted_room_attachment_repository_read_range_read
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer",
        sqlite_hosted_room_attachment_repository_read_viewer
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._first",
        sqlite_hosted_room_attachment_repository_read_viewer_first
    ),
    code!(
        "persistence.sqlite.gateway.hosted_room_attachments:SQLiteHostedRoomAttachmentRepository.read_viewer.<locals>._second",
        sqlite_hosted_room_attachment_repository_read_viewer_second
    ),
];
