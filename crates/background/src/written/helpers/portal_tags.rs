//! `agent.portal_tags` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.portal_tags:get_conversation_context`
fn get_conversation_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("agent.portal_tags:_conversation_id").await?,
                "get",
                Args::default(),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.portal_tags:get_conversation_context",
    get_conversation_context
)];
