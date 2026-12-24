//! A small agent in Python (`python/small_agent.py`), and a store that uses it.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use ferrmes_agent::{Agent, launch::run_script};
use ferrmes_objects::{Args, CONTEXT_NAMES, Error, Names, Native, Result, Val, World};
use serde_json::json;
use tokio::runtime::Runtime;

static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());

const NAMES: Names = &[
    (
        "ferrmes.test:keep",
        Native::Function(|args, world| {
            Box::pin(async move { ask(world, "keep", args.items).await })
        }),
    ),
    (
        "ferrmes.test:hear",
        Native::Function(|args, _| {
            Box::pin(async move {
                HEARD.lock().unwrap().push(args.text(0, "word")?.to_owned());
                Ok("heard".into())
            })
        }),
    ),
    (
        "ferrmes.test:answer_later",
        Native::Function(|args, world| {
            let question = args.items[0].to_text();
            Box::pin(async move {
                Ok(world.later(async move {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    Ok(format!("{question} yes").into())
                }))
            })
        }),
    ),
    (
        // `async with lock: return await asyncio.gather(work(), work())`
        "ferrmes.test:two_in_a_lock",
        Native::Function(|args, world| {
            let (world, lock, work) = (world.clone(), args.items[0].clone(), args.items[1].clone());
            Box::pin(async move {
                Ok(world.clone().later(async move {
                    let enter = world.call(&lock, "__aenter__", Args::default()).await?;
                    world.wait(enter).await?;
                    let tasks = [(); 2].map(|()| {
                        let (world, work) = (world.clone(), work.clone());
                        world.clone().start(async move {
                            let work = world.call(&work, "__call__", Args::default()).await?;
                            world.wait(work).await
                        })
                    });
                    let mut answers: Vec<Result> = Vec::new();
                    for task in tasks {
                        if answers.iter().any(Result::is_err) {
                            world.call(&task, "cancel", Args::default()).await?;
                        }
                        answers.push(world.wait(task).await);
                    }
                    let nothing = Args::new([Val::None, Val::None, Val::None]);
                    let leave = world.call(&lock, "__aexit__", nothing).await?;
                    world.wait(leave).await?;
                    answers.into_iter().collect()
                }))
            })
        }),
    ),
    (
        "ferrmes.test:down",
        Native::Function(|args, world| {
            Box::pin(async move {
                let depth = args.items[0].int().unwrap_or_default();
                if depth == 0 {
                    return Ok(0.into());
                }
                let own = world.name("ferrmes.test:down")?;
                let next = Args::new([(depth - 1).into(), own]);
                let below = world.call(&args.items[1], "__call__", next).await?;
                Ok((below.int().unwrap_or_default() + 1).into())
            })
        }),
    ),
    (
        "plugins.platforms.test.adapter:TestAdapter",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move { Ok(format!("app {}", args.items[0].repr()).into()) })
            },
        },
    ),
    (
        "ferrmes.test:lose",
        Native::Function(|_, _| Box::pin(async { Err(Error::new("builtins:KeyError", "lost")) })),
    ),
];

/// Runs work on the event loop of a store that has the small agent.
fn with_agent<W: Future<Output = Result> + Send + 'static>(work: impl FnOnce(World) -> W) -> Val {
    let world = World::new(
        ferrmes_agent::NAMES
            .iter()
            .chain(ferrmes_stdlib::NAMES)
            .copied()
            .chain([CONTEXT_NAMES, NAMES]),
    );
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/python");
    let agent = Agent::new(move || {
        let mut launch = run_script("python3", &folder);
        launch.command.env("PYTHONPATH", &folder);
        Ok(launch)
    });
    world.connect(Arc::new(agent));
    let work = work(world.clone());
    let work = async move {
        tokio::time::timeout(Duration::from_secs(20), work)
            .await
            .unwrap_or_else(|_| Err(Error::new("test:TooLate", "the line does not answer")))
    };
    world.block_on(&Runtime::new().unwrap(), work).unwrap()
}

async fn ask(world: &World, name: &str, args: impl IntoIterator<Item = Val>) -> Result {
    let function = world.look_up(&format!("small_agent:{name}")).await?;
    world.run(&function, Args::new(args)).await
}

#[test]
fn an_agent_answers_and_streams() {
    let result = with_agent(|world| async move {
        let hear = world.name("ferrmes.test:hear")?;
        let agent = ask(&world, "Agent", ["Ada".into(), hear]).await?;
        assert_eq!(world.get(&agent, "name").await?.to_text(), "Ada");
        assert!(ask(&world, "is_agent", [agent.clone()]).await?.is_true());
        world
            .call(&agent, "talk", Args::new(["one two".into()]))
            .await
    });
    // Another test of this file can say something at the same time.
    let heard = HEARD.lock().unwrap().clone();
    let heard: Vec<_> = heard.iter().filter(|word| !word.contains(' ')).collect();
    assert_eq!(heard, ["one", "two"]);
    let Val::Object(answer) = result else {
        panic!()
    };
    assert_eq!(answer.class(), "small_agent:Answer");
    assert_eq!(answer.get("text").unwrap().to_text(), "ONE TWO");
}

