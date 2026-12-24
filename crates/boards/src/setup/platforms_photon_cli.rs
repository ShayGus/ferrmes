//! `plugins.platforms.photon.cli` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.photon.cli:register_cli`
fn register_cli(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parser = locals.take("parser");
        let subs = world
            .call(
                &parser,
                "add_subparsers",
                Args::default()
                    .with("dest", text("photon_command"))
                    .with("required", Val::Bool(false)),
            )
            .await?;
        let p_setup = world
            .call(
                &subs,
                "add_parser",
                Args::new([text("setup")]).with(
                    "help",
                    text("First-time setup (device login + project + user + sidecar)"),
                ),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--project-name")])
                    .with("default", Val::None)
                    .with("help", text("Project name (default: 'Hermes Agent')")),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--phone")])
                    .with("default", Val::None)
                    .with("help", text("Your E.164 phone number (e.g. +15551234567)")),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--first-name")]).with("default", Val::None),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--last-name")]).with("default", Val::None),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--email")]).with("default", Val::None),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--no-browser")])
                    .with("action", text("store_true"))
                    .with(
                        "help",
                        text("Don't try to open a browser for device login; print the URL only"),
                    ),
            )
            .await?;
        world
            .call(
                &p_setup,
                "add_argument",
                Args::new([text("--skip-sidecar-install")])
                    .with("action", text("store_true"))
                    .with(
                        "help",
                        text("Skip `npm install` inside the sidecar directory"),
                    ),
            )
            .await?;
        world
            .call(
                &subs,
                "add_parser",
                Args::new([text("status")])
                    .with("help", text("Show login + project + sidecar dep state")),
            )
            .await?;
        world
            .call(
                &subs,
                "add_parser",
                Args::new([text("install-sidecar")])
                    .with("help", text("Run npm install inside the sidecar directory")),
            )
            .await?;
        let p_telemetry = world
            .call(
                &subs,
                "add_parser",
                Args::new([text("telemetry")]).with(
                    "help",
                    text("Show or toggle Spectrum SDK telemetry (on/off)"),
                ),
            )
            .await?;
        world
            .call(
                &p_telemetry,
                "add_argument",
                Args::new([text("state")])
                    .with("nargs", text("?"))
                    .with("choices", Val::tuple([text("on"), text("off")]))
                    .with(
                        "help",
                        text("Turn telemetry on or off (omit to show the current state)"),
                    ),
            )
            .await?;
        world
            .call(
                &parser,
                "set_defaults",
                Args::default().with(
                    "func",
                    world
                        .look_up("plugins.platforms.photon.cli:dispatch")
                        .await?,
                ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.cli:dispatch`
fn dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let sub = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("photon_command"), Val::None]),
        )
        .await?;
        let handler = if sub.is_none() {
            world
                .look_up("plugins.platforms.photon.cli:_cmd_status")
                .await?
        } else {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:_COMMANDS")
                        .await?,
                    "get",
                    Args::new([sub.clone()]),
                )
                .await?
        };
        if handler.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("unknown subcommand: ");
                    shown_1 += &shown(world, &sub, ' ', "").await?;
                    Val::from(shown_1)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::Int(2));
        }
        world
            .call(&handler, "__call__", Args::new([args_.clone()]))
            .await
    })
}

/// `plugins.platforms.photon.cli:_run_device_login`
fn run_device_login(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let print_code = world.closure(
            "plugins.platforms.photon.cli:_run_device_login.<locals>._print_code",
            &[],
            run_device_login_print_code,
            vec![Param {
                name: "code",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut done_1 = block(async {
            world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:photon_auth")
                        .await?,
                    "login_device_flow",
                    Args::default()
                        .with(
                            "open_browser",
                            Val::Bool(
                                !(world
                                    .is_true(&world.get(&args_, "no_browser").await?)
                                    .await?),
                            ),
                        )
                        .with("on_user_code", print_code.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("login failed: ");
                            shown_3 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_3)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("✓ logged in — token saved to ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "_auth_json_path",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `plugins.platforms.photon.cli:_run_device_login.<locals>._print_code`
fn run_device_login_print_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        call(world, "builtins:print", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("\n┌─ Photon device login ────────────────────────────────────────\n│  Open this URL:  ");
shown_1 += &shown(world, &{ let first_2 = world.get(&code_, "verification_uri_complete").await?;
if world.is_true(&first_2).await? { first_2 } else { world.get(&code_, "verification_uri").await? } }, ' ', "").await?;
shown_1.push_str("\n│  Enter the code: ");
shown_1 += &shown(world, &world.get(&code_, "user_code").await?, ' ', "").await?;
shown_1.push_str("\n│  (waiting for approval — Ctrl-C to cancel)\n└──────────────────────────────────────────────────────────────\n");
Val::from(shown_1) }])).await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.cli:_setup_token`
fn setup_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut token = world
            .call(
                &world
                    .look_up("plugins.platforms.photon.cli:photon_auth")
                    .await?,
                "load_photon_token",
                Args::default(),
            )
            .await?;
        if world.is_true(&token).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("[1/5] Checking existing Photon token...")]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "check_photon_token_valid",
                            Args::new([token.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  ✓ token is valid")]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([text("[1/5] Reusing existing Photon token")]),
                )
                .await?;
                return Ok(token.clone());
            }
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  ✗ token is stale (dashboard rejected it) — re-authenticating",
                )]),
            )
            .await?;
            world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:photon_auth")
                        .await?,
                    "clear_photon_token",
                    Args::default(),
                )
                .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "[1/5] No valid Photon token found — running device login...",
            )]),
        )
        .await?;
        if !equal(
            world,
            &call(
                world,
                "plugins.platforms.photon.cli:_run_device_login",
                Args::new([args_.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::None);
        }
        token = world
            .call(
                &world
                    .look_up("plugins.platforms.photon.cli:photon_auth")
                    .await?,
                "load_photon_token",
                Args::default(),
            )
            .await?;
        if !world.is_true(&token).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("login completed but token was not stored")])
                    .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(token.clone())
    })
}

