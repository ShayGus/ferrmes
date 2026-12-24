//! `session_rescue` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `session_rescue:divert_session_transcript_jsonl`
fn divert_session_transcript_jsonl(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let messages = locals.take("messages");
        let sessions_dir = locals.take("sessions_dir");
        let sid = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = session_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&sid).await? || !world.is_true(&messages).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "session_rescue:make_user_dir",
            Args::new([sessions_dir.clone()])
                .with("parents", Val::Bool(true))
                .with("exist_ok", Val::Bool(true)),
        )
        .await?;
        let path = op(world, Op::Div, &sessions_dir, &{
            let mut shown_2 = String::new();
            shown_2 += &shown(world, &sid, ' ', "").await?;
            shown_2.push_str(".jsonl");
            Val::from(shown_2)
        })
        .await?;
        let scope_3 = world
            .call(
                &path,
                "open",
                Args::new([text("a")]).with("encoding", text("utf-8")),
            )
            .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let handle = entered_5;
            let mut record = Val::None;
            let mut each_6 = Each::of(world, &messages).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let msg = thing_7;
                if !msg.is_none() {
                    record = if world
                        .is_instance(&msg, &world.name("builtins:dict")?)
                        .await?
                    {
                        msg.clone()
                    } else {
                        {
                            let new_8 = NewDict::default();
                            new_8.put(
                                text("content"),
                                call(world, "builtins:str", Args::new([msg.clone()])).await?,
                            );
                            new_8.done()
                        }
                    };
                    world
                        .call(
                            &handle,
                            "write",
                            Args::new([op(
                                world,
                                Op::Add,
                                &call(
                                    world,
                                    "json:dumps",
                                    Args::new([record.clone()])
                                        .with("ensure_ascii", Val::Bool(false))
                                        .with("default", world.name("builtins:str")?),
                                )
                                .await?,
                                &text("\n"),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(path.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "session_rescue:divert_session_transcript_jsonl",
    divert_session_transcript_jsonl
)];
