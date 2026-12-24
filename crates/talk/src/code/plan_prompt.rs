//! `agent.plan_prompt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.plan_prompt:build_plan_prompt`
fn build_plan_prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut task = locals.take("task");
        task = world
            .call(
                &{
                    let first_1 = task.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let task_block = if world.is_true(&task).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str("Task to plan:\n");
                shown_2 += &shown(world, &task, ' ', "").await?;
                shown_2.push_str("\n");
                Val::from(shown_2)
            }
        } else {
            text(
                "No explicit task was given with /plan — infer the task from the current conversation context (the thing we have been discussing or working toward). If the conversation does not imply a task, ask a brief clarifying question.\n",
            )
        };
        op(
            world,
            Op::Add,
            &op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("[/plan — plan mode]\n\n"),
                            &world.look_up("agent.plan_prompt:_PLAN_MODE_RULES").await?,
                        )
                        .await?,
                        &text("\n"),
                    )
                    .await?,
                    &task_block,
                )
                .await?,
                &text("\n"),
            )
            .await?,
            &world.look_up("agent.plan_prompt:_PLAN_CRAFT").await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.plan_prompt:build_plan_prompt",
    build_plan_prompt
)];