/// `plugins.platforms.photon.cli:_setup_project`
fn setup_project(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let name = locals.take("name");
        let mut dashboard_id = world
            .call(
                &world
                    .look_up("plugins.platforms.photon.cli:photon_auth")
                    .await?,
                "load_dashboard_project_id",
                Args::default(),
            )
            .await?;
        let mut done_1 = block(async {
            if world.is_true(&dashboard_id).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("[2/5] Reusing configured Photon project")]),
                )
                .await?;
            } else {
                let mut existing = Val::None;
                if world
                    .is_true(&{
                        existing = world
                            .call(
                                &world
                                    .look_up("plugins.platforms.photon.cli:photon_auth")
                                    .await?,
                                "find_project_by_name",
                                Args::new([token.clone(), name.clone()]),
                            )
                            .await?;
                        existing.clone()
                    })
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&existing, "get", Args::new([text("id")]))
                                .await?,
                        )
                        .await?
                {
                    dashboard_id = item(world, &existing, &text("id")).await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_2 = String::new();
                            shown_2.push_str("[2/5] Found existing project '");
                            shown_2 += &shown(world, &name, ' ', "").await?;
                            shown_2.push_str("'");
                            Val::from(shown_2)
                        }]),
                    )
                    .await?;
                } else {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("[2/5] Creating Photon project '");
                            shown_3 += &shown(world, &name, ' ', "").await?;
                            shown_3.push_str("'...");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                    dashboard_id = world
                        .call(
                            &world
                                .call(
                                    &world
                                        .look_up("plugins.platforms.photon.cli:photon_auth")
                                        .await?,
                                    "create_project",
                                    Args::new([token.clone()]).with("name", name.clone()),
                                )
                                .await?,
                            "get",
                            Args::new([text("id")]),
                        )
                        .await?;
                    call(
                        world,
                        "builtins:print",
                        Args::new([text("  ✓ project created")]),
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("project setup failed: ");
                            shown_5 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_5)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&dashboard_id).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("could not resolve a Photon project id")])
                    .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::None);
        }
        Ok(dashboard_id.clone())
    })
}

/// `plugins.platforms.photon.cli:_setup_credentials`
fn setup_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let dashboard_id = locals.take("dashboard_id");
        let name = locals.take("name");
        let mut secret = Val::None;
        let mut done_1 = block(async {
call(world, "builtins:print", Args::new([text("[3/5] Provisioning Spectrum credentials...")])).await?;
let [part_2, part_3] = unpack(world, &world.call(&world.look_up("plugins.platforms.photon.cli:photon_auth").await?, "load_project_credentials", Args::default()).await?).await?;
let existing_id = part_2;
let existing_secret = part_3;
secret = text("");
if world.is_true(&existing_id).await? && world.is_true(&existing_secret).await? {
let scope_4 = call(world, "contextlib:suppress", Args::new([world.name("builtins:Exception")?])).await?;
enter(world, &scope_4).await?;
let done_5 = block(async {
world.call(&world.look_up("plugins.platforms.photon.cli:photon_auth").await?, "list_users", Args::new([existing_id.clone(), existing_secret.clone()])).await?;
secret = existing_secret.clone();
Ok(Flow::Next)
}).await;
leave(world, &scope_4, done_5).await?;
}
let reused = call(world, "builtins:bool", Args::new([secret.clone()])).await?;
if !world.is_true(&secret).await? {
secret = world.call(&world.look_up("plugins.platforms.photon.cli:photon_auth").await?, "regenerate_project_secret", Args::new([token.clone(), dashboard_id.clone()])).await?;
}
world.call(&world.look_up("plugins.platforms.photon.cli:photon_auth").await?, "store_project_credentials", Args::default().with("spectrum_project_id", dashboard_id.clone()).with("project_secret", secret.clone()).with("dashboard_project_id", dashboard_id.clone()).with("name", name.clone())).await?;
if world.is_true(&reused).await? {
call(world, "builtins:print", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("  ✓ Spectrum ready (project id ");
shown_6 += &shown(world, &dashboard_id, ' ', "").await?;
shown_6.push_str(") — existing credentials valid");
Val::from(shown_6) }])).await?;
}
else {
call(world, "builtins:print", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("  ✓ Spectrum ready (project id ");
shown_7 += &shown(world, &dashboard_id, ' ', "").await?;
shown_7.push_str(") — new secret saved");
Val::from(shown_7) }])).await?;
call(world, "builtins:print", Args::new([text("  ⚠ Project secret was regenerated. If the gateway is running, restart it so the sidecar picks up the new secret:\n      hermes gateway restart")])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_8.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("spectrum provisioning failed: ");
                            shown_9 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_9)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(secret.clone())
    })
}

