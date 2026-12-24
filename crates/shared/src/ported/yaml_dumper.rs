//! `ruamel.yaml.dumper` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.dumper:BaseDumper.__init__`
fn base_dumper_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let default_style = locals.take("default_style");
        let default_flow_style = locals.take("default_flow_style");
        let canonical = locals.take("canonical");
        let indent = locals.take("indent");
        let width = locals.take("width");
        let allow_unicode = locals.take("allow_unicode");
        let line_break = locals.take("line_break");
        let encoding = locals.take("encoding");
        let explicit_start = locals.take("explicit_start");
        let explicit_end = locals.take("explicit_end");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let block_seq_indent = locals.take("block_seq_indent");
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Emitter").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()])
                    .with("canonical", canonical.clone())
                    .with("indent", indent.clone())
                    .with("width", width.clone())
                    .with("allow_unicode", allow_unicode.clone())
                    .with("line_break", line_break.clone())
                    .with("block_seq_indent", block_seq_indent.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Serializer").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("encoding", encoding.clone())
                    .with("explicit_start", explicit_start.clone())
                    .with("explicit_end", explicit_end.clone())
                    .with("version", version.clone())
                    .with("tags", tags.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:BaseRepresenter").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("default_style", default_style.clone())
                    .with("default_flow_style", default_flow_style.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:BaseResolver").await?,
                "__init__",
                Args::new([this.clone()]).with("loadumper", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.dumper:SafeDumper.__init__`
fn safe_dumper_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let default_style = locals.take("default_style");
        let default_flow_style = locals.take("default_flow_style");
        let canonical = locals.take("canonical");
        let indent = locals.take("indent");
        let width = locals.take("width");
        let allow_unicode = locals.take("allow_unicode");
        let line_break = locals.take("line_break");
        let encoding = locals.take("encoding");
        let explicit_start = locals.take("explicit_start");
        let explicit_end = locals.take("explicit_end");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let block_seq_indent = locals.take("block_seq_indent");
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Emitter").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()])
                    .with("canonical", canonical.clone())
                    .with("indent", indent.clone())
                    .with("width", width.clone())
                    .with("allow_unicode", allow_unicode.clone())
                    .with("line_break", line_break.clone())
                    .with("block_seq_indent", block_seq_indent.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Serializer").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("encoding", encoding.clone())
                    .with("explicit_start", explicit_start.clone())
                    .with("explicit_end", explicit_end.clone())
                    .with("version", version.clone())
                    .with("tags", tags.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:SafeRepresenter").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("default_style", default_style.clone())
                    .with("default_flow_style", default_flow_style.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Resolver").await?,
                "__init__",
                Args::new([this.clone()]).with("loadumper", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.dumper:Dumper.__init__`
fn dumper_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let default_style = locals.take("default_style");
        let default_flow_style = locals.take("default_flow_style");
        let canonical = locals.take("canonical");
        let indent = locals.take("indent");
        let width = locals.take("width");
        let allow_unicode = locals.take("allow_unicode");
        let line_break = locals.take("line_break");
        let encoding = locals.take("encoding");
        let explicit_start = locals.take("explicit_start");
        let explicit_end = locals.take("explicit_end");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let block_seq_indent = locals.take("block_seq_indent");
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Emitter").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()])
                    .with("canonical", canonical.clone())
                    .with("indent", indent.clone())
                    .with("width", width.clone())
                    .with("allow_unicode", allow_unicode.clone())
                    .with("line_break", line_break.clone())
                    .with("block_seq_indent", block_seq_indent.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Serializer").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("encoding", encoding.clone())
                    .with("explicit_start", explicit_start.clone())
                    .with("explicit_end", explicit_end.clone())
                    .with("version", version.clone())
                    .with("tags", tags.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Representer").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("default_style", default_style.clone())
                    .with("default_flow_style", default_flow_style.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Resolver").await?,
                "__init__",
                Args::new([this.clone()]).with("loadumper", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.dumper:RoundTripDumper.__init__`
fn round_trip_dumper_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let default_style = locals.take("default_style");
        let default_flow_style = locals.take("default_flow_style");
        let canonical = locals.take("canonical");
        let indent = locals.take("indent");
        let width = locals.take("width");
        let allow_unicode = locals.take("allow_unicode");
        let line_break = locals.take("line_break");
        let encoding = locals.take("encoding");
        let explicit_start = locals.take("explicit_start");
        let explicit_end = locals.take("explicit_end");
        let version = locals.take("version");
        let tags = locals.take("tags");
        let block_seq_indent = locals.take("block_seq_indent");
        let top_level_colon_align = locals.take("top_level_colon_align");
        let prefix_colon = locals.take("prefix_colon");
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Emitter").await?,
                "__init__",
                Args::new([this.clone(), stream.clone()])
                    .with("canonical", canonical.clone())
                    .with("indent", indent.clone())
                    .with("width", width.clone())
                    .with("allow_unicode", allow_unicode.clone())
                    .with("line_break", line_break.clone())
                    .with("block_seq_indent", block_seq_indent.clone())
                    .with("top_level_colon_align", top_level_colon_align.clone())
                    .with("prefix_colon", prefix_colon.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("ruamel.yaml.dumper:Serializer").await?,
                "__init__",
                Args::new([this.clone()])
                    .with("encoding", encoding.clone())
                    .with("explicit_start", explicit_start.clone())
                    .with("explicit_end", explicit_end.clone())
                    .with("version", version.clone())
                    .with("tags", tags.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.dumper:RoundTripRepresenter")
                    .await?,
                "__init__",
                Args::new([this.clone()])
                    .with("default_style", default_style.clone())
                    .with("default_flow_style", default_flow_style.clone())
                    .with("dumper", this.clone()),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("ruamel.yaml.dumper:VersionedResolver")
                    .await?,
                "__init__",
                Args::new([this.clone()]).with("loader", this.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.dumper:BaseDumper.__init__", base_dumper_init),
    code!("ruamel.yaml.dumper:SafeDumper.__init__", safe_dumper_init),
    code!("ruamel.yaml.dumper:Dumper.__init__", dumper_init),
    code!(
        "ruamel.yaml.dumper:RoundTripDumper.__init__",
        round_trip_dumper_init
    ),
];
