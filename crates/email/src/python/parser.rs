//! `email.parser` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `email.parser:Parser.__init__`
fn parser_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let class = locals.take("_class");
        let policy = locals.take("policy");
        world.set(&this, "_class", class.clone()).await?;
        world.set(&this, "policy", policy.clone()).await?;
        Ok(Val::None)
    })
}

/// `email.parser:Parser.parse`
fn parser_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fp = locals.take("fp");
        let headersonly = locals.take("headersonly");
        let feedparser = call(
            world,
            "email.parser:FeedParser",
            Args::new([world.get(&this, "_class").await?])
                .with("policy", world.get(&this, "policy").await?),
        )
        .await?;
        if world.is_true(&headersonly).await? {
            world
                .call(&feedparser, "_set_headersonly", Args::default())
                .await?;
        }
        let mut data = Val::None;
        while world
            .is_true(&{
                data = world.call(&fp, "read", Args::new([Val::Int(8192)])).await?;
                data.clone()
            })
            .await?
        {
            world
                .call(&feedparser, "feed", Args::new([data.clone()]))
                .await?;
        }
        world.call(&feedparser, "close", Args::default()).await
    })
}

/// `email.parser:Parser.parsestr`
fn parser_parsestr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let headersonly = locals.take("headersonly");
        world
            .call(
                &this,
                "parse",
                Args::new([
                    call(world, "email.parser:StringIO", Args::new([text_.clone()])).await?,
                ])
                .with("headersonly", headersonly.clone()),
            )
            .await
    })
}

/// `email.parser:BytesParser.__init__`
fn bytes_parser_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        world
            .set(
                &this,
                "parser",
                call(
                    world,
                    "email.parser:Parser",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kw, world)
                        .await?,
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `email.parser:BytesParser.parse`
fn bytes_parser_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut fp = locals.take("fp");
        let headersonly = locals.take("headersonly");
        fp = call(
            world,
            "email.parser:TextIOWrapper",
            Args::new([fp.clone()])
                .with("encoding", text("ascii"))
                .with("errors", text("surrogateescape")),
        )
        .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "parser").await?,
                        "parse",
                        Args::new([fp.clone(), headersonly.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        block(async {
            world.call(&fp, "detach", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await?;
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `email.parser:BytesParser.parsebytes`
fn bytes_parser_parsebytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut text_ = locals.take("text");
        let headersonly = locals.take("headersonly");
        text_ = world
            .call(
                &text_,
                "decode",
                Args::new([text("ASCII")]).with("errors", text("surrogateescape")),
            )
            .await?;
        world
            .call(
                &world.get(&this, "parser").await?,
                "parsestr",
                Args::new([text_.clone(), headersonly.clone()]),
            )
            .await
    })
}

/// `email.parser:BytesHeaderParser.parse`
fn bytes_header_parser_parse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fp = locals.take("fp");
        world
            .call(
                &world.look_up("email.parser:BytesParser").await?,
                "parse",
                Args::new([this.clone(), fp.clone()]).with("headersonly", Val::Bool(true)),
            )
            .await
    })
}

/// `email.parser:BytesHeaderParser.parsebytes`
fn bytes_header_parser_parsebytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        world
            .call(
                &world.look_up("email.parser:BytesParser").await?,
                "parsebytes",
                Args::new([this.clone(), text_.clone()]).with("headersonly", Val::Bool(true)),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("email.parser:Parser.__init__", parser_init),
    code!("email.parser:Parser.parse", parser_parse),
    code!("email.parser:Parser.parsestr", parser_parsestr),
    code!("email.parser:BytesParser.__init__", bytes_parser_init),
    code!("email.parser:BytesParser.parse", bytes_parser_parse),
    code!(
        "email.parser:BytesParser.parsebytes",
        bytes_parser_parsebytes
    ),
    code!(
        "email.parser:BytesHeaderParser.parse",
        bytes_header_parser_parse
    ),
    code!(
        "email.parser:BytesHeaderParser.parsebytes",
        bytes_header_parser_parsebytes
    ),
];
