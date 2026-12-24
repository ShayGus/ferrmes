//! `hermes_cli.update_proxy_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.update_proxy_env:restore_user_proxy_env`
fn restore_user_proxy_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        let dotenv_published_values = Shared::of(
            world
                .look_up("hermes_cli.env_loader:dotenv_published_values")
                .await?,
        );
        let env = Shared::of(if environ.is_none() {
            world.look_up("os:environ").await?
        } else {
            environ.clone()
        });
        let users_dotenv_value = world.closure(
            "hermes_cli.update_proxy_env:restore_user_proxy_env.<locals>.users_dotenv_value",
            &[],
            restore_user_proxy_env_users_dotenv_value,
            vec![Param {
                name: "key",
                kind: "",
                default: None,
            }],
            &[
                ("dotenv_published_values", &dotenv_published_values),
                ("env", &env),
            ],
        );
        let mut key = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &env.get(),
                            "get",
                            Args::new([
                                world.look_up("hermes_cli.update_proxy_env:MARKER").await?,
                                text(""),
                            ]),
                        )
                        .await?,
                    "split",
                    Args::new([text(",")]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            key = thing_2;
            if (contains(
                world,
                &world
                    .look_up("hermes_cli.update_proxy_env:_ADDED_KEYS")
                    .await?,
                &key,
            )
            .await?)
                && !(world
                    .is_true(
                        &world
                            .call(&users_dotenv_value, "__call__", Args::new([key.clone()]))
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&env.get(), "pop", Args::new([key.clone(), Val::None]))
                    .await?;
            }
        }
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli.update_proxy_env:_NO_PROXY_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            key = thing_4;
            let saved = world
                .call(
                    &env.get(),
                    "pop",
                    Args::new([
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up("hermes_cli.update_proxy_env:SAVED_PREFIX")
                                .await?,
                            &key,
                        )
                        .await?,
                        Val::None,
                    ]),
                )
                .await?;
            if !saved.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(&users_dotenv_value, "__call__", Args::new([key.clone()]))
                            .await?,
                    )
                    .await?)
            {
                let new_5 = saved.clone();
                put_item(world, &env.get(), &key, new_5).await?;
            }
        }
        world
            .call(
                &env.get(),
                "pop",
                Args::new([
                    world.look_up("hermes_cli.update_proxy_env:MARKER").await?,
                    Val::None,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.update_proxy_env:restore_user_proxy_env.<locals>.users_dotenv_value`
fn restore_user_proxy_env_users_dotenv_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let dotenv_published_values = locals.shared("dotenv_published_values");
        let env = locals.shared("env");
        Ok(Val::Bool(
            (contains(world, &env.get(), &key).await?)
                && (contains(
                    world,
                    &world
                        .call(
                            &dotenv_published_values.get(),
                            "__call__",
                            Args::new([key.clone()]),
                        )
                        .await?,
                    &item(world, &env.get(), &key).await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.update_proxy_env:prefer_dotenv_proxy_env`
fn prefer_dotenv_proxy_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environ = locals.take("environ");
        let no_proxy_entries = world.look_up("agent.proxy_bypass:no_proxy_entries").await?;
        let dotenv_published_values = world
            .look_up("hermes_cli.env_loader:dotenv_published_values")
            .await?;
        let env = if environ.is_none() {
            world.look_up("os:environ").await?
        } else {
            environ.clone()
        };
        if !contains(
            world,
            &env,
            &world.look_up("hermes_cli.update_proxy_env:MARKER").await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("https_proxy"), text("http_proxy"), text("all_proxy")]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if world
                    .is_true(
                        &world
                            .call(
                                &dotenv_published_values,
                                "__call__",
                                Args::new([name.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            call(
                world,
                "hermes_cli.update_proxy_env:restore_user_proxy_env",
                Args::new([env.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let published = world
            .call(
                &dotenv_published_values,
                "__call__",
                Args::new([text("no_proxy")]),
            )
            .await?;
        let users = {
            let mut found_5 = None;
            let mut each_7 = Each::of(world, &env).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let key_2 = thing_8;
                if !((equal(
                    world,
                    &world.call(&key_2, "lower", Args::default()).await?,
                    &text("no_proxy"),
                )
                .await?)
                    && (contains(world, &published, &item(world, &env, &key_2).await?).await?))
                {
                    continue;
                }
                found_5 = Some(item(world, &env, &key_2).await?);
                break 'search_6;
            }
            match found_5 {
                Some(found_5) => found_5,
                None => Val::None,
            }
        };
        if users.is_none() {
            return Ok(Val::None);
        }
        if contains(
            world,
            &world
                .call(&no_proxy_entries, "__call__", Args::new([users.clone()]))
                .await?,
            &text("*"),
        )
        .await?
        {
            call(
                world,
                "hermes_cli.update_proxy_env:restore_user_proxy_env",
                Args::new([env.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let own = set(world, {
            let mut all_9 = Vec::new();
            let mut each_10 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.update_proxy_env:_NO_PROXY_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let key_2 = thing_11;
                let mut each_12 = Each::of(
                    world,
                    &world
                        .call(
                            &no_proxy_entries,
                            "__call__",
                            Args::new([world
                                .call(
                                    &env,
                                    "get",
                                    Args::new([
                                        op(
                                            world,
                                            Op::Add,
                                            &world
                                                .look_up("hermes_cli.update_proxy_env:SAVED_PREFIX")
                                                .await?,
                                            &key_2,
                                        )
                                        .await?,
                                        text(""),
                                    ]),
                                )
                                .await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let e = thing_13;
                    all_9.push(e.clone());
                }
            }
            all_9
        })
        .await?;
        let added = list({
            let mut all_14 = Vec::new();
            let mut each_15 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.update_proxy_env:_NO_PROXY_KEYS")
                    .await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let key_2 = thing_16;
                if !(!equal(
                    world,
                    &world
                        .call(&env, "get", Args::new([key_2.clone(), users.clone()]))
                        .await?,
                    &users,
                )
                .await?)
                {
                    continue;
                }
                let mut each_17 = Each::of(
                    world,
                    &world
                        .call(
                            &no_proxy_entries,
                            "__call__",
                            Args::new([item(world, &env, &key_2).await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_18) = each_17.next(world).await? {
                    let e = thing_18;
                    if !(!contains(world, &own, &e).await?) {
                        continue;
                    }
                    all_14.push(e.clone());
                }
            }
            all_14
        });
        let merged = world
            .call(
                &text(","),
                "join",
                Args::new([world
                    .call(
                        &world.name("builtins:dict")?,
                        "fromkeys",
                        Args::new([list({
                            let mut all_19 = Vec::new();
                            all_19.extend(
                                world
                                    .items(
                                        &world
                                            .call(
                                                &no_proxy_entries,
                                                "__call__",
                                                Args::new([users.clone()]),
                                            )
                                            .await?,
                                    )
                                    .await?,
                            );
                            all_19.extend(world.items(&added).await?);
                            all_19
                        })]),
                    )
                    .await?]),
            )
            .await?;
        let mut each_20 = Each::of(
            world,
            &world
                .look_up("hermes_cli.update_proxy_env:_NO_PROXY_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_21) = each_20.next(world).await? {
            let key = thing_21;
            if contains(world, &env, &key).await? {
                put_item(world, &env, &key, merged.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.update_proxy_env:restore_user_proxy_env",
        restore_user_proxy_env
    ),
    code!(
        "hermes_cli.update_proxy_env:restore_user_proxy_env.<locals>.users_dotenv_value",
        restore_user_proxy_env_users_dotenv_value
    ),
    code!(
        "hermes_cli.update_proxy_env:prefer_dotenv_proxy_env",
        prefer_dotenv_proxy_env
    ),
];
