//! A plugin of a person, with a hook, a command and a chat app, in the agent program.

use std::{fs, time::Duration};

use ferrmes_objects::{Args, Error, Native, Result};
use serde_json::{Value, json};

use tracing_subscriber::EnvFilter;

use super::{turn::Home, *};

const PLUGIN: &str = r#"
from gateway.config import Platform
from gateway.platforms.base import BasePlatformAdapter, MessageEvent, MessageType, SendResult


class MyChat(BasePlatformAdapter):
    def __init__(self, config):
        super().__init__(config=config, platform=Platform("mychat"))
        self.sent = []

    async def connect(self, *, is_reconnect=False):
        self._mark_connected()
        return True

    async def disconnect(self):
        self._mark_disconnected()

    async def send(self, chat_id, content, reply_to=None, metadata=None):
        self.sent.append([chat_id, content, reply_to])
        return SendResult(success=True, message_id=str(len(self.sent)))

    async def get_chat_info(self, chat_id):
        return {"name": "Room", "type": "dm"}

    async def arrive(self, text):
        source = self.build_source(chat_id="9", chat_type="dm", user_id="1", user_name="Ada")
        await self.handle_message(MessageEvent(text=text, message_type=MessageType.TEXT, source=source, message_id="7"))


def look(event, **_):
    return {"action": "rewrite", "text": f"{event.text} from {event.source.user_name}"}


def register(ctx):
    ctx.register_hook("pre_gateway_dispatch", look)
    ctx.register_command("greet", lambda text: f"Hello {text}", description="Says hello")
    ctx.register_platform("mychat", "My Chat", MyChat, lambda: True)
"#;

const NAMES: Names = &[(
    "ferrmes.test:answer",
    Native::Function(|args, world| {
        Box::pin(async move {
            let own = world.clone();
            Ok(world.later(async move {
                let text = own.get(&args.items[0], "text").await?;
                Ok(format!("You said {}", own.text(&text).await?).into())
            }))
        })
    }),
)];

/// Runs work with a home that has the plugin. The model gives these replies.
fn with_plugin<W: Future<Output = Result> + Send + 'static>(
    replies: &Value,
    work: impl FnOnce(World) -> W + Send + 'static,
) -> Val {
    show_log();
    let home = Home::new(replies);
    let folder = home.folder.path().join("plugins/mine");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plugin.yaml"), "name: mine\nversion: 1.0.0\n").unwrap();
    fs::write(folder.join("__init__.py"), PLUGIN).unwrap();
    let settings = home.folder.path().join("config.yaml");
    let text = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, text + "plugins:\n  enabled: [mine]\n").unwrap();
    let world = World::with_rules(names().chain([NAMES]), pieces::with_helpers(), environ::get);
    world.connect(Arc::new(home.agent()));
    let own = world.clone();
    let start = async move {
        run(&own, "hermes_cli.plugins:discover_plugins", Args::default()).await?;
        work(own).await
    };
    let work = async move {
        tokio::time::timeout(Duration::from_secs(60), start)
            .await
            .unwrap_or_else(|_| Err(Error::new("test:TooLate", "the plugin does not answer")))
    };
    world.block_on(&Runtime::new().unwrap(), work).unwrap()
}

/// Shows what the store does when `FERRMES_LOG` asks for it, as in the program.
pub(super) fn show_log() {
    let filter = EnvFilter::from_env("FERRMES_LOG");
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    log.with_writer(std::io::stderr).try_init().ok();
}

async fn run(world: &World, name: &str, args: Args) -> Result {
    let function = world.look_up(name).await?;
    world.run(&function, args).await
}

