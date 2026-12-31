//! What `/context` tells about a chat of this gateway.

use ferrmes_prompt::{
    ContextChat, ContextPage, LiveContext, PromptCache, WindowSource, build_system_prompt,
    context_answer,
};
use ferrmes_tools::final_answer::is_local_endpoint;
use ferrmes_types::StoredMessage;
use serde_json::{Value, value::to_raw_value};

use super::{ChatAgent, Pin, name_of, prompt};
use crate::gateway::{config::Route, rpc::Answer, session::Part, usage::ContextUsage};

/// The size of the window of a model that nobody knows, as in Hermes.
pub(in crate::gateway) const UNKNOWN_WINDOW: u64 = 256_000;

pub(in crate::gateway) struct ForContext<'a> {
    pub(in crate::gateway) agent: Option<&'a ChatAgent>,
    pub(in crate::gateway) part: Part,
    pub(in crate::gateway) route: Option<&'a Route>,
    /// `None` if the file cannot be read.
    pub(in crate::gateway) messages: Option<&'a [StoredMessage]>,
    /// `None` before the first turn in this gateway.
    pub(in crate::gateway) usage: Option<ContextUsage>,
}

impl ForContext<'_> {
    /// The answer to `/context`. It reads files.
    pub(in crate::gateway) fn answer(self, words: &str) -> String {
        self.with(|chat| context_answer(chat, words))
    }

    /// The numbers of `/context` for a program that draws them itself. `None` before the first turn in this gateway.
    pub(in crate::gateway) fn page(self) -> Option<Answer> {
        self.with(|chat| {
            let page = ContextPage::of_live(chat, chat.live.as_ref()?, chat.messages?);
            Some(to_raw_value(&page).map_err(Into::into))
        })
    }

    fn with<T>(self, tell: impl FnOnce(&ContextChat<'_>) -> T) -> T {
        let window = self.route.and_then(|route| route.context_length);
        let model = self.route.map_or("", |route| &route.model);
        let chat = |live| ContextChat {
            model,
            window: window.unwrap_or(UNKNOWN_WINDOW),
            window_source: match window {
                Some(_) => WindowSource::Settings,
                None => WindowSource::Fallback,
            },
            messages: self.messages,
            live,
        };
        let (Some(agent), Some(route), Some(usage)) = (self.agent, self.route, self.usage) else {
            return tell(&chat(None));
        };
        let tools = agent.ready().tools.clone();
        let input = agent.agent.prompt_input(prompt::Facts {
            settings: &agent.settings,
            platform: &agent.platform,
            reply_surface: None,
            model,
            provider: &route.provider,
            part: self.part.id.as_str(),
            first_part: agent.chat.as_str(),
            started_at: self.part.started_at,
            cwd: agent.cwd.clone(),
            context_length: route.context_length,
            is_one_shot: agent.is_one_shot,
            tools: tools
                .iter()
                .filter_map(name_of)
                .map(str::to_owned)
                .collect(),
        });
        let files = input.context_file_sources();
        let live = LiveContext {
            prompt: &build_system_prompt(&input).tiers,
            tools: &tools,
            toolsets: &agent.agent.registry.get_tool_to_toolset_map(),
            files: &files,
            first_answer: usage.first_answer,
            last_answer: usage.last_answer,
            // This port never makes a chat shorter.
            compression: None,
            totals: usage.totals,
            cache: usage.cache_used_at.map(|used_at| PromptCache {
                used_at,
                is_local: is_local_endpoint(&route.base_url),
            }),
            now: input.now.clone(),
        };
        tell(&chat(Some(live)))
    }
}

impl ChatAgent {
    /// The tools that the model already got, as the file has them.
    ///
    /// Hermes: `pinned_tool_defs` in `agent/tool_snapshot.py`.
    pub(in crate::gateway) fn saved_tools(&self, pin: &str) -> Vec<Value> {
        let Pin { tools, .. } = Pin::read(Some(pin));
        let tools = tools.into_iter().filter_map(|tool| match tool {
            Value::String(name) => self.agent.registry.definition_for(&name),
            tool => tool.is_object().then_some(tool),
        });
        tools.collect()
    }
}
