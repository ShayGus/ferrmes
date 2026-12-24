//! The gateway without the Python gateway: the functions of Rust work on the objects of the store.

use ferrmes_objects::{CONTEXT_NAMES, World};

use super::pieces;

/// The store with all functions of Rust.
pub(super) fn world() -> World {
    World::with_rules([CONTEXT_NAMES], pieces::all(), |name| {
        std::env::var(name).ok()
    })
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "a test may stop here")]

    use ferrmes_objects::Args;
    use tokio::runtime::Runtime;

    use super::*;

    #[test]
    fn the_functions_of_hermes_work_on_the_objects_of_the_store() {
        let world = world();
        let own = world.clone();
        let result = world.block_on(&Runtime::new().unwrap(), async move {
            let platform = own.look_up("gateway.config:Platform.TELEGRAM").await?;
            let class = own.look_up("gateway.config:HomeChannel").await?;
            let args = Args::default()
                .with("platform", platform)
                .with("chat_id", "5")
                .with("name", "Home");
            let channel = own.run(&class, args).await?;
            let fields = own.call(&channel, "to_dict", Args::default()).await?;
            let same = own.call(&class, "from_dict", Args::new([fields])).await?;
            own.get(&same, "platform.value").await
        });
        assert_eq!(result.unwrap().to_text(), "telegram");
    }
}
