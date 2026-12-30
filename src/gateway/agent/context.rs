//! What `/context` tells about a chat of this gateway.

use ferrmes_prompt::{
    ContextChat, LiveContext, PromptCache, WindowSource, build_system_prompt, context_answer,
    list_context_file_sources,
};
use ferrmes_tools::final_answer::is_local_endpoint;
use ferrmes_types::StoredMessage;

use super::{ChatAgent, name_of, prompt};
use crate::gateway::{config::Route, session::Part, usage::ContextUsage};

/// The size of the window of a model that nobody knows, as in Hermes.
const UNKNOWN_WINDOW: u64 = 256_000;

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
            return context_answer(&chat(None), words);
        };
        let tools = agent.ready().tools.clone();
        let input = agent.agent.prompt_input(prompt::Facts {
            settings: &agent.settings,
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
        let files =
            list_context_file_sources(input.context_cwd.as_deref(), &input.context_options, None);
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
        context_answer(&chat(Some(live)), words)
    }
}
