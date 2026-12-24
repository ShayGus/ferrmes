use super::NAMES;
use crate::{
    client::{Core, Settings, intents},
    gateway::Event,
    http::Options,
    send::{AllowedMentions, Notify},
    testing::{Reply, Server},
};
use ferrmes_objects::{Args, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// A function that only remembers its arguments.
#[derive(Default)]
struct Ear(Mutex<Vec<Args>>);

impl Ear {
    /// The first argument of the last call. A listener is a task of its own.
    async fn wait(&self) -> Val {
        let call = async {
            loop {
                let call = self.0.lock().unwrap().pop();
                match call {
                    Some(mut call) => return call.items.remove(0),
                    None => tokio::task::yield_now().await,
                }
            }
        };
        let limit = std::time::Duration::from_secs(5);
        tokio::time::timeout(limit, call).await.unwrap()
    }
}

impl Object for Ear {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        self.0.lock().unwrap().push(args);
        Box::pin(async { Ok(Val::None) })
    }
}

struct Setup {
    world: World,
    bot: Val,
    server: Server,
}

impl Setup {
    /// A bot that is in one server, with a false Discord behind it.
    async fn start() -> Self {
        let server = Server::start(|line, _| match line {
            "POST /channels/20/messages" => Reply::json(
                200,
                &message(
                    "900",
                    "sent",
                    &json!({"id": "1", "username": "bot", "bot": true}),
                ),
            ),
            _ => Reply::json(200, &json!({})),
        })
        .await;
        let world = World::new(NAMES.iter().copied());
        let settings = Settings {
            intents: intents::DEFAULT | intents::MEMBERS | intents::MESSAGE_CONTENT,
            allowed_mentions: Some(AllowedMentions {
                everyone: Some(false),
                roles: Some(Notify::All(false)),
                users: Some(Notify::All(true)),
                replied_user: Some(true),
            }),
            http: Options {
                api: server.address.clone(),
                ..Options::default()
            },
            ..Settings::default()
        };
        let bot = Val::Object(Core::new(settings).unwrap());
        let this = Self { world, bot, server };
        this.take("READY", json!({"user": {"id": "1", "username": "bot", "bot": true}, "application": {"id": "2"}, "guilds": [{"id": "10", "unavailable": true}]})).await;
        this.take("GUILD_CREATE", json!({"id": "10", "name": "Home", "member_count": 2, "roles": [{"id": "10", "name": "@everyone", "position": 0}, {"id": "12", "name": "team", "position": 1}],
            "channels": [{"id": "20", "type": 0, "name": "general", "topic": "talk"}, {"id": "21", "type": 15, "name": "ideas"}],
            "threads": [{"id": "30", "type": 11, "name": "old", "parent_id": "20", "owner_id": "5", "thread_metadata": {"archived": false, "auto_archive_duration": 60}}],
            "members": [{"user": {"id": "5", "username": "ann", "global_name": "Ann"}, "roles": ["12"], "nick": "Annie"}], "voice_states": []})).await;
        this
    }

    async fn take(&self, name: &str, data: Value) {
        let event = Event {
            name: name.to_owned(),
            data,
        };
        self.bot.as_object::<Core>().unwrap().take(&event).await;
    }

    async fn call(&self, object: &Val, name: &str, args: Args) -> Val {
        let work = self.world.call(object, name, args).await.unwrap();
        self.world.wait(work).await.unwrap()
    }

    /// A field behind some names, such as `channel.name`.
    fn get(object: &Val, path: &str) -> Val {
        path.split('.')
            .fold(object.clone(), |object, name| match object {
                Val::Object(object) => object.get(name).unwrap_or_else(|| panic!("no {name}")),
                _ => panic!("no object for {name}"),
            })
    }
}

fn message(id: &str, content: &str, author: &Value) -> Value {
    json!({"id": id, "channel_id": "20", "content": content, "author": author, "type": 0, "mentions": [], "mention_roles": [],
        "attachments": [], "embeds": [], "timestamp": "2026-01-02T03:04:05.678000+00:00", "edited_timestamp": null, "pinned": false,
        "mention_everyone": false, "tts": false})
}

#[tokio::test]
async fn a_message_comes_in_and_the_answer_goes_out() {
    let bot = Setup::start().await;
    let ear = Arc::new(Ear::default());
    let function = Val::Object(Arc::clone(&ear) as Arc<dyn Object>);
    bot.call(
        &bot.bot,
        "add_listener",
        Args::new([function, "on_message".into()]),
    )
    .await;
    let mut data = message(
        "800",
        "hi <@100000000000000005>",
        &json!({"id": "5", "username": "ann", "global_name": "Ann"}),
    );
    data["guild_id"] = "10".into();
    data["member"] = json!({"roles": ["12"], "nick": "Annie"});
    bot.take("MESSAGE_CREATE", data).await;
    let heard = ear.wait().await;
    let texts = [
        "content",
        "clean_content",
        "author.display_name",
        "author.name",
        "channel.name",
        "guild.name",
        "channel.guild.name",
        "channel.topic",
    ];
    let texts = texts.map(|path| Setup::get(&heard, path).to_text());
    assert_eq!(
        texts,
        [
            "hi <@100000000000000005>",
            "hi @deleted-user",
            "Annie",
            "ann",
            "general",
            "Home",
            "Home",
            "talk"
        ]
    );
    assert!(
        bot.world
            .is_a(&Setup::get(&heard, "channel"), "discord.abc:Messageable")
    );
    assert_eq!(Setup::get(&heard, "type").to_text(), "MessageType.default");
    assert_eq!(Setup::get(&heard, "channel.type").to_text(), "text");

    let reference = bot
        .call(
            &heard,
            "to_reference",
            Args::default().with("fail_if_not_exists", false),
        )
        .await;
    let embed = bot
        .world
        .run(
            &bot.world.name("discord:Embed").unwrap(),
            Args::default().with("title", "T"),
        )
        .await
        .unwrap();
    let args = Args::default()
        .with("content", "yes")
        .with("reference", reference)
        .with("embed", embed);
    let sent = bot.call(&Setup::get(&heard, "channel"), "send", args).await;
    assert_eq!(Setup::get(&sent, "id").int(), Some(900));
    let request = bot.server.seen().pop().unwrap();
    let mut body: Value = serde_json::from_slice(&request.body).unwrap();
    assert!(body["nonce"].take().is_string());
    let wanted = json!({"embeds": [{"flags": 0, "type": "rich", "title": "T"}], "content": "yes", "components": [], "nonce": null, "enforce_nonce": true,
        "message_reference": {"type": 0, "message_id": 800, "channel_id": 20, "guild_id": 10, "fail_if_not_exists": false}, "tts": false,
        "allowed_mentions": {"replied_user": true, "parse": ["users"]}});
    assert_eq!(body, wanted);
}

#[tokio::test]
async fn a_thread_knows_its_channel() {
    let bot = Setup::start().await;
    let thread = bot
        .call(&bot.bot, "get_channel", Args::new([30.into()]))
        .await;
    assert!(
        bot.world.is_a(&thread, "discord:Thread")
            && !bot.world.is_a(&thread, "discord:TextChannel")
    );
    assert_eq!(Setup::get(&thread, "parent.name").to_text(), "general");
    assert_eq!(Setup::get(&thread, "owner_id").int(), Some(5));
    let forum = bot
        .call(&bot.bot, "get_channel", Args::new([21.into()]))
        .await;
    let Val::Object(forum) = &forum else {
        unreachable!()
    };
    assert!(!forum.has("send") && forum.has("create_thread"));
}
