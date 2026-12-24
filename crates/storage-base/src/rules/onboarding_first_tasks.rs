//! `session_rules.onboarding_first_tasks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rules.onboarding_first_tasks:_always`
fn always(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `session_rules.onboarding_first_tasks:_plugin`
fn plugin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.shared("name");
        Ok(world.closure(
            "session_rules.onboarding_first_tasks:_plugin.<locals>.<lambda>",
            &[],
            plugin_lambda,
            vec![
                Param {
                    name: "facts",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "picks",
                    kind: "",
                    default: None,
                },
            ],
            &[("name", &name)],
        ))
    })
}

/// `session_rules.onboarding_first_tasks:_plugin.<locals>.<lambda>`
fn plugin_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let picks = locals.take("picks");
        let name = locals.shared("name");
        Ok(Val::Bool(
            contains(
                world,
                &{
                    let first_1 = world
                        .call(&picks, "get", Args::new([text("installed")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::tuple([])
                    }
                },
                &name.get(),
            )
            .await?,
        ))
    })
}

/// `session_rules.onboarding_first_tasks:_connected`
fn connected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let picks = locals.take("picks");
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(&picks, "get", Args::new([text("connected")]))
                .await?]),
        )
        .await
    })
}

/// `session_rules.onboarding_first_tasks:_macos`
fn macos(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        Ok(Val::Bool(
            equal(world, &world.get(&facts, "os").await?, &text("macos")).await?,
        ))
    })
}

/// `session_rules.onboarding_first_tasks:<lambda>:61`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `session_rules.onboarding_first_tasks:<lambda>:252`
fn lambda_2(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `session_rules.onboarding_first_tasks:eligible_tasks`
fn eligible_tasks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let facts = locals.take("facts");
        let picks = locals.take("picks");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("session_rules.onboarding_first_tasks:FIRST_TASKS")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let task = thing_3;
                    if !((!equal(
                        world,
                        &world.get(&task, "id").await?,
                        &world
                            .look_up("session_rules.onboarding_first_tasks:FIXED_ID")
                            .await?,
                    )
                    .await?)
                        && world
                            .is_true(
                                &world
                                    .call(&task, "gate", Args::new([facts.clone(), picks.clone()]))
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_1.push(task.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `session_rules.onboarding_first_tasks:card_options`
fn card_options(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let chosen = locals.take("chosen");
        Ok(list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(world, &{
                                    let first_5 = chosen.clone();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let option = thing_4;
                                    all_2.push(
                                        call(world, "builtins:dict", Args::new([option.clone()]))
                                            .await?,
                                    );
                                }
                                all_2
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_1.push({
                let new_6 = NewDict::default();
                new_6.put(
                    text("id"),
                    world
                        .look_up("session_rules.onboarding_first_tasks:FIXED_ID")
                        .await?,
                );
                new_6.put(
                    text("label"),
                    world
                        .get(
                            &item(
                                world,
                                &world
                                    .look_up("session_rules.onboarding_first_tasks:TASK_BY_ID")
                                    .await?,
                                &world
                                    .look_up("session_rules.onboarding_first_tasks:FIXED_ID")
                                    .await?,
                            )
                            .await?,
                            "label",
                        )
                        .await?,
                );
                new_6.done()
            });
            all_1
        }))
    })
}

/// `session_rules.onboarding_first_tasks:_option_error`
fn option_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let option = locals.take("option");
        let eligible = locals.take("eligible");
        let seen = locals.take("seen");
        if !(world
            .is_instance(
                &option,
                &world
                    .look_up("session_rules.onboarding_first_tasks:Mapping")
                    .await?,
            )
            .await?)
            || !(world
                .is_instance(
                    &world.call(&option, "get", Args::new([text("id")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(text("each option is {\"id\": ..., \"label\": ...}"));
        }
        if equal(
            world,
            &item(world, &option, &text("id")).await?,
            &world
                .look_up("session_rules.onboarding_first_tasks:FIXED_ID")
                .await?,
        )
        .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("session_rules.onboarding_first_tasks:FIXED_ID")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" is added last by itself; do not pick it");
                Val::from(shown_1)
            });
        }
        if !contains(world, &eligible, &item(world, &option, &text("id")).await?).await? {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 +=
                    &shown(world, &item(world, &option, &text("id")).await?, 'r', "").await?;
                shown_2.push_str(" is not an eligible id");
                Val::from(shown_2)
            });
        }
        if contains(world, &seen, &item(world, &option, &text("id")).await?).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 +=
                    &shown(world, &item(world, &option, &text("id")).await?, 'r', "").await?;
                shown_3.push_str(" is picked twice");
                Val::from(shown_3)
            });
        }
        let label = world
            .call(&option, "get", Args::new([text("label")]))
            .await?;
        if !(world
            .is_instance(&label, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&label, "strip", Args::default()).await?)
                .await?)
        {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("the label for ");
                shown_4 +=
                    &shown(world, &item(world, &option, &text("id")).await?, ' ', "").await?;
                shown_4.push_str(" is empty");
                Val::from(shown_4)
            });
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([label.clone()])).await?,
            &world
                .look_up("session_rules.onboarding_first_tasks:MAX_LABEL")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("\"");
                shown_5 += &shown(world, &label, ' ', "").await?;
                shown_5.push_str("\" is ");
                shown_5 += &shown(
                    world,
                    &call(world, "builtins:len", Args::new([label.clone()])).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str(" characters; the limit is ");
                shown_5 += &shown(
                    world,
                    &world
                        .look_up("session_rules.onboarding_first_tasks:MAX_LABEL")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str(". Shorten it");
                Val::from(shown_5)
            });
        }
        Ok(Val::None)
    })
}