#[test]
fn both_sides_call_each_other_in_a_call() {
    let result = with_agent(|world| async move {
        let down = world.name("ferrmes.test:down")?;
        ask(&world, "nested", [6.into(), down]).await
    });
    assert_eq!(result.repr(), "6");
}

#[test]
fn an_async_function_waits_and_ends_early() {
    let steps = with_agent(|world| async move {
        let agent = ask(&world, "Agent", ["Ada".into()]).await?;
        let later = world.name("ferrmes.test:answer_later")?;
        let work = world.call(&agent, "ask", Args::new([later])).await?;
        assert_eq!(world.wait(work).await?.to_text(), "may I? yes");
        let work = world.call(&agent, "think", Args::new([60.into()])).await?;
        let wait_for = world.name("asyncio:wait_for")?;
        let ended = world.run(&wait_for, Args::new([work, 0.2.into()])).await;
        assert_eq!(ended.unwrap_err().class(), "builtins:TimeoutError");
        world.look_up("small_agent:steps").await
    });
    assert_eq!(steps.repr(), "['begin', 'cancelled']");
}

#[test]
fn an_error_stays_the_same_one() {
    let result = with_agent(|world| async move {
        let agent = ask(&world, "Agent", ["Ada".into()]).await?;
        let error = world
            .call(&agent, "refuse", Args::default())
            .await
            .unwrap_err();
        assert_eq!(error.class(), "small_agent:Refused");
        assert_eq!(error.text(), "refused: no");
        assert!(world.is_a(&error.clone().into(), "builtins:Exception"));
        let reason = ask(&world, "raise_again", [error.into()]).await?;
        assert_eq!(reason.to_text(), "no");
        ask(&world, "call_and_catch", [world.name("ferrmes.test:lose")?]).await
    });
    assert_eq!(result.to_text(), "caught 'lost'");
}

#[test]
fn python_can_copy_an_object_of_rust() {
    let words = with_agent(|world| async move {
        let space = world.name("types:SimpleNamespace")?;
        let args = Args::new([]).with("word", "old");
        let thing = world.call(&space, "__call__", args).await?;
        ask(&world, "copy_of", [thing]).await
    });
    assert_eq!(words.repr(), "['old', 'new']");
}

#[test]
fn a_function_changes_a_list_of_the_caller() {
    let items = with_agent(|world| async move {
        let items: Val = [1, 2, 3].into_iter().collect();
        let parts: Val = [("old", 1)].into_iter().collect();
        let count = ask(&world, "add_to", [items.clone(), parts.clone()]).await?;
        assert_eq!(count.repr(), "4");
        Ok(Val::tuple([items, parts]))
    });
    assert_eq!(items.repr(), "([1, 2, 3, 4], {'old': 1, 'new': [1]})");
}

#[test]
fn plain_values_of_a_library_have_a_copy_on_each_side() {
    let texts = with_agent(|world| async move {
        let make = async |class: &str, args: Vec<Val>, named: Vec<(String, Val)>| {
            let class = world.name(class)?;
            let args = Args { items: args, named };
            world.call(&class, "__call__", args).await
        };
        let zone = make("zoneinfo:ZoneInfo", vec!["Europe/Berlin".into()], vec![]).await?;
        let parts = [2026, 10, 24, 12].map(Val::from).to_vec();
        let named = vec![("tzinfo".to_owned(), zone.clone())];
        let time = make("datetime:datetime", parts, named).await?;
        let day = make("datetime:timedelta", vec![1.into()], vec![]).await?;
        let fixed = make("datetime:timezone", vec![day.clone()], vec![]).await;
        assert!(fixed.is_err(), "a day is too long for a zone");
        let hours = vec![0.into(), 7200.into()];
        let hours = make("datetime:timedelta", hours, vec![]).await?;
        let fixed = make("datetime:timezone", vec![hours, "here".into()], vec![]).await?;
        let zones = Val::tuple([zone, fixed]);
        let values = ask(&world, "later", [time, day, zones]).await?;
        let values = world.items(&values).await?;
        assert_eq!(world.class_of(&values[0]), "datetime:datetime");
        Ok(values.iter().map(|value| Val::from(value.repr())).collect())
    });
    let texts = texts.repr().replace('\\', "");
    for part in [
        "datetime.datetime(2026, 10, 25, 12, 0, tzinfo=zoneinfo.ZoneInfo(key='Europe/Berlin'))",
        "datetime.timedelta(days=1)",
        "datetime.date(2026, 10, 24)",
        "datetime.time(12, 0, tzinfo=zoneinfo.ZoneInfo(key='Europe/Berlin'))",
        "datetime.timezone(datetime.timedelta(seconds=7200), 'here')",
    ] {
        assert!(texts.contains(part), "{part} is not in {texts}");
    }
}