/// `plugins.platforms.photon.cli:_cmd_setup`
fn cmd_setup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let name = {
            let first_1 = world.get(&args_, "project_name").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .get(
                        &world
                            .look_up("plugins.platforms.photon.cli:photon_auth")
                            .await?,
                        "DEFAULT_PROJECT_NAME",
                    )
                    .await?
            }
        };
        let token = call(
            world,
            "plugins.platforms.photon.cli:_setup_token",
            Args::new([args_.clone()]),
        )
        .await?;
        let dashboard_id = {
            let first_2 = token.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "plugins.platforms.photon.cli:_setup_project",
                    Args::new([token.clone(), name.clone()]),
                )
                .await?
            } else {
                first_2
            }
        };
        let secret = {
            let first_3 = dashboard_id.clone();
            if world.is_true(&first_3).await? {
                call(
                    world,
                    "plugins.platforms.photon.cli:_setup_credentials",
                    Args::new([token.clone(), dashboard_id.clone(), name.clone()]),
                )
                .await?
            } else {
                first_3
            }
        };
        if !world.is_true(&secret).await? {
            return Ok(Val::Int(1));
        }
        let phone = {
            let first_4 = world.get(&args_, "phone").await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                call(
                    world,
                    "plugins.platforms.photon.cli:_prompt",
                    Args::new([call(
                        world,
                        "plugins.platforms.photon.cli:color",
                        Args::new([
                            text("[4/5] Your iMessage phone number (E.164, e.g. +15551234567): "),
                            world
                                .get(
                                    &world.look_up("plugins.platforms.photon.cli:Colors").await?,
                                    "CYAN",
                                )
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?
            }
        };
        let value_5 = Val::None;
        let mut agent_number = value_5.clone();
        let mut registered_phone = value_5.clone();
        let mut registered_user_id = value_5.clone();
        let mut routing_live = Val::Bool(false);
        let mut e = Val::None;
        if !world.is_true(&phone).await? {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "      Skipped user registration (no phone given). Re-run with --phone later.",
                )]),
            )
            .await?;
        } else {
            let mut user = Val::None;
            let mut created = Val::None;
            let mut done_6 = block(async {
                let [part_7, part_8] = unpack(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "register_user_if_absent",
                            Args::new([dashboard_id.clone(), secret.clone()])
                                .with("phone_number", phone.clone())
                                .with("first_name", world.get(&args_, "first_name").await?)
                                .with("last_name", world.get(&args_, "last_name").await?)
                                .with("email", world.get(&args_, "email").await?),
                        )
                        .await?,
                )
                .await?;
                user = part_7;
                created = part_8;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_6 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:ValueError")?).await? {
                    e = Val::from(error_9.clone());
                    done_6 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_10 = String::new();
                                shown_10.push_str("      invalid phone number: ");
                                shown_10 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_10)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::Int(1)));
                    })
                    .await;
                } else if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_9.clone());
                    done_6 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_11 = String::new();
                                shown_11.push_str("      user registration failed: ");
                                shown_11 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_11)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        return Ok(Flow::Return(Val::Int(1)));
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            call(
                world,
                "builtins:print",
                Args::new([if world.is_true(&created).await? {
                    text("  ✓ phone registered")
                } else {
                    text("  ✓ phone already registered")
                }]),
            )
            .await?;
            registered_phone = phone.clone();
            registered_user_id = world.call(&user, "get", Args::new([text("id")])).await?;
            agent_number = {
                let first_12 = world
                    .call(
                        &world
                            .look_up("plugins.platforms.photon.cli:photon_auth")
                            .await?,
                        "user_assigned_line",
                        Args::new([user.clone()]),
                    )
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    call(
                        world,
                        "plugins.platforms.photon.cli:_lookup_imessage_line",
                        Args::new([token.clone(), dashboard_id.clone()]),
                    )
                    .await?
                }
            };
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "user_opted_in",
                            Args::new([user.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                routing_live = Val::Bool(true);
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  ✓ number is opted in — routing is live")]),
                )
                .await?;
            } else if !world.is_true(&agent_number).await? {
                routing_live = Val::Bool(false);
                call(world, "builtins:print", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("      ⚠ No iMessage line is assigned to ");
shown_13 += &shown(world, &phone, ' ', "").await?;
shown_13.push_str(" yet — skipping the opt-in wait.\n        Once the Photon dashboard shows your line, text it once from ");
shown_13 += &shown(world, &phone, ' ', "").await?;
shown_13.push_str(",\n        then check with `hermes photon status`.");
Val::from(shown_13) }])).await?;
            } else {
                let opted = call(
                    world,
                    "plugins.platforms.photon.cli:_wait_for_opt_in",
                    Args::new([
                        dashboard_id.clone(),
                        secret.clone(),
                        phone.clone(),
                        agent_number.clone(),
                    ]),
                )
                .await?;
                routing_live = Val::Bool(!opted.is_none());
                agent_number = {
                    let first_14 = world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "user_assigned_line",
                            Args::new([opted.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_14).await? {
                        first_14
                    } else {
                        agent_number.clone()
                    }
                };
            }
            call(
                world,
                "plugins.platforms.photon.cli:_autoconfigure_access",
                Args::new([phone.clone()]),
            )
            .await?;
        }
        if !world.is_true(&agent_number).await? && !world.is_true(&phone).await? {
            agent_number = call(
                world,
                "plugins.platforms.photon.cli:_lookup_imessage_line",
                Args::new([token.clone(), dashboard_id.clone()]),
            )
            .await?;
        }
        if world.is_true(&agent_number).await? {
            call(world, "builtins:print", Args::new([op(world, Op::Add, &text("\n"), &world.call(&text("\n"), "join", Args::new([Val::tuple([call(world, "plugins.platforms.photon.cli:color", Args::new([text("┌─ Your agent's iMessage number ───────────────────────────────"), world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "GREEN").await?])).await?, op(world, Op::Add, &call(world, "plugins.platforms.photon.cli:color", Args::new([text("│  📱 "), world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "GREEN").await?])).await?, &call(world, "plugins.platforms.photon.cli:color", Args::new([call(world, "builtins:str", Args::new([agent_number.clone()])).await?, world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "GREEN").await?, world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "BOLD").await?])).await?).await?, call(world, "plugins.platforms.photon.cli:color", Args::new([text("│  Text this number from your phone to talk to your agent."), world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "GREEN").await?])).await?, call(world, "plugins.platforms.photon.cli:color", Args::new([text("└──────────────────────────────────────────────────────────────"), world.get(&world.look_up("plugins.platforms.photon.cli:Colors").await?, "GREEN").await?])).await?])])).await?).await?])).await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "      No iMessage line assigned yet — check the Photon dashboard.",
                )]),
            )
            .await?;
        }
        if world.is_true(&registered_phone).await? {
            let mut done_15 = block(async {
                world
                    .call(
                        &world
                            .look_up("plugins.platforms.photon.cli:photon_auth")
                            .await?,
                        "store_user_numbers",
                        Args::default()
                            .with("phone_number", registered_phone.clone())
                            .with("assigned_phone_number", agent_number.clone())
                            .with(
                                "user_id",
                                if world.is_true(&registered_user_id).await? {
                                    call(
                                        world,
                                        "builtins:str",
                                        Args::new([registered_user_id.clone()]),
                                    )
                                    .await?
                                } else {
                                    Val::None
                                },
                            )
                            .with("dashboard_project_id", dashboard_id.clone()),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_16) = &done_15 {
                let error_16 = error_16.clone();
                if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_16.clone());
                    done_15 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("      (could not save Photon status metadata: ");
                                shown_17 += &shown(world, &e, ' ', "").await?;
                                shown_17.push_str(")");
                                Val::from(shown_17)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_15?;
        }
        if world
            .is_true(&world.get(&args_, "skip_sidecar_install").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "[5/5] Skipping sidecar npm install (--skip-sidecar-install)",
                )]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text("[5/5] Installing Node sidecar deps (spectrum-ts)...")]),
            )
            .await?;
            let rc = call(
                world,
                "plugins.platforms.photon.cli:_install_sidecar",
                Args::default(),
            )
            .await?;
            if !equal(world, &rc, &Val::Int(0)).await? {
                return Ok(rc.clone());
            }
        }
        let mut done_18 = block(async {
            let write_platform_config_field = world
                .look_up("hermes_cli.config:write_platform_config_field")
                .await?;
            world
                .call(
                    &write_platform_config_field,
                    "__call__",
                    Args::new([text("photon"), text("enabled"), Val::Bool(true)])
                        .with("raw", Val::Bool(true)),
                )
                .await?;
            call(
                world,
                "builtins:print",
                Args::new([text("  ✓ photon platform enabled in config.yaml")]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_18 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                e = Val::from(error_19.clone());
                done_18 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_20 = String::new();
                            shown_20.push_str("      (could not enable Photon in config: ");
                            shown_20 += &shown(world, &e, ' ', "").await?;
                            shown_20.push_str(")");
                            Val::from(shown_20)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_18?;
        if !world.is_true(&phone).await? {
            call(world, "builtins:print", Args::new([text("\n⚠ Photon setup saved, but iMessage routing is NOT live: no phone number is registered.\n  Finish with:  hermes photon setup --phone +15551234567")])).await?;
            return Ok(Val::Int(0));
        }
        if !world.is_true(&routing_live).await? {
            call(world, "builtins:print", Args::new([{ let mut shown_21 = String::new();
shown_21.push_str("\n⚠ Photon setup saved, but iMessage routing is NOT live: text ");
shown_21 += &shown(world, &{ let first_22 = agent_number.clone();
if world.is_true(&first_22).await? { first_22 } else { text("your assigned line") } }, ' ', "").await?;
shown_21.push_str(" once from ");
shown_21 += &shown(world, &phone, ' ', "").await?;
shown_21.push_str(".\n  Check with `hermes photon status`; start the gateway once it shows opted in.");
Val::from(shown_21) }])).await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([text(
                "\n✓ Photon setup complete.\n  Start the gateway:  hermes gateway start",
            )]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `plugins.platforms.photon.cli:_lookup_imessage_line`
fn lookup_imessage_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let dashboard_id = locals.take("dashboard_id");
        let mut line = Val::None;
        let mut done_1 = block(async {
            line = world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:photon_auth")
                        .await?,
                    "get_imessage_line",
                    Args::new([token.clone(), dashboard_id.clone()]),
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
                &Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "httpx.HTTPError",
                        )
                        .await?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("      (could not fetch the assigned line: ");
                            shown_3 += &shown(world, &e, ' ', "").await?;
                            shown_3.push_str(")");
                            Val::from(shown_3)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(if world.is_true(&line).await? {
            world
                .call(&line, "get", Args::new([text("phoneNumber")]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `plugins.platforms.photon.cli:_wait_for_opt_in`
fn wait_for_opt_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dashboard_id = locals.take("dashboard_id");
        let secret = locals.take("secret");
        let phone = locals.take("phone");
        let agent_number = locals.take("agent_number");
        let line_hint = {
            let first_1 = agent_number.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("the line Photon assigns to your number")
            }
        };
        call(
            world,
            "builtins:print",
            Args::new([op(
                world,
                Op::Add,
                &text("\n"),
                &call(
                    world,
                    "plugins.platforms.photon.cli:color",
                    Args::new([
                        text("      One manual step: opt in by texting your agent"),
                        world
                            .get(
                                &world.look_up("plugins.platforms.photon.cli:Colors").await?,
                                "CYAN",
                            )
                            .await?,
                        world
                            .get(
                                &world.look_up("plugins.platforms.photon.cli:Colors").await?,
                                "BOLD",
                            )
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:print", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("      Your number only enters iMessage routing after it has messaged the line\n      Photon assigned to it:\n        1. Open Messages on ");
shown_2 += &shown(world, &phone, ' ', "").await?;
shown_2.push_str(".\n        2. Text ");
shown_2 += &shown(world, &line_hint, ' ', "").await?;
shown_2.push_str(" — one message of any content is enough.");
Val::from(shown_2) }])).await?;
        if !(world
            .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
            .await?)
        {
            call(world, "builtins:print", Args::new([text("      Non-interactive run — skipping the opt-in wait. Verify later with `hermes photon status`.")])).await?;
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("      Setup waits here (up to ");
shown_3 += &shown(world, &op(world, Op::Floor, &world.look_up("plugins.platforms.photon.cli:_OPT_IN_WAIT_S").await?, &Val::Int(60)).await?, ' ', "").await?;
shown_3.push_str(" minutes) and continues once the opt-in lands.\n      (Ctrl-C to skip — re-running setup resumes where it left off.)");
Val::from(shown_3) }])).await?;
        let on_waiting = world.closure(
            "plugins.platforms.photon.cli:_wait_for_opt_in.<locals>._on_waiting",
            &[],
            wait_for_opt_in_on_waiting,
            vec![Param {
                name: "attempt",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut opted = Val::None;
        let mut why = Val::None;
        let mut done_4 = block(async {
            opted = world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:photon_auth")
                        .await?,
                    "wait_for_opted_in_user",
                    Args::new([dashboard_id.clone(), secret.clone(), phone.clone()])
                        .with(
                            "timeout_s",
                            world
                                .look_up("plugins.platforms.photon.cli:_OPT_IN_WAIT_S")
                                .await?,
                        )
                        .with("on_waiting", on_waiting.clone()),
                )
                .await?;
            why = {
                let mut shown_5 = String::new();
                shown_5.push_str("No opt-in seen within ");
                shown_5 += &shown(
                    world,
                    &op(
                        world,
                        Op::Floor,
                        &world
                            .look_up("plugins.platforms.photon.cli:_OPT_IN_WAIT_S")
                            .await?,
                        &Val::Int(60),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str(" minutes.");
                Val::from(shown_5)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_4 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:KeyboardInterrupt")?).await? {
                done_4 = block(async {
                    let [part_7, part_8] = unpack(
                        world,
                        &Val::tuple([Val::None, text("Wait skipped (Ctrl-C).")]),
                    )
                    .await?;
                    opted = part_7;
                    why = part_8;
                    call(world, "builtins:print", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        if opted.is_none() {
            call(world, "builtins:print", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("      ⚠ ");
shown_9 += &shown(world, &why, ' ', "").await?;
shown_9.push_str("\n        ");
shown_9 += &shown(world, &phone, ' ', "").await?;
shown_9.push_str(" is not opted in yet: text ");
shown_9 += &shown(world, &line_hint, ' ', "").await?;
shown_9.push_str(" once from it, then re-run\n        `hermes photon setup` (it resumes where it left off).");
Val::from(shown_9) }])).await?;
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([text("  ✓ opt-in landed — routing is live")]),
        )
        .await?;
        Ok(opted.clone())
    })
}

/// `plugins.platforms.photon.cli:_wait_for_opt_in.<locals>._on_waiting`
fn wait_for_opt_in_on_waiting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let attempt = locals.take("attempt");
        if equal(
            world,
            &op(world, Op::Mod, &attempt, &Val::Int(6)).await?,
            &Val::Int(0),
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("      ... still waiting for your message to land")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.cli:_autoconfigure_access`
fn autoconfigure_access(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phone = locals.take("phone");
        let mut get_env_value = Val::None;
        let mut save_env_value = Val::None;
        let mut done_1 = block(async {
            get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
            save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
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
        let mut e = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("PHOTON_ALLOWED_USERS"),
                    text("allowlisted your number"),
                ]),
                Val::tuple([
                    text("PHOTON_HOME_CHANNEL"),
                    text("set your DM as the cron home channel"),
                ]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let key = part_5;
            let label = part_6;
            let mut done_7 = block(async {
                if world
                    .is_true(
                        &world
                            .call(&get_env_value, "__call__", Args::new([key.clone()]))
                            .await?,
                    )
                    .await?
                {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_8 = String::new();
                            shown_8.push_str("      ");
                            shown_8 += &shown(world, &key, ' ', "").await?;
                            shown_8.push_str(" already set — leaving it as-is.");
                            Val::from(shown_8)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Continue);
                }
                world
                    .call(
                        &save_env_value,
                        "__call__",
                        Args::new([key.clone(), phone.clone()]),
                    )
                    .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("  ✓ ");
                        shown_9 += &shown(world, &label, ' ', "").await?;
                        shown_9.push_str(" (");
                        shown_9 += &shown(world, &key, ' ', "").await?;
                        shown_9.push_str(")");
                        Val::from(shown_9)
                    }]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_7 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    e = Val::from(error_10.clone());
                    done_7 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_11 = String::new();
                                shown_11.push_str("      could not set ");
                                shown_11 += &shown(world, &key, ' ', "").await?;
                                shown_11.push_str(": ");
                                shown_11 += &shown(world, &e, ' ', "").await?;
                                Val::from(shown_11)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.cli:_cmd_status`
fn cmd_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &world
                        .look_up("plugins.platforms.photon.cli:photon_auth")
                        .await?,
                    "load_user_numbers",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        let phone = part_1;
        let assigned = part_2;
        if !(world.is_true(&phone).await? && world.is_true(&assigned).await?) {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &world
                            .look_up("plugins.platforms.photon.cli:photon_auth")
                            .await?,
                        "load_project_credentials",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            let spectrum_id = part_3;
            let project_secret = part_4;
            if world.is_true(&spectrum_id).await? && world.is_true(&project_secret).await? {
                let mut done_5 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.photon.cli:photon_auth")
                                .await?,
                            "refresh_user_numbers",
                            Args::new([spectrum_id.clone(), project_secret.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        let e = Val::from(error_6.clone());
                        done_5 = block(async {
                            call(
                                world,
                                "builtins:print",
                                Args::new([{
                                    let mut shown_7 = String::new();
                                    shown_7
                                        .push_str("      (could not refresh Photon user numbers: ");
                                    shown_7 += &shown(world, &e, ' ', "").await?;
                                    shown_7.push_str(")");
                                    Val::from(shown_7)
                                }])
                                .with("file", world.look_up("sys:stderr").await?),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                done_5?;
            }
        }
        world
            .call(
                &world
                    .look_up("plugins.platforms.photon.cli:photon_auth")
                    .await?,
                "print_credential_summary",
                Args::new([world.name("builtins:print")?]),
            )
            .await?;
        let node_bin = call(
            world,
            "plugins.platforms.photon.cli:find_node_executable",
            Args::new([text("node")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_8 = String::new();
                shown_8.push_str("  node binary         : ");
                shown_8 += &shown(
                    world,
                    &{
                        let first_9 = node_bin.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("✗ missing (install Node 24+)")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("  sidecar deps        : ");
                shown_10 += &shown(
                    world,
                    &if world
                        .is_true(
                            &call(
                                world,
                                "plugins.platforms.photon.cli:sidecar_deps_installed",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?
                    {
                        text("✓ installed")
                    } else {
                        text("✗ run `hermes photon install-sidecar`")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_10)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_11 = String::new();
                shown_11.push_str("  telemetry           : ");
                shown_11 += &shown(
                    world,
                    &if world
                        .is_true(
                            &call(
                                world,
                                "plugins.platforms.photon.cli:_telemetry_enabled",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?
                    {
                        text("on")
                    } else {
                        text("off")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_11.push_str(" (`hermes photon telemetry on|off`)");
                Val::from(shown_11)
            }]),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("plugins.platforms.photon.cli:photon_auth")
                    .await?,
                "print_routing_status",
                Args::new([world.name("builtins:print")?]),
            )
            .await?;
        Ok(Val::Int(0))
    })
}

/// `plugins.platforms.photon.cli:_telemetry_enabled`
fn telemetry_enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut raw = Val::None;
        let mut done_1 = block(async {
            let get_env_value = world.look_up("hermes_cli.config:get_env_value").await?;
            raw = world
                .call(
                    &get_env_value,
                    "__call__",
                    Args::new([text("PHOTON_TELEMETRY")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    raw = call(world, "os:getenv", Args::new([text("PHOTON_TELEMETRY")])).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::Bool(
            contains(
                world,
                &Val::tuple([text("1"), text("true"), text("yes"), text("on")]),
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_3 = raw.clone();
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `plugins.platforms.photon.cli:_cmd_telemetry`
fn cmd_telemetry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let state = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("state"), Val::None]),
        )
        .await?;
        if state.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Photon telemetry: ");
                    shown_1 += &shown(
                        world,
                        &if world
                            .is_true(
                                &call(
                                    world,
                                    "plugins.platforms.photon.cli:_telemetry_enabled",
                                    Args::default(),
                                )
                                .await?,
                            )
                            .await?
                        {
                            text("on")
                        } else {
                            text("off")
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "  Toggle with `hermes photon telemetry on` / `hermes photon telemetry off`.",
                )]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let mut done_2 = block(async {
            let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
            world
                .call(
                    &save_env_value,
                    "__call__",
                    Args::new([
                        text("PHOTON_TELEMETRY"),
                        if equal(world, &state, &text("on")).await? {
                            text("true")
                        } else {
                            text("false")
                        },
                    ]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("could not save PHOTON_TELEMETRY: ");
                            shown_4 += &shown(world, &e, ' ', "").await?;
                            Val::from(shown_4)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("✓ Spectrum telemetry turned ");
                shown_5 += &shown(world, &state, ' ', "").await?;
                shown_5.push_str(" (PHOTON_TELEMETRY in ~/.hermes/.env)");
                Val::from(shown_5)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([text(
                "  Restart the gateway for the sidecar to pick it up:  hermes gateway restart",
            )]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `plugins.platforms.photon.cli:_install_sidecar`
fn install_sidecar(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pm = world.look_up("pm").await?;
        if world
            .is_true(
                &call(
                    world,
                    "plugins.platforms.photon.cli:_is_in_sealed_bundle",
                    Args::new([call(
                        world,
                        "plugins.platforms.photon.cli:_sidecar_dir",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "plugins.platforms.photon.cli:sidecar_deps_installed",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([text("  ✓ Photon sidecar deps ship with the desktop app")]),
                )
                .await?;
                return Ok(Val::Int(0));
            }
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "plugins.platforms.photon.cli:sealed_bundle_deps_missing",
                    Args::new([call(
                        world,
                        "plugins.platforms.photon.cli:_sidecar_dir",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
            return Ok(Val::Int(1));
        }
        let npm = Shared::of(Val::None);
        let env = Shared::of(Val::None);
        let mut done_1 = block(async {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &pm,
                        "npm_command",
                        Args::default().with("explicit", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            npm.set(part_2);
            env.set(part_3);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.get(&pm, "InstallError").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    call(
                        world,
                        "builtins:print",
                        Args::new([{
                            let mut shown_5 = String::new();
                            shown_5.push_str("Could not prepare Photon dependencies: ");
                            shown_5 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_5)
                        }])
                        .with("file", world.look_up("sys:stderr").await?),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Int(1)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  $ cd ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "plugins.platforms.photon.cli:_sidecar_dir",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str(" && ");
                shown_6 += &shown(world, &npm.get(), ' ', "").await?;
                shown_6.push_str(" ci");
                Val::from(shown_6)
            }]),
        )
        .await?;
        let run = world.closure(
            "plugins.platforms.photon.cli:_install_sidecar.<locals>._run",
            &[],
            install_sidecar_run,
            vec![Param {
                name: "verb",
                kind: "",
                default: None,
            }],
            &[("env", &env), ("npm", &npm)],
        );
        let mut proc = world
            .call(&run, "__call__", Args::new([text("ci")]))
            .await?;
        if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7.push_str("  npm ci failed — falling back to:  ");
                    shown_7 += &shown(world, &npm.get(), ' ', "").await?;
                    shown_7.push_str(" install");
                    Val::from(shown_7)
                }]),
            )
            .await?;
            proc = world
                .call(&run, "__call__", Args::new([text("install")]))
                .await?;
        }
        let error = item(
            world,
            &world
                .call(
                    &{
                        let first_8 = world.get(&proc, "stderr").await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?,
            &slice(
                world,
                Val::None,
                world
                    .look_up("plugins.platforms.photon.cli:_NPM_ERROR_LOG_MAX_CHARS")
                    .await?,
                Val::None,
            )
            .await?,
        )
        .await?;
        if !equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("npm install failed")])
                    .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        let scope_9 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_9).await?;
        let done_10 = block(async {
            if equal(world, &world.get(&proc, "returncode").await?, &Val::Int(0)).await? {
                world
                    .call(
                        &call(
                            world,
                            "plugins.platforms.photon.cli:_npm_error_log",
                            Args::default(),
                        )
                        .await?,
                        "unlink",
                        Args::default(),
                    )
                    .await?;
            } else if world.is_true(&error).await? {
                world
                    .call(
                        &call(
                            world,
                            "plugins.platforms.photon.cli:_npm_error_log",
                            Args::default(),
                        )
                        .await?,
                        "write_text",
                        Args::new([error.clone()]).with("encoding", text("utf-8")),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_9, done_10).await?;
        world.get(&proc, "returncode").await
    })
}

/// `plugins.platforms.photon.cli:_install_sidecar.<locals>._run`
fn install_sidecar_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let env = locals.shared("env");
        let npm = locals.shared("npm");
        let proc = call(
            world,
            "subprocess:run",
            Args::new([list(vec![npm.get(), verb.clone()])])
                .with("stdin", world.look_up("subprocess:DEVNULL").await?)
                .with(
                    "cwd",
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "plugins.platforms.photon.cli:_sidecar_dir",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .with("check", Val::Bool(false))
                .with("stderr", world.look_up("subprocess:PIPE").await?)
                .with("text", Val::Bool(true))
                .with("env", env.get()),
        )
        .await?;
        if world.is_true(&world.get(&proc, "stderr").await?).await? {
            call(
                world,
                "builtins:print",
                Args::new([world.get(&proc, "stderr").await?])
                    .with("end", text(""))
                    .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(proc.clone())
    })
}

/// `plugins.platforms.photon.cli:<lambda>:401`
fn lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "plugins.platforms.photon.cli:_install_sidecar",
            Args::default(),
        )
        .await?)
    })
}

/// `plugins.platforms.photon.cli:gateway_setup`
fn gateway_setup(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "plugins.platforms.photon.cli:_cmd_setup",
            Args::new([call(
                world,
                "argparse:Namespace",
                Args::default()
                    .with("photon_command", text("setup"))
                    .with("project_name", Val::None)
                    .with("phone", Val::None)
                    .with("first_name", Val::None)
                    .with("last_name", Val::None)
                    .with("email", Val::None)
                    .with("no_browser", Val::Bool(false))
                    .with("skip_sidecar_install", Val::Bool(false)),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `plugins.platforms.photon.cli:_prompt`
fn prompt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prompt = locals.take("prompt");
        let secret = locals.take("secret");
        if !(world
            .is_true(&call(world, "sys:stdin.isatty", Args::default()).await?)
            .await?)
        {
            return Ok(text(""));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &if world.is_true(&secret).await? {
                            call(world, "getpass:getpass", Args::new([prompt.clone()])).await?
                        } else {
                            call(world, "builtins:input", Args::new([prompt.clone()])).await?
                        },
                        "strip",
                        Args::default(),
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
                    world.name("builtins:KeyboardInterrupt")?,
                    world.name("builtins:EOFError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    call(world, "builtins:print", Args::default()).await?;
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("plugins.platforms.photon.cli:register_cli", register_cli),
    code!("plugins.platforms.photon.cli:dispatch", dispatch),
    code!(
        "plugins.platforms.photon.cli:_run_device_login",
        run_device_login
    ),
    code!("plugins.platforms.photon.cli:_setup_token", setup_token),
    code!("plugins.platforms.photon.cli:_setup_project", setup_project),
    code!(
        "plugins.platforms.photon.cli:_setup_credentials",
        setup_credentials
    ),
    code!("plugins.platforms.photon.cli:_cmd_setup", cmd_setup),
    code!(
        "plugins.platforms.photon.cli:_lookup_imessage_line",
        lookup_imessage_line
    ),
    code!(
        "plugins.platforms.photon.cli:_wait_for_opt_in",
        wait_for_opt_in
    ),
    code!(
        "plugins.platforms.photon.cli:_autoconfigure_access",
        autoconfigure_access
    ),
    code!("plugins.platforms.photon.cli:_cmd_status", cmd_status),
    code!(
        "plugins.platforms.photon.cli:_telemetry_enabled",
        telemetry_enabled
    ),
    code!("plugins.platforms.photon.cli:_cmd_telemetry", cmd_telemetry),
    code!(
        "plugins.platforms.photon.cli:_install_sidecar",
        install_sidecar
    ),
    code!("plugins.platforms.photon.cli:<lambda>:401", lambda),
    code!("plugins.platforms.photon.cli:gateway_setup", gateway_setup),
    code!("plugins.platforms.photon.cli:_prompt", prompt),
];
