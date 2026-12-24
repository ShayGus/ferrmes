//! `hermes_cli.kanban_pr_acceptance` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_pr_acceptance:validate_contract`
fn validate_contract(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() || (equal(world, &value, &text("local-only")).await?) {
            return Ok(text("local-only"));
        }
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_pr_acceptance:_REPO")
                                .await?,
                            "fullmatch",
                            Args::new([value.clone()]),
                        )
                        .await?,
                )
                .await?
                || world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("hermes_cli.kanban_pr_acceptance:_PR").await?,
                                "fullmatch",
                                Args::new([value.clone()]),
                            )
                            .await?,
                    )
                    .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("completion_contract must be local-only, OWNER/REPO, or an exact GitHub PR URL")])).await?).await);
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.kanban_pr_acceptance:_api`
fn api(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.take("endpoint");
        let query = locals.take("query");
        let paginate = locals.take("paginate");
        let profile_home = locals.take("profile_home");
        let mut command = list(vec![
            text("gh"),
            text("api"),
            endpoint.clone(),
            text("--hostname"),
            text("github.com"),
        ]);
        if !query.is_none() {
            command = change(
                world,
                Op::Add,
                &command,
                &list(vec![
                    text("-f"),
                    op(world, Op::Add, &text("query="), &query).await?,
                ]),
            )
            .await?;
        }
        if world.is_true(&paginate).await? {
            command = change(
                world,
                Op::Add,
                &command,
                &list(vec![text("--paginate"), text("--slurp")]),
            )
            .await?;
        }
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = call(
                world,
                "subprocess:run",
                Args::new([command.clone()])
                    .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                    .with("capture_output", Val::Bool(true))
                    .with("text", Val::Bool(true))
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("timeout", Val::Int(30))
                    .with("check", Val::Bool(true))
                    .with(
                        "env",
                        call(
                            world,
                            "hermes_cli.kanban_pr_acceptance:_gh_env",
                            Args::new([profile_home.clone()]),
                        )
                        .await?,
                    ),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world.look_up("subprocess:CalledProcessError").await?,
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let denied = call(
                        world,
                        "re:search",
                        Args::new([text("HTTP (40[134])"), {
                            let first_3 = world.get(&exc, "stderr").await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
                    if world.is_true(&denied).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_pr_acceptance:_GateAuthError",
                                Args::new([{
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("HTTP ");
                                    shown_4 += &shown(
                                        world,
                                        &item(world, &denied, &Val::Int(1)).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_4.push_str(" on ");
                                    shown_4 += &shown(
                                        world,
                                        &item(
                                            world,
                                            &world
                                                .call(&endpoint, "split", Args::new([text("?")]))
                                                .await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_4)
                                }]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    if equal(world, &world.get(&exc, "returncode").await?, &Val::Int(4)).await? {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_pr_acceptance:_GateAuthError",
                                Args::new([{
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("gh has no login for ");
                                    shown_5 += &shown(
                                        world,
                                        &item(
                                            world,
                                            &world
                                                .call(&endpoint, "split", Args::new([text("?")]))
                                                .await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_5)
                                }]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    }
                    return Err(error_2.clone());
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let value = call(
            world,
            "json:loads",
            Args::new([world.get(&result, "stdout").await?]),
        )
        .await?;
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&value, "get", Args::new([text("errors")]))
                        .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("GitHub returned incomplete GraphQL evidence")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `hermes_cli.kanban_pr_acceptance:_gh_env`
fn gh_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        if !world.is_true(&profile_home).await? {
            return Ok(Val::None);
        }
        let build_profile_secret_scope = world
            .look_up("agent.secret_scope:build_profile_secret_scope")
            .await?;
        let is_routed_home = world
            .look_up("terminal_backends.local:_is_routed_home")
            .await?;
        let hermes_subprocess_env = world
            .look_up("terminal_backends.local:hermes_subprocess_env")
            .await?;
        let served_profile_child_env = world
            .look_up("terminal_backends.local:served_profile_child_env")
            .await?;
        let base = world
            .call(
                &hermes_subprocess_env,
                "__call__",
                Args::default().with("inherit_credentials", Val::Bool(false)),
            )
            .await?;
        let routed = world
            .call(
                &is_routed_home,
                "__call__",
                Args::new([profile_home.clone()]),
            )
            .await?;
        if world.is_true(&routed).await? {
            let mut each_1 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.kanban_pr_acceptance:_GH_LOGIN_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                world
                    .call(&base, "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        let env = world
            .call(
                &served_profile_child_env,
                "__call__",
                Args::default()
                    .with("base", base.clone())
                    .with("target_home", profile_home.clone())
                    .with("inherit_credentials", Val::Bool(false)),
            )
            .await?;
        let scope = world
            .call(
                &build_profile_secret_scope,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.kanban_pr_acceptance:Path",
                    Args::new([profile_home.clone()]),
                )
                .await?]),
            )
            .await?;
        world
            .call(
                &env,
                "update",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_pr_acceptance:_GH_GITHUB_LOGIN_KEYS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let key_2 = thing_5;
                        if !(world
                            .is_true(
                                &world
                                    .call(&scope, "get", Args::new([key_2.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_3.push(Val::tuple([
                            key_2.clone(),
                            item(world, &scope, &key_2).await?,
                        ]));
                    }
                    all_3
                })]),
            )
            .await?;
        world
            .call(
                &env,
                "update",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.kanban_pr_acceptance:_GH_TRANSPORT_KEYS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let key_2 = thing_8;
                        if !(contains(world, &scope, &key_2).await?) {
                            continue;
                        }
                        all_6.push(Val::tuple([
                            key_2.clone(),
                            item(world, &scope, &key_2).await?,
                        ]));
                    }
                    all_6
                })]),
            )
            .await?;
        if world.is_true(&routed).await?
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::And,
                        &world.call(&env, "keys", Args::default()).await?,
                        &call(
                            world,
                            "builtins:set",
                            Args::new([world
                                .look_up("hermes_cli.kanban_pr_acceptance:_GH_GITHUB_LOGIN_KEYS")
                                .await?]),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?)
        {
            put_item(
                world,
                &env,
                &text("GH_CONFIG_DIR"),
                call(
                    world,
                    "builtins:str",
                    Args::new([op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.kanban_pr_acceptance:Path",
                            Args::new([profile_home.clone()]),
                        )
                        .await?,
                        &text("gh"),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok(env.clone())
    })
}

/// `hermes_cli.kanban_pr_acceptance:_assignee_profile_home`
fn assignee_profile_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assignee = locals.take("assignee");
        if !world.is_true(&assignee).await? {
            return Ok(Val::None);
        }
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let resolve_profile_env = world
            .look_up("hermes_cli.profiles:resolve_profile_env")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &resolve_profile_env,
                        "__call__",
                        Args::new([world
                            .call(
                                &normalize_profile_name,
                                "__call__",
                                Args::new([assignee.clone()]),
                            )
                            .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_pr_acceptance:_GateAuthError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("assignee profile ");
                                shown_3 += &shown(world, &assignee, 'r', "").await?;
                                shown_3.push_str(" cannot be resolved");
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &Val::None,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_pr_acceptance:collect_acceptance`
fn collect_acceptance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let contract = locals.take("contract");
        let published_pr = locals.take("published_pr");
        let assignee = locals.take("assignee");
        let receipt = {
            let new_1 = NewDict::default();
            new_1.put(text("ok"), Val::Bool(false));
            new_1.put(text("classification"), text("missing"));
            new_1.put(text("head_sha"), Val::None);
            new_1.put(text("pr_url"), published_pr.clone());
            new_1.put(text("checks"), list(vec![]));
            new_1.put(text("recovery"), text("Fix required failures, rerun infrastructure checks or wait, then retry completion. Use kanban_block if human input is needed; receipts remain on the task event log."));
            new_1.done()
        };
        let mut done_2 = block(async {
let profile_home = call(world, "hermes_cli.kanban_pr_acceptance:_assignee_profile_home", Args::new([assignee.clone()])).await?;
let declared = world.call(&world.look_up("hermes_cli.kanban_pr_acceptance:_PR").await?, "fullmatch", Args::new([contract.clone()])).await?;
let url = if world.is_true(&declared).await? { contract.clone() } else { published_pr.clone() };
let match_ = world.call(&world.look_up("hermes_cli.kanban_pr_acceptance:_PR").await?, "fullmatch", Args::new([{ let first_3 = url.clone();
if world.is_true(&first_3).await? { first_3 } else { text("") } }])).await?;
if !world.is_true(&match_).await? || (!world.is_true(&declared).await? && (!equal(world, &item(world, &match_, &Val::Int(1)).await?, &contract).await?)) || (world.is_true(&declared).await? && world.is_true(&published_pr).await? && (!equal(world, &published_pr, &contract).await?)) {
put_item(world, &receipt, &text("detail"), text("Supply metadata.published_pr matching the persisted completion contract.")).await?;
return Ok(Flow::Return(receipt.clone()));
}
let [part_4, part_5] = unpack(world, &Val::tuple([item(world, &match_, &Val::Int(1)).await?, call(world, "builtins:int", Args::new([item(world, &match_, &Val::Int(2)).await?])).await?])).await?;
let repo = part_4;
let number = part_5;
put_item(world, &receipt, &text("pr_url"), url.clone()).await?;
let [part_6, part_7] = unpack(world, &world.call(&repo, "split", Args::new([text("/")])).await?).await?;
let owner = part_6;
let name = part_7;
let query = { let mut shown_8 = String::new();
shown_8.push_str("{repository(owner:");
shown_8 += &shown(world, &call(world, "json:dumps", Args::new([owner.clone()])).await?, ' ', "").await?;
shown_8.push_str(",name:");
shown_8 += &shown(world, &call(world, "json:dumps", Args::new([name.clone()])).await?, ' ', "").await?;
shown_8.push_str("){pullRequest(number:");
shown_8 += &shown(world, &number, ' ', "d").await?;
shown_8.push_str("){headRefOid baseRefName state\n            baseRef{branchProtectionRule{requiredStatusChecks{context app{databaseId}}}}}}}");
Val::from(shown_8) };
let repository = item(world, &item(world, &call(world, "hermes_cli.kanban_pr_acceptance:_api", Args::new([text("graphql")]).with("query", query.clone()).with("profile_home", profile_home.clone())).await?, &text("data")).await?, &text("repository")).await?;
if repository.is_none() {
return Err(raised(world, &call(world, "hermes_cli.kanban_pr_acceptance:_GateAuthError", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("HTTP 404 on graphql ");
shown_9 += &shown(world, &repo, ' ', "").await?;
Val::from(shown_9) }])).await?).await);
}
let pr = item(world, &repository, &text("pullRequest")).await?;
let [part_10, part_11] = unpack(world, &Val::tuple([item(world, &pr, &text("headRefOid")).await?, item(world, &pr, &text("baseRefName")).await?])).await?;
let sha = part_10;
let branch = part_11;
put_item(world, &receipt, &text("head_sha"), sha.clone()).await?;
if !(world.is_true(&call(world, "re:fullmatch", Args::new([text("[0-9a-f]{40}"), sha.clone()])).await?).await?) || (!contains(world, &set(world, vec![text("OPEN"), text("MERGED")]).await?, &item(world, &pr, &text("state")).await?).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("PR is closed or current head is unavailable")])).await?).await);
}
let protection = { let first_12 = world.call(&{ let first_13 = world.call(&pr, "get", Args::new([text("baseRef")])).await?;
if world.is_true(&first_13).await? { first_13 } else { NewDict::default().done() } }, "get", Args::new([text("branchProtectionRule")])).await?;
if world.is_true(&first_12).await? { first_12 } else { NewDict::default().done() } };
let required = set(world, { let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &world.call(&protection, "get", Args::new([text("requiredStatusChecks"), list(vec![])])).await?).await?;
while let Some(thing_16) = each_15.next(world).await? {
let r = thing_16;
all_14.push(Val::tuple([item(world, &r, &text("context")).await?, world.call(&{ let first_17 = world.call(&r, "get", Args::new([text("app")])).await?;
if world.is_true(&first_17).await? { first_17 } else { NewDict::default().done() } }, "get", Args::new([text("databaseId")])).await?]));
}
all_14 }).await?;
let rules = call(world, "hermes_cli.kanban_pr_acceptance:_api", Args::new([{ let mut shown_18 = String::new();
shown_18.push_str("repos/");
shown_18 += &shown(world, &repo, ' ', "").await?;
shown_18.push_str("/rules/branches/");
shown_18 += &shown(world, &call(world, "hermes_cli.kanban_pr_acceptance:quote", Args::new([branch.clone()]).with("safe", text(""))).await?, ' ', "").await?;
shown_18.push_str("?per_page=100");
Val::from(shown_18) }]).with("paginate", Val::Bool(true)).with("profile_home", profile_home.clone())).await?;
let mut rule = Val::None;
let mut each_19 = Each::of(world, &rules).await?;
while let Some(thing_20) = each_19.next(world).await? {
let page = thing_20;
let mut each_21 = Each::of(world, &page).await?;
while let Some(thing_22) = each_21.next(world).await? {
rule = thing_22;
if equal(world, &item(world, &rule, &text("type")).await?, &text("required_status_checks")).await? {
world.call(&required, "update", Args::new([list({ let mut all_23 = Vec::new();
let mut each_24 = Each::of(world, &item(world, &item(world, &rule, &text("parameters")).await?, &text("required_status_checks")).await?).await?;
while let Some(thing_25) = each_24.next(world).await? {
let r = thing_25;
all_23.push(Val::tuple([item(world, &r, &text("context")).await?, world.call(&r, "get", Args::new([text("integration_id")])).await?]));
}
all_23 })])).await?;
}
}
}
put_item(world, &receipt, &text("required"), list({ let mut all_26 = Vec::new();
let mut each_27 = Each::of(world, &call(world, "builtins:sorted", Args::new([required.clone()]).with("key", world.name("builtins:str")?)).await?).await?;
while let Some(thing_28) = each_27.next(world).await? {
let [part_29, part_30] = unpack(world, &thing_28).await?;
let c = part_29;
let a = part_30;
all_26.push({ let new_31 = NewDict::default();
new_31.put(text("context"), c.clone());
new_31.put(text("app_id"), a.clone());
new_31.done() });
}
all_26 })).await?;
if !world.is_true(&required).await? {
put_item(world, &receipt, &text("detail"), text("No repository-required checks are configured; explicitly use a local-only contract for non-CI tasks.")).await?;
return Ok(Flow::Return(receipt.clone()));
}
let pages = call(world, "hermes_cli.kanban_pr_acceptance:_api", Args::new([{ let mut shown_32 = String::new();
shown_32.push_str("repos/");
shown_32 += &shown(world, &repo, ' ', "").await?;
shown_32.push_str("/commits/");
shown_32 += &shown(world, &sha, ' ', "").await?;
shown_32.push_str("/check-runs?per_page=100&filter=latest");
Val::from(shown_32) }]).with("paginate", Val::Bool(true)).with("profile_home", profile_home.clone())).await?;
let runs = list({ let mut all_33 = Vec::new();
let mut each_34 = Each::of(world, &pages).await?;
while let Some(thing_35) = each_34.next(world).await? {
let page_2 = thing_35;
let mut each_36 = Each::of(world, &item(world, &page_2, &text("check_runs")).await?).await?;
while let Some(thing_37) = each_36.next(world).await? {
let run = thing_37;
all_33.push(run.clone());
}
}
all_33 });
if !equal(world, &call(world, "builtins:len", Args::new([set(world, { let mut all_38 = Vec::new();
let mut each_39 = Each::of(world, &runs).await?;
while let Some(thing_40) = each_39.next(world).await? {
let r = thing_40;
all_38.push(item(world, &r, &text("id")).await?);
}
all_38 }).await?])).await?, &item(world, &item(world, &pages, &Val::Int(0)).await?, &text("total_count")).await?).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("Incomplete check-run pagination")])).await?).await);
}
let statuses = list({ let mut all_41 = Vec::new();
let mut each_42 = Each::of(world, &call(world, "hermes_cli.kanban_pr_acceptance:_api", Args::new([{ let mut shown_44 = String::new();
shown_44.push_str("repos/");
shown_44 += &shown(world, &repo, ' ', "").await?;
shown_44.push_str("/commits/");
shown_44 += &shown(world, &sha, ' ', "").await?;
shown_44.push_str("/statuses?per_page=100");
Val::from(shown_44) }]).with("paginate", Val::Bool(true)).with("profile_home", profile_home.clone())).await?).await?;
while let Some(thing_43) = each_42.next(world).await? {
let page_2 = thing_43;
let mut each_45 = Each::of(world, &page_2).await?;
while let Some(thing_46) = each_45.next(world).await? {
let s = thing_46;
all_41.push({ let new_47 = NewDict::default();
new_47.all(&s, world).await?;
new_47.put(text("sha"), sha.clone());
new_47.done() });
}
}
all_41 });
let outcomes = list(vec![]);
let mut check = Val::None;
let mut is_run = Val::None;
let mut outcome = Val::None;
let mut classification = Val::None;
let mut each_48 = Each::of(world, &call(world, "builtins:sorted", Args::new([required.clone()]).with("key", world.name("builtins:str")?)).await?).await?;
while let Some(thing_49) = each_48.next(world).await? {
let [part_50, part_51] = unpack(world, &thing_49).await?;
let context = part_50;
let app_id = part_51;
let matching = list({ let mut all_52 = Vec::new();
let mut each_53 = Each::of(world, &runs).await?;
while let Some(thing_54) = each_53.next(world).await? {
let r = thing_54;
if !((equal(world, &item(world, &r, &text("name")).await?, &context).await?) && ((contains(world, &Val::tuple([Val::None, Val::Int(-1)]), &app_id).await?) || (equal(world, &item(world, &item(world, &r, &text("app")).await?, &text("id")).await?, &app_id).await?))) { continue; }
all_52.push(r.clone());
}
all_52 });
let observed = list({ let mut all_55 = Vec::new();
let mut each_56 = Each::of(world, &statuses).await?;
while let Some(thing_57) = each_56.next(world).await? {
let s = thing_57;
if !(equal(world, &item(world, &s, &text("context")).await?, &context).await?) { continue; }
all_55.push(s.clone());
}
all_55 });
let latest = if world.is_true(&observed).await? { call(world, "builtins:max", Args::new([observed.clone()]).with("key", world.closure("hermes_cli.kanban_pr_acceptance:collect_acceptance.<locals>.<lambda>", &[], collect_acceptance_lambda, vec![Param { name: "s", kind: "", default: None }], &[]))).await? } else { Val::None };
let selected = op(world, Op::Add, &matching, &if world.is_true(&latest).await? && (contains(world, &Val::tuple([Val::None, Val::Int(-1)]), &app_id).await?) { list(vec![latest.clone()]) } else { list(vec![]) }).await?;
if !world.is_true(&selected).await? {
if world.is_true(&latest).await? && !app_id.is_none() && (!equal(world, &app_id, &Val::Int(-1)).await?) {
world.call(&outcomes, "append", Args::new([call(world, "hermes_cli.kanban_pr_acceptance:_record_unverifiable_status", Args::new([receipt.clone(), latest.clone(), sha.clone(), app_id.clone()])).await?])).await?;
}
else {
world.call(&outcomes, "append", Args::new([text("missing")])).await?;
world.call(&item(world, &receipt, &text("checks")).await?, "append", Args::new([{ let new_58 = NewDict::default();
new_58.put(text("name"), context.clone());
new_58.put(text("classification"), text("missing"));
new_58.put(text("head_sha"), sha.clone());
new_58.done() }])).await?;
}
}
let mut each_59 = Each::of(world, &selected).await?;
while let Some(thing_60) = each_59.next(world).await? {
check = thing_60;
is_run = Val::Bool(contains(world, &check, &text("conclusion")).await?);
outcome = if world.is_true(&is_run).await? { world.call(&check, "get", Args::new([text("conclusion")])).await? } else { item(world, &check, &text("state")).await? };
classification = call(world, "hermes_cli.kanban_pr_acceptance:_classify", Args::new([check.clone(), sha.clone(), outcome.clone(), is_run.clone()])).await?;
world.call(&outcomes, "append", Args::new([classification.clone()])).await?;
world.call(&item(world, &receipt, &text("checks")).await?, "append", Args::new([{ let new_61 = NewDict::default();
new_61.put(text("name"), context.clone());
new_61.put(text("id"), item(world, &check, &text("id")).await?);
new_61.put(text("url"), { let first_62 = world.call(&check, "get", Args::new([text("html_url")])).await?;
if world.is_true(&first_62).await? { first_62 } else { world.call(&check, "get", Args::new([text("target_url")])).await? } });
new_61.put(text("head_sha"), world.call(&check, "get", Args::new([text("head_sha"), world.call(&check, "get", Args::new([text("sha")])).await?])).await?);
new_61.put(text("classification"), classification.clone());
new_61.put(text("conclusion"), outcome.clone());
new_61.done() }])).await?;
}
}
let current = call(world, "hermes_cli.kanban_pr_acceptance:_api", Args::new([{ let mut shown_63 = String::new();
shown_63.push_str("repos/");
shown_63 += &shown(world, &repo, ' ', "").await?;
shown_63.push_str("/pulls/");
shown_63 += &shown(world, &number, ' ', "").await?;
Val::from(shown_63) }]).with("profile_home", profile_home.clone())).await?;
if (!equal(world, &item(world, &item(world, &current, &text("head")).await?, &text("sha")).await?, &sha).await?) || (!equal(world, &item(world, &item(world, &current, &text("base")).await?, &text("ref")).await?, &branch).await?) || ((equal(world, &item(world, &current, &text("state")).await?, &text("closed")).await?) && !(world.is_true(&world.call(&current, "get", Args::new([text("merged")])).await?).await?)) {
world.call(&receipt, "update", Args::default().with("classification", text("stale")).with("detail", text("PR head/base changed while collecting evidence; retry."))).await?;
return Ok(Flow::Return(receipt.clone()));
}
put_item(world, &receipt, &text("classification"), { let mut found_64 = None;
let mut each_66 = Each::of(world, &outcomes).await?;
'search_65: while let Some(thing_67) = each_66.next(world).await? {
let x = thing_67;
if !(!equal(world, &x, &text("success")).await?) { continue; }
found_64 = Some(x.clone());
break 'search_65;
}
match found_64 { Some(found_64) => found_64, None => if !world.is_true(&outcomes).await? { text("missing") } else { text("success") } } }).await?;
put_item(world, &receipt, &text("ok"), Val::Bool(equal(world, &item(world, &receipt, &text("classification")).await?, &text("success")).await?)).await?;
return Ok(Flow::Return(receipt.clone()));
}).await;
        if let Err(error_68) = &done_2 {
            let error_68 = error_68.clone();
            if takes(
                world,
                &error_68,
                &world
                    .look_up("hermes_cli.kanban_pr_acceptance:_GateAuthError")
                    .await?,
            )
            .await?
            {
                let exc = Val::from(error_68.clone());
                done_2 = block(async {
let login = if world.is_true(&assignee).await? { { let mut shown_69 = String::new();
shown_69.push_str("assignee profile ");
shown_69 += &shown(world, &assignee, 'r', "").await?;
shown_69.push_str("'s gh login");
Val::from(shown_69) } } else { text("the ambient gh login") };
world.call(&receipt, "update", Args::default().with("classification", text("auth")).with("detail", { let mut shown_70 = String::new();
shown_70.push_str("GitHub refused the acceptance read (");
shown_70 += &shown(world, &exc, ' ', "").await?;
shown_70.push_str(") as ");
shown_70 += &shown(world, &login, ' ', "").await?;
shown_70.push_str("; fix that profile's GitHub credentials/access to the repository, then retry completion.");
Val::from(shown_70) })).await?;
return Ok(Flow::Return(receipt.clone()));
}).await;
            } else if takes(
                world,
                &error_68,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.look_up("subprocess:SubprocessError").await?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
world.call(&receipt, "update", Args::default().with("classification", text("infra")).with("detail", text("GitHub acceptance evidence unavailable or incomplete; check gh authentication/API access and retry."))).await?;
return Ok(Flow::Return(receipt.clone()));
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_pr_acceptance:collect_acceptance.<locals>.<lambda>`
fn collect_acceptance_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(item(world, &s, &text("id")).await?)
    })
}

/// `hermes_cli.kanban_pr_acceptance:_record_unverifiable_status`
fn record_unverifiable_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let receipt = locals.take("receipt");
        let status = locals.take("status");
        let sha = locals.take("sha");
        let app_id = locals.take("app_id");
        let classification = text("unverifiable_app");
        world
            .call(
                &item(world, &receipt, &text("checks")).await?,
                "append",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("name"), item(world, &status, &text("context")).await?);
                    new_1.put(text("id"), item(world, &status, &text("id")).await?);
                    new_1.put(
                        text("url"),
                        world
                            .call(&status, "get", Args::new([text("target_url")]))
                            .await?,
                    );
                    new_1.put(text("head_sha"), sha.clone());
                    new_1.put(text("classification"), classification.clone());
                    new_1.put(
                        text("conclusion"),
                        item(world, &status, &text("state")).await?,
                    );
                    new_1.put(text("required_app_id"), app_id.clone());
                    new_1.done()
                }]),
            )
            .await?;
        put_item(world, &receipt, &text("detail"), text("A required context exists as a commit status, but GitHub's status API does not expose its originating GitHub App ID; the configured app pin cannot be verified.")).await?;
        put_item(world, &receipt, &text("recovery"), text("Obtain authoritative GitHub App attribution before retrying completion; do not remove the source pin or force completion. Use kanban_block to retain the task and workspace while this native capability is unavailable.")).await?;
        Ok(classification.clone())
    })
}

/// `hermes_cli.kanban_pr_acceptance:_classify`
fn classify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let check = locals.take("check");
        let sha = locals.take("sha");
        let outcome = locals.take("outcome");
        let is_run = locals.take("is_run");
        if !equal(
            world,
            &world
                .call(
                    &check,
                    "get",
                    Args::new([
                        text("head_sha"),
                        world.call(&check, "get", Args::new([text("sha")])).await?,
                    ]),
                )
                .await?,
            &sha,
        )
        .await?
        {
            return Ok(text("stale"));
        }
        if world.is_true(&is_run).await?
            && (!equal(
                world,
                &world
                    .call(&check, "get", Args::new([text("status")]))
                    .await?,
                &text("completed"),
            )
            .await?)
        {
            return Ok(text("pending"));
        }
        if outcome.is_none() {
            return Ok(text("infra"));
        }
        world
            .call(
                &{
                    let new_1 = NewDict::default();
                    new_1.put(text("success"), text("success"));
                    new_1.put(text("failure"), text("failure"));
                    new_1.put(text("error"), text("infra"));
                    new_1.put(text("pending"), text("pending"));
                    new_1.done()
                },
                "get",
                Args::new([outcome.clone(), text("infra")]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_pr_acceptance:validate_contract",
        validate_contract
    ),
    code!("hermes_cli.kanban_pr_acceptance:_api", api),
    code!("hermes_cli.kanban_pr_acceptance:_gh_env", gh_env),
    code!(
        "hermes_cli.kanban_pr_acceptance:_assignee_profile_home",
        assignee_profile_home
    ),
    code!(
        "hermes_cli.kanban_pr_acceptance:collect_acceptance",
        collect_acceptance
    ),
    code!(
        "hermes_cli.kanban_pr_acceptance:_record_unverifiable_status",
        record_unverifiable_status
    ),
    code!("hermes_cli.kanban_pr_acceptance:_classify", classify),
];
