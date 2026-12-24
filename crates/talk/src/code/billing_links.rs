//! `agent.billing_links` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.billing_links:BillingBlock.to_dict`
fn billing_block_to_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "agent.billing_links:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `agent.billing_links:is_nous_inference_route`
fn is_nous_inference_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        Ok({
            let first_2 = Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &{
                                        let first_3 = provider.clone();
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
                    &text("nous"),
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "agent.billing_links:base_url_host_matches",
                    Args::new([
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = base_url.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        text("inference-api.nousresearch.com"),
                    ]),
                )
                .await?
            }
        })
    })
}

/// `agent.billing_links:_nous_billing_url`
fn nous_billing_url(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let nous_portal_billing_url = world
                .look_up("hermes_cli.nous_account:nous_portal_billing_url")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&nous_portal_billing_url, "__call__", Args::new([Val::None]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text(
                        "https://portal.nousresearch.com/billing",
                    )));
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

/// `agent.billing_links:_resolve_provider_link`
fn resolve_provider_link(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slug = locals.take("slug");
        let base_url = locals.take("base_url");
        let base = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = base_url.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let hit = {
            let first_10 = world
                .call(
                    &world.look_up("agent.billing_links:_BY_SLUG").await?,
                    "get",
                    Args::new([slug.clone()]),
                )
                .await?;
            if world.is_true(&first_10).await? {
                first_10
            } else {
                {
                    let mut found_2 = None;
                    let mut each_4 = Each::of(
                        world,
                        &world.look_up("agent.billing_links:_PROVIDERS").await?,
                    )
                    .await?;
                    'search_3: while let Some(thing_5) = each_4.next(world).await? {
                        let p = thing_5;
                        if !({
                            let mut found_6 = false;
                            let mut each_8 =
                                Each::of(world, &world.get(&p, "hosts").await?).await?;
                            'search_7: while let Some(thing_9) = each_8.next(world).await? {
                                let host = thing_9;
                                if (world
                                    .is_true(
                                        &call(
                                            world,
                                            "agent.billing_links:base_url_host_matches",
                                            Args::new([base.clone(), host.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?)
                                {
                                    found_6 = true;
                                    break 'search_7;
                                }
                            }
                            found_6
                        }) {
                            continue;
                        }
                        found_2 = Some(p.clone());
                        break 'search_3;
                    }
                    match found_2 {
                        Some(found_2) => found_2,
                        None => Val::None,
                    }
                }
            }
        };
        if world.is_true(&hit).await? {
            return Ok(Val::tuple([
                world.get(&hit, "label").await?,
                world.get(&hit, "url").await?,
            ]));
        }
        Ok(Val::tuple([
            {
                let first_11 = world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .call(
                                                &slug,
                                                "replace",
                                                Args::new([text("_"), text(" ")]),
                                            )
                                            .await?,
                                        "replace",
                                        Args::new([text("-"), text(" ")]),
                                    )
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "title",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    text("your provider")
                }
            },
            Val::None,
        ]))
    })
}

/// `agent.billing_links:build_billing_block`
fn build_billing_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let mut model = locals.take("model");
        let message = locals.take("message");
        let slug = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider.clone();
                            if world.is_true(&first_1).await? {
                                first_1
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
            .await?;
        model = world
            .call(
                &{
                    let first_2 = model.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "agent.billing_links:is_nous_inference_route",
                    Args::new([slug.clone(), base_url.clone()]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "agent.billing_links:BillingBlock",
                Args::new([
                    {
                        let first_3 = slug.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("nous")
                        }
                    },
                    text("Nous Portal"),
                    model.clone(),
                    call(
                        world,
                        "agent.billing_links:_nous_billing_url",
                        Args::default(),
                    )
                    .await?,
                    Val::Bool(true),
                    {
                        let first_4 = message.clone();
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                ]),
            )
            .await;
        }
        let [part_5, part_6] = unpack(
            world,
            &call(
                world,
                "agent.billing_links:_resolve_provider_link",
                Args::new([slug.clone(), base_url.clone()]),
            )
            .await?,
        )
        .await?;
        let label = part_5;
        let url = part_6;
        call(
            world,
            "agent.billing_links:BillingBlock",
            Args::new([
                slug.clone(),
                label.clone(),
                model.clone(),
                url.clone(),
                Val::Bool(false),
                {
                    let first_7 = message.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        text("")
                    }
                },
            ]),
        )
        .await
    })
}

/// `agent.billing_links:format_provider_billing_guidance`
fn format_provider_billing_guidance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let model = locals.take("model");
        let slug = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider.clone();
                            if world.is_true(&first_1).await? {
                                first_1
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
            .await?;
        let model_label = {
            let first_2 = world
                .call(
                    &{
                        let first_3 = model.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("the selected model")
            }
        };
        if contains(
            world,
            &Val::tuple([text("google-ai-ultra"), text("google-account")]),
            &slug,
        )
        .await?
        {
            return world.call(&text("\n"), "join", Args::new([list(vec![{ let mut shown_4 = String::new();
shown_4.push_str("A Google AI Ultra plan is required to use ");
shown_4 += &shown(world, &model_label, ' ', "").await?;
shown_4.push_str(" with your Google Account.");
Val::from(shown_4) }, text("Upgrade at https://ai.dev/ultra, or switch to a Gemini API key or another provider with /model <model> --provider <provider>.")])])).await;
        }
        let link = call(
            world,
            "agent.billing_links:build_billing_block",
            Args::default()
                .with("provider", provider.clone())
                .with("base_url", base_url.clone())
                .with("model", model.clone()),
        )
        .await?;
        let provider_label = {
            let first_7 = world.get(&link, "provider_label").await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_5 = world
                        .call(
                            &{
                                let first_6 = provider.clone();
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        text("the selected provider")
                    }
                }
            }
        };
        world.call(&text("\n"), "join", Args::new([list({ let mut all_8 = Vec::new();
all_8.push({ let mut shown_9 = String::new();
shown_9 += &shown(world, &provider_label, ' ', "").await?;
shown_9.push_str(" reported that billing, credits, or account entitlement is exhausted for ");
shown_9 += &shown(world, &model_label, ' ', "").await?;
shown_9.push_str(".");
Val::from(shown_9) });
all_8.push(text("Add credits or update billing with that provider, then retry."));
all_8.extend(world.items(&if world.is_true(&world.get(&link, "billing_url").await?).await? { list(vec![{ let mut shown_10 = String::new();
shown_10 += &shown(world, &provider_label, ' ', "").await?;
shown_10.push_str(" billing: ");
shown_10 += &shown(world, &world.get(&link, "billing_url").await?, ' ', "").await?;
Val::from(shown_10) }]) } else { list(vec![]) }).await?);
all_8.push(text("You can switch providers temporarily with /model <model> --provider <provider>."));
all_8 })])).await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.billing_links:BillingBlock.to_dict",
        billing_block_to_dict
    ),
    code!(
        "agent.billing_links:is_nous_inference_route",
        is_nous_inference_route
    ),
    code!("agent.billing_links:_nous_billing_url", nous_billing_url),
    code!(
        "agent.billing_links:_resolve_provider_link",
        resolve_provider_link
    ),
    code!(
        "agent.billing_links:build_billing_block",
        build_billing_block
    ),
    code!(
        "agent.billing_links:format_provider_billing_guidance",
        format_provider_billing_guidance
    ),
];