/// `session_rules.onboarding_first_tasks:pick_error`
fn pick_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let options = locals.take("options");
        let facts = locals.take("facts");
        let picks = locals.take("picks");
        let eligible = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "session_rules.onboarding_first_tasks:eligible_tasks",
                    Args::new([facts.clone(), picks.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let task = thing_3;
                all_1.push(world.get(&task, "id").await?);
            }
            all_1
        });
        let problems = list(vec![]);
        let mut problem = Val::None;
        if !(world
            .is_instance(&options, &world.name("builtins:list")?)
            .await?)
            || !world.is_true(&options).await?
        {
            world
                .call(
                    &problems,
                    "append",
                    Args::new([text("options is required")]),
                )
                .await?;
        } else if ordered(
            world,
            &call(world, "builtins:len", Args::new([options.clone()])).await?,
            &world
                .look_up("session_rules.onboarding_first_tasks:MAX_PICKS")
                .await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &problems,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("pick at most ");
                        shown_4 += &shown(
                            world,
                            &world
                                .look_up("session_rules.onboarding_first_tasks:MAX_PICKS")
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?;
        } else {
            let seen = call(world, "builtins:set", Args::default()).await?;
            let mut each_5 = Each::of(world, &options).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let option = thing_6;
                if world
                    .is_true(&{
                        problem = call(
                            world,
                            "session_rules.onboarding_first_tasks:_option_error",
                            Args::new([
                                option.clone(),
                                call(world, "builtins:set", Args::new([eligible.clone()])).await?,
                                seen.clone(),
                            ]),
                        )
                        .await?;
                        problem.clone()
                    })
                    .await?
                {
                    world
                        .call(&problems, "append", Args::new([problem.clone()]))
                        .await?;
                } else if world
                    .is_instance(
                        &option,
                        &world
                            .look_up("session_rules.onboarding_first_tasks:Mapping")
                            .await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &seen,
                            "add",
                            Args::new([item(world, &option, &text("id")).await?]),
                        )
                        .await?;
                }
            }
        }
        if !world.is_true(&problems).await? {
            return Ok(Val::None);
        }
        problem = world
            .call(&text("; "), "join", Args::new([problems.clone()]))
            .await?;
        Ok({
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &problem, ' ', "").await?;
            shown_7.push_str(". Call setup_beat(beat=\"build\", options=[{\"id\": ..., \"label\": ...}]) with up to ");
            shown_7 += &shown(
                world,
                &world
                    .look_up("session_rules.onboarding_first_tasks:MAX_PICKS")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(" of these ids: ");
            shown_7 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([eligible.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(".");
            Val::from(shown_7)
        })
    })
}

/// `session_rules.onboarding_first_tasks:task_skills`
fn task_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let option = locals.take("option");
        let resolve_skill = locals.take("resolve_skill");
        let names = list({
            let mut all_1 = Vec::new();
            all_1.extend(
                world
                    .items(
                        &world
                            .get(
                                &world
                                    .call(
                                        &world
                                            .look_up(
                                                "session_rules.onboarding_first_tasks:TASK_BY_ID",
                                            )
                                            .await?,
                                        "get",
                                        Args::new([
                                            option.clone(),
                                            world
                                                .look_up(
                                                    "session_rules.onboarding_first_tasks:OWN_TASK",
                                                )
                                                .await?,
                                        ]),
                                    )
                                    .await?,
                                "skills",
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1.push(
                world
                    .look_up("session_rules.onboarding_first_tasks:EVERY_TASK_SKILL")
                    .await?,
            );
            all_1
        });
        let kept = list(vec![]);
        let mut resolved = Val::None;
        let mut each_2 = Each::of(world, &names).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let entry = thing_3;
            let found = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world.call(&entry, "split", Args::new([text("|")])).await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let name = thing_6;
                    if !(world
                        .is_true(&{
                            resolved = world
                                .call(&resolve_skill, "__call__", Args::new([name.clone()]))
                                .await?;
                            resolved.clone()
                        })
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(resolved.clone());
                }
                all_4
            });
            if world.is_true(&found).await? {
                world
                    .call(
                        &kept,
                        "append",
                        Args::new([world
                            .call(&text(" or "), "join", Args::new([found.clone()]))
                            .await?]),
                    )
                    .await?;
            }
        }
        Ok(kept.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("session_rules.onboarding_first_tasks:_always", always),
    code!("session_rules.onboarding_first_tasks:_plugin", plugin),
    code!(
        "session_rules.onboarding_first_tasks:_plugin.<locals>.<lambda>:48",
        plugin_lambda
    ),
    code!("session_rules.onboarding_first_tasks:_connected", connected),
    code!("session_rules.onboarding_first_tasks:_macos", macos),
    code!("session_rules.onboarding_first_tasks:<lambda>:61", lambda),
    code!(
        "session_rules.onboarding_first_tasks:<lambda>:252",
        lambda_2
    ),
    code!(
        "session_rules.onboarding_first_tasks:eligible_tasks",
        eligible_tasks
    ),
    code!(
        "session_rules.onboarding_first_tasks:card_options",
        card_options
    ),
    code!(
        "session_rules.onboarding_first_tasks:_option_error",
        option_error
    ),
    code!(
        "session_rules.onboarding_first_tasks:pick_error",
        pick_error
    ),
    code!(
        "session_rules.onboarding_first_tasks:task_skills",
        task_skills
    ),
];
