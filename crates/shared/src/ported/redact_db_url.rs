//! `agent.redact_db_url` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.redact_db_url:redact_db_url_query_passwords`
fn redact_db_url_query_passwords(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &world
                    .look_up("agent.redact_db_url:_DB_URL_QUERY_RE")
                    .await?,
                "sub",
                Args::new([
                    world.closure(
                        "agent.redact_db_url:redact_db_url_query_passwords.<locals>.<lambda>",
                        &[],
                        redact_db_url_query_passwords_lambda,
                        vec![Param {
                            name: "u",
                            kind: "",
                            default: None,
                        }],
                        &[],
                    ),
                    text_.clone(),
                ]),
            )
            .await
    })
}

/// `agent.redact_db_url:redact_db_url_query_passwords.<locals>.<lambda>`
fn redact_db_url_query_passwords_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let u = locals.take("u");
        Ok(call(
            world,
            "agent.redact_db_url:_mask_query_params",
            Args::new([world.call(&u, "group", Args::new([Val::Int(0)])).await?]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[code!(
    "agent.redact_db_url:redact_db_url_query_passwords",
    redact_db_url_query_passwords
)];
