//! `hermes_cli.kanban_db_default_assignee` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_default_assignee:apply_default_assignee`
fn apply_default_assignee(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let assignee = locals.take("assignee");
        let dry_run = locals.take("dry_run");
        if world.is_true(&dry_run).await? {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
let scope_2 = world.call(&world.look_up("hermes_cli.kanban_db_default_assignee:_kb").await?, "write_txn", Args::new([conn.clone()])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
let updated = world.call(&conn, "execute", Args::new([text("UPDATE tasks SET assignee = ? WHERE id = ? AND (assignee IS NULL OR assignee = '')"), Val::tuple([assignee.clone(), task_id.clone()])])).await?;
if !equal(world, &world.get(&updated, "rowcount").await?, &Val::Int(1)).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&world.look_up("hermes_cli.kanban_db_default_assignee:_kb").await?, "_append_event", Args::new([conn.clone(), task_id.clone(), text("assigned"), { let new_4 = NewDict::default();
new_4.put(text("assignee"), assignee.clone());
new_4.put(text("source"), text("kanban.default_assignee"));
new_4.done() }])).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.kanban_db_default_assignee:_log").await?, "debug", Args::new([text("kanban dispatch: failed to apply default_assignee=%r to task %s"), assignee.clone(), task_id.clone()]).with("exc_info", error_5.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_db_default_assignee:fill_default_assignee`
fn fill_default_assignee(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let default_assignee = locals.take("default_assignee");
        let result = locals.take("result");
        let dry_run = locals.take("dry_run");
        if !world.is_true(&default_assignee).await? {
            world
                .call(
                    &world.get(&result, "skipped_unassigned").await?,
                    "append",
                    Args::new([task_id.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.kanban_db_default_assignee:apply_default_assignee",
                    Args::new([conn.clone(), task_id.clone(), default_assignee.clone()])
                        .with("dry_run", dry_run.clone()),
                )
                .await?,
            )
            .await?)
        {
            let current = world
                .call(
                    &world
                        .call(
                            &conn,
                            "execute",
                            Args::new([
                                text("SELECT assignee FROM tasks WHERE id = ?"),
                                Val::tuple([task_id.clone()]),
                            ]),
                        )
                        .await?,
                    "fetchone",
                    Args::default(),
                )
                .await?;
            if current.is_none()
                || !(world
                    .is_true(&item(world, &current, &text("assignee")).await?)
                    .await?)
            {
                world
                    .call(
                        &world.get(&result, "skipped_unassigned").await?,
                        "append",
                        Args::new([task_id.clone()]),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        world
            .call(
                &world.get(&result, "auto_assigned_default").await?,
                "append",
                Args::new([task_id.clone()]),
            )
            .await?;
        Ok(default_assignee.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_db_default_assignee:apply_default_assignee",
        apply_default_assignee
    ),
    code!(
        "hermes_cli.kanban_db_default_assignee:fill_default_assignee",
        fill_default_assignee
    ),
];