#[test]
#[ignore = "needs the Hermes of test-kit/make_env.sh"]
fn a_chat_app_of_a_person_answers() {
    let result = with_plugin(&json!([]), |world| async move {
        let registry = world.name("gateway.platform_registry:platform_registry")?;
        let config = run(
            &world,
            "gateway.config:PlatformConfig",
            Args::default().with("enabled", true),
        )
        .await?;
        let args = Args::new(["mychat".into(), config]);
        let chat = world.call(&registry, "create_adapter", args).await?;
        let base = world.name("gateway.platforms.base:BasePlatformAdapter")?;
        assert!(world.is_instance(&chat, &base).await?);
        let platform = world.get(&chat, "platform").await?;
        assert_eq!(platform.repr(), "<Platform.MYCHAT: 'mychat'>");
        let answer = world.name("ferrmes.test:answer")?;
        world
            .call(&chat, "set_message_handler", Args::new([answer]))
            .await?;
        let is_there = world.call(&chat, "connect", Args::default()).await?;
        assert!(world.wait(is_there).await?.is_true());
        let work = world
            .call(&chat, "arrive", Args::new(["hi".into()]))
            .await?;
        world.wait(work).await?;
        loop {
            let sent = world.get(&chat, "sent").await?;
            if world.is_true(&sent).await? {
                return Ok(sent);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    assert_eq!(result.to_json(), Some(json!([["9", "You said hi", "7"]])));
}

#[test]
#[ignore = "needs the Hermes of test-kit/make_env.sh"]
fn a_hook_and_a_command_of_a_person_answer() {
    let result = with_plugin(&json!([]), |world| async move {
        let source = Args::default()
            .with("platform", world.name("gateway.config:Platform.TELEGRAM")?)
            .with("chat_id", "5")
            .with("user_name", "Ada");
        let source = run(&world, "gateway.session:SessionSource", source).await?;
        let event = Args::default().with("text", "hi").with("source", source);
        let event = run(&world, "gateway.platforms.base:MessageEvent", event).await?;
        let hook = Args::new(["pre_gateway_dispatch".into()]).with("event", event);
        let answers = run(&world, "hermes_cli.plugins:invoke_hook", hook).await?;
        let name = Args::new(["greet".into()]);
        let greet = run(
            &world,
            "hermes_cli.plugins:get_plugin_command_handler",
            name,
        )
        .await?;
        let greeting = world.run(&greet, Args::new(["Bob".into()])).await?;
        Ok([answers, greeting].into_iter().collect())
    });
    let expected = json!([[{"action": "rewrite", "text": "hi from Ada"}], "Hello Bob"]);
    assert_eq!(result.to_json(), Some(expected));
}

#[test]
#[ignore = "needs the Hermes of test-kit/make_env.sh"]
fn a_message_goes_to_the_agent_and_back() {
    let replies = json!([["text", "Good morning"]]);
    let result = with_plugin(&replies, |world| async move {
        let config = run(
            &world,
            "gateway.config:load_gateway_config",
            Args::default(),
        )
        .await?;
        let runner = run(
            &world,
            "gateway.run:GatewayRunner",
            Args::new([config.clone()]),
        )
        .await?;
        let platform = Args::new(["mychat".into()]);
        let platform = run(&world, "gateway.config:Platform", platform).await?;
        let own = run(
            &world,
            "gateway.config:PlatformConfig",
            Args::default().with("enabled", true),
        )
        .await?;
        let args = Args::new([platform.clone(), own]);
        let chat = world.call(&runner, "_create_adapter", args).await?;
        let args = Args::new([chat.clone()]);
        world.call(&runner, "_wire_adapter_handlers", args).await?;
        let all = world.get(&runner, "adapters").await?;
        let args = Args::new([platform, chat.clone()]);
        world.call(&all, "__setitem__", args).await?;
        let is_there = world.call(&chat, "connect", Args::default()).await?;
        assert!(world.wait(is_there).await?.is_true());
        let work = world
            .call(&chat, "arrive", Args::new(["Hello one".into()]))
            .await?;
        world.wait(work).await?;
        loop {
            let sent = world.get(&chat, "sent").await?;
            if world.is_true(&sent).await? {
                return Ok(sent);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    });
    assert_eq!(result.to_json(), Some(json!([["9", "Good morning", "7"]])));
}
