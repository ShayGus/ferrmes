//! `ruamel.yaml.loader` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.loader:BaseLoader.__init__`
fn base_loader_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let version = locals.take("version");
        world.set(&this, "comment_handling", Val::None).await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Reader").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Scanner").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Parser").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Composer").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:BaseConstructor").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.loader:VersionedResolver")
                    .await?,
                "__init__",
                Args::new([this.clone(), version.clone()]).with("loader", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.loader:SafeLoader.__init__`
fn safe_loader_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let version = locals.take("version");
        world.set(&this, "comment_handling", Val::None).await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Reader").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Scanner").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Parser").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Composer").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:SafeConstructor").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.loader:VersionedResolver")
                    .await?,
                "__init__",
                Args::new([this.clone(), version.clone()]).with("loader", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.loader:Loader.__init__`
fn loader_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let version = locals.take("version");
        world.set(&this, "comment_handling", Val::None).await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Reader").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Scanner").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Parser").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Composer").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Constructor").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.loader:VersionedResolver")
                    .await?,
                "__init__",
                Args::new([this.clone(), version.clone()]).with("loader", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.loader:RoundTripLoader.__init__`
fn round_trip_loader_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let version = locals.take("version");
        let preserve_quotes = locals.take("preserve_quotes");
        world.set(&this, "comment_handling", Val::None).await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Reader").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:RoundTripScanner").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:RoundTripParser").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.loader:Composer").await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.loader:RoundTripConstructor")
                    .await?,
                "__init__",
                Args::new([this.clone()])
                    .with("preserve_quotes", preserve_quotes.clone())
                    .with("loader", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.loader:VersionedResolver")
                    .await?,
                "__init__",
                Args::new([this.clone(), version.clone()]).with("loader", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.loader:BaseLoader.__init__", base_loader_init),
    code!("ruamel.yaml.loader:SafeLoader.__init__", safe_loader_init),
    code!("ruamel.yaml.loader:Loader.__init__", loader_init),
    code!(
        "ruamel.yaml.loader:RoundTripLoader.__init__",
        round_trip_loader_init
    ),
];