#[test]
fn a_scope_sets_a_variable_until_its_end() {
    let steps = with_agent(|world| async move {
        let scope = ask(&world, "scope", ["a".into()]).await?;
        world.call(&scope, "__enter__", Args::default()).await?;
        assert_eq!(ask(&world, "own", []).await?.to_text(), "a");
        // A new task has a copy of the variables.
        let own = world.clone();
        let task = world.start(async move { ask(&own, "own", []).await });
        assert_eq!(world.wait(task).await?.to_text(), "a");
        let args = Args::new([Val::None, Val::None, Val::None]);
        world.call(&scope, "__exit__", args).await?;
        assert_eq!(ask(&world, "own", []).await?.to_text(), "none");
        world.look_up("small_agent:steps").await
    });
    assert_eq!(steps.repr(), "['enter a True', 'exit a']");
}

#[test]
fn both_sides_have_the_variables_of_a_chat() {
    let key = with_agent(|world| async move {
        assert_eq!(ask(&world, "key", []).await?.to_text(), "unset");
        let variable = world
            .look_up("gateway.session_context:_SESSION_KEY")
            .await?;
        let token = world
            .call(&variable, "set", Args::new(["chat 1".into()]))
            .await?;
        assert_eq!(ask(&world, "key", []).await?.to_text(), "chat 1");
        world.call(&variable, "reset", Args::new([token])).await?;
        assert_eq!(ask(&world, "key", []).await?.to_text(), "unset");
        ask(&world, "set_key", ["chat 2".into()]).await?;
        world.call(&variable, "get", Args::default()).await
    });
    assert_eq!(key.to_text(), "chat 2");
}

#[test]
fn python_makes_a_chat_app_of_rust() {
    let app = with_agent(|world| async move {
        let class = world.name("plugins.platforms.test.adapter:TestAdapter")?;
        ask(&world, "make", [class, 5.into()]).await
    });
    assert_eq!(app.repr(), "[True, 'app 5']");
}

#[test]
fn a_thread_of_python_calls_rust() {
    let answers = with_agent(|world| async move {
        let hear = world.name("ferrmes.test:hear")?;
        ask(&world, "in_a_thread", [hear]).await
    });
    assert_eq!(answers.repr(), "['heard']");
}

#[test]
fn an_object_of_python_works_like_one_of_the_store() {
    let result = with_agent(|world| async move {
        let basket = ask(&world, "Basket", []).await?;
        assert!(!world.is_true(&basket).await?);
        world
            .set(
                &basket,
                "content",
                ["pear", "plum"].map(Val::from).into_iter().collect(),
            )
            .await?;
        assert!(world.is_true(&basket).await?);
        assert_eq!(world.text(&basket).await?, "basket of 2");
        Ok(world.items(&basket).await?.into_iter().collect())
    });
    assert_eq!(result.repr(), "['pear', 'plum']");
}

#[test]
fn a_question_goes_back_to_the_same_thread_of_python() {
    let kept = with_agent(|world| async move {
        let keep = world.name("ferrmes.test:keep")?;
        ask(&world, "keep_in_a_thread", [keep]).await
    });
    assert_eq!(kept.to_json(), Some(json!([true, "before"])));
}

#[test]
fn a_thread_of_python_can_have_its_own_event_loop() {
    let answers = with_agent(|world| async move {
        let locked = world.name("ferrmes.test:two_in_a_lock")?;
        ask(&world, "on_its_own_loop", [locked]).await
    });
    assert_eq!(
        answers.to_json(),
        Some(json!([true, false, true, "cancelled"]))
    );
}

#[test]
fn a_thread_forgets_a_turn() {
    let result = with_agent(|world| async move {
        let keep = |value: &'static str| {
            let world = world.clone();
            async move { ask(&world, "keep", [value.into()]).await }
        };
        let first = world.new_thread();
        let number = first.number();
        let mut kept = Vec::new();
        for value in ["one", "two"] {
            kept.push(world.on_thread(number, keep(value)).await?);
        }
        let forget = world.name("gateway.turn_thread_reset:reset_reused_thread_state")?;
        world
            .on_thread(number, world.run(&forget, Args::default()))
            .await?;
        kept.push(world.on_thread(number, keep("three")).await?);
        drop(first);
        // The thread of Python makes itself clean at its end. Then a later one gets it again.
        let same = kept[0].to_json().unwrap()[0].clone();
        let last = loop {
            let next = world.new_thread();
            let last = world.on_thread(next.number(), keep("four")).await?;
            if last.to_json().unwrap()[0] == same {
                break last;
            }
        };
        kept.push(last);
        Ok(kept.into_iter().collect())
    });
    let kept = result.to_json().unwrap();
    let before: Vec<_> = kept
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| &answer[1])
        .collect();
    assert_eq!(
        before,
        [&json!(null), &json!("one"), &json!(null), &json!(null)]
    );
}
