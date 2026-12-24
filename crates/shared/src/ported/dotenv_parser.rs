//! `hermes_cli.dotenv_parser` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.dotenv_parser:parse_dotenv_bindings_text`
fn parse_dotenv_bindings_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let parse_stream = world.look_up("dotenv.parser:parse_stream").await?;
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &parse_stream,
                    "__call__",
                    Args::new([call(world, "io:StringIO", Args::new([text_.clone()])).await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.dotenv_parser:dotenv_bindings`
fn dotenv_bindings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        call(
            world,
            "hermes_cli.dotenv_parser:parse_dotenv_bindings_text",
            Args::new([world
                .call(
                    &world
                        .call(&raw, "decode", Args::new([text("latin-1")]))
                        .await?,
                    "removeprefix",
                    Args::new([text("ï»¿")]),
                )
                .await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.dotenv_parser:parse_dotenv_bindings_text",
        parse_dotenv_bindings_text
    ),
    code!("hermes_cli.dotenv_parser:dotenv_bindings", dotenv_bindings),
];
