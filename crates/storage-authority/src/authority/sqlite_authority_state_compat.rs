//! `persistence.sqlite.authority.state_compat` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite.authority.state_compat:running_release`
fn running_release(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let digest = item(world, &world.call(&call(world, "hashlib:sha256", Args::new([world.call(&world.call(&text(","), "join", Args::new([call(world, "builtins:sorted", Args::new([world.look_up("persistence.sqlite.authority.state_compat:STATE_FEATURES").await?])).await?])).await?, "encode", Args::default()).await?])).await?, "hexdigest", Args::default()).await?, &slice(world, Val::None, Val::Int(8), Val::None).await?).await?;
        call(
            world,
            "persistence.sqlite.authority.state_compat:StateRelease",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("state-");
                    shown_1 += &shown(
                        world,
                        &world
                            .look_up("persistence.sqlite.authority.state_compat:SCHEMA_VERSION")
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("+");
                    shown_1 += &shown(world, &digest, ' ', "").await?;
                    Val::from(shown_1)
                },
                world
                    .look_up("persistence.sqlite.authority.state_compat:SCHEMA_VERSION")
                    .await?,
                world
                    .look_up("persistence.sqlite.authority.state_compat:STATE_FEATURES")
                    .await?,
            ]),
        )
        .await
    })
}

/// `persistence.sqlite.authority.state_compat:_writer_stamp`
fn writer_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT CAST(COALESCE(value, '') AS BLOB), typeof(value), encoding FROM state_meta, pragma_encoding WHERE key = ?"), Val::tuple([world.look_up("persistence.sqlite.authority.state_compat:WRITER_KEY").await?])])).await?, "fetchone", Args::default()).await?;
        if row.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2, part_3] = unpack(world, &row).await?;
        let raw = part_1;
        let kind = part_2;
        let encoding = part_3;
        if !equal(world, &kind, &text("text")).await? {
            return Ok(raw.clone());
        }
        let mut done_4 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&raw, "decode", Args::new([encoding.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:UnicodeDecodeError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite.authority.state_compat:activate_for_running_build`
fn activate_for_running_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let target = call(
            world,
            "persistence.sqlite.authority.state_compat:running_release",
            Args::default(),
        )
        .await?;
        let markers = world
            .call(
                &conn,
                "execute",
                Args::new([
                    text("SELECT key FROM state_meta WHERE key >= ? AND key < ?"),
                    call(
                        world,
                        "persistence.sqlite.authority.state_compat:prefix_range",
                        Args::new([world
                            .look_up(
                                "persistence.sqlite.authority.state_compat:FEATURE_MARKER_PREFIX",
                            )
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let declared = call(
            world,
            "persistence.sqlite.authority.state_compat:declared_features",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &markers).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4] = unpack(world, &thing_3).await?;
                    let key = part_4;
                    all_1.push(key.clone());
                }
                all_1
            })]),
        )
        .await?;
        let schema = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([text("SELECT MAX(version) FROM schema_version")]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &Val::Int(0),
        )
        .await?;
        let source = call(
            world,
            "persistence.sqlite.authority.state_compat:parse_writer_record",
            Args::new([call(
                world,
                "persistence.sqlite.authority.state_compat:_writer_stamp",
                Args::new([conn.clone()]),
            )
            .await?])
            .with("schema_version", schema.clone()),
        )
        .await?;
        let verdict = call(
            world,
            "persistence.sqlite.authority.state_compat:require_compatible",
            Args::new([call(
                world,
                "persistence.sqlite.authority.state_compat:assess_state_compatibility",
                Args::new([declared.clone()])
                    .with("source", source.clone())
                    .with("target", target.clone()),
            )
            .await?]),
        )
        .await?;
        world.call(&conn, "execute", Args::new([text("INSERT INTO state_meta(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value WHERE state_meta.value IS NOT excluded.value"), Val::tuple([world.look_up("persistence.sqlite.authority.state_compat:WRITER_KEY").await?, call(world, "persistence.sqlite.authority.state_compat:canonical_json", Args::new([world.call(&target, "to_record", Args::default()).await?])).await?])])).await?;
        Ok(verdict.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite.authority.state_compat:running_release",
        running_release
    ),
    code!(
        "persistence.sqlite.authority.state_compat:_writer_stamp",
        writer_stamp
    ),
    code!(
        "persistence.sqlite.authority.state_compat:activate_for_running_build",
        activate_for_running_build
    ),
];
