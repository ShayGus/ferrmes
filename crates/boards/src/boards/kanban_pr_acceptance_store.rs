//! `hermes_cli.kanban_pr_acceptance_store` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_pr_acceptance_store:_snapshot`
fn snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let row = world.call(&world.call(&conn, "execute", Args::new([text("SELECT current_run_id, status, completion_contract FROM tasks WHERE id=?"), Val::tuple([task_id.clone()])])).await?, "fetchone", Args::default()).await?;
        Ok(if world.is_true(&row).await? {
            call(world, "builtins:tuple", Args::new([row.clone()])).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.kanban_pr_acceptance_store:prepare_acceptance`
fn prepare_acceptance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let expected_run_id = locals.take("expected_run_id");
        let metadata = locals.take("metadata");
        let mut snapshot = call(
            world,
            "hermes_cli.kanban_pr_acceptance_store:_snapshot",
            Args::new([conn.clone(), task_id.clone()]),
        )
        .await?;
        if snapshot.is_none() {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3] = unpack(world, &snapshot).await?;
        let run_id = part_1;
        let status = part_2;
        let mut contract = part_3;
        if !world.is_true(&contract).await?
            || (equal(world, &contract, &text("local-only")).await?)
        {
            return Ok(Val::None);
        }
        if (!contains(
            world,
            &set(
                world,
                vec![
                    text("running"),
                    text("ready"),
                    text("blocked"),
                    text("review"),
                ],
            )
            .await?,
            &status,
        )
        .await?)
            || (!expected_run_id.is_none() && (!equal(world, &run_id, &expected_run_id).await?))
        {
            return Ok(Val::Bool(false));
        }
        let published_pr = if world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&metadata, "get", Args::new([text("published_pr")]))
                .await?
        } else {
            Val::None
        };
        let match_ = if world
            .is_instance(&published_pr, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.kanban_pr_acceptance_store:_PR")
                        .await?,
                    "fullmatch",
                    Args::new([published_pr.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if world.is_true(&match_).await?
            && (equal(world, &contract, &item(world, &match_, &Val::Int(1)).await?).await?)
        {
            let scope_4 = call(
                world,
                "hermes_cli.kanban_pr_acceptance_store:write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                if !equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_pr_acceptance_store:_snapshot",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
                    &snapshot,
                )
                .await?
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                world
                    .call(
                        &conn,
                        "execute",
                        Args::new([
                            text("UPDATE tasks SET completion_contract=? WHERE id=?"),
                            Val::tuple([published_pr.clone(), task_id.clone()]),
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            snapshot = Val::tuple([run_id.clone(), status.clone(), published_pr.clone()]);
            contract = published_pr.clone();
        }
        let assignee = item(
            world,
            &world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT assignee FROM tasks WHERE id=?"),
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?,
            &text("assignee"),
        )
        .await?;
        Ok(Val::tuple([
            snapshot.clone(),
            call(
                world,
                "hermes_cli.kanban_pr_acceptance_store:collect_acceptance",
                Args::new([contract.clone(), published_pr.clone()])
                    .with("assignee", assignee.clone()),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_pr_acceptance_store:record_acceptance`
fn record_acceptance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let acceptance = locals.take("acceptance");
        let append_event = world.look_up("hermes_cli.kanban_db:_append_event").await?;
        let [part_1, part_2] = unpack(world, &acceptance).await?;
        let snapshot = part_1;
        let receipt = part_2;
        if !equal(
            world,
            &call(
                world,
                "hermes_cli.kanban_pr_acceptance_store:_snapshot",
                Args::new([conn.clone(), task_id.clone()]),
            )
            .await?,
            &snapshot,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &append_event,
                "__call__",
                Args::new([
                    conn.clone(),
                    task_id.clone(),
                    text("pr_acceptance"),
                    receipt.clone(),
                ])
                .with("run_id", item(world, &snapshot, &Val::Int(0)).await?),
            )
            .await?;
        if !(world
            .is_true(&item(world, &receipt, &text("ok")).await?)
            .await?)
        {
            let detail = {
                let mut shown_3 = String::new();
                shown_3.push_str("PR acceptance ");
                shown_3 += &shown(
                    world,
                    &item(world, &receipt, &text("classification")).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(": ");
                shown_3 += &shown(
                    world,
                    &world
                        .call(&receipt, "get", Args::new([text("detail"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str(" ");
                shown_3 += &shown(
                    world,
                    &item(world, &receipt, &text("recovery")).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            };
            world
                .call(
                    &conn,
                    "execute",
                    Args::new([
                        text("UPDATE tasks SET last_failure_error=? WHERE id=?"),
                        Val::tuple([detail.clone(), task_id.clone()]),
                    ]),
                )
                .await?;
        }
        item(world, &receipt, &text("ok")).await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_pr_acceptance_store:_snapshot", snapshot),
    code!(
        "hermes_cli.kanban_pr_acceptance_store:prepare_acceptance",
        prepare_acceptance
    ),
    code!(
        "hermes_cli.kanban_pr_acceptance_store:record_acceptance",
        record_acceptance
    ),
];
