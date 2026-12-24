//! `agent.redact_spaced_cfg` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.redact_spaced_cfg:_patterns`
fn patterns(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line_number_gutter = world.look_up("agent.redact:_LINE_NUMBER_GUTTER").await?;
        let value = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world.look_up("agent.redact_spaced_cfg:_SPACED_SEP").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("(?:");
            shown_1 += &shown(
                world,
                &world.look_up("agent.redact_spaced_cfg:_QUOTED").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("|");
            shown_1 += &shown(
                world,
                &world.look_up("agent.redact_spaced_cfg:_UNQUOTED").await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        };
        let sp = text("(?<=[Aa][Pp][Ii]) (?=[Kk][Ee][Yy])");
        let dotted = call(world, "re:compile", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("(?<![A-Za-z0-9_.\\-])(?!(?<=[Aa][Pp][Ii] )[Kk][Ee][Yy])(?P<key>(?P<name>(?:[A-Za-z0-9_\\-]|");
shown_2 += &shown(world, &sp, ' ', "").await?;
shown_2.push_str(")*+\\.(?:[A-Za-z0-9_.\\-]|");
shown_2 += &shown(world, &sp, ' ', "").await?;
shown_2.push_str(")*+))");
shown_2 += &shown(world, &value, ' ', "").await?;
Val::from(shown_2) }, world.look_up("re:MULTILINE").await?])).await?;
        let anchored = call(
            world,
            "re:compile",
            Args::new([
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("(?P<key>^[ \\t]*");
                    shown_3 += &shown(world, &line_number_gutter, ' ', "").await?;
                    shown_3.push_str("(?:export[ \\t]+)?(?P<name>(?:[A-Za-z0-9_.\\-]|");
                    shown_3 += &shown(world, &sp, ' ', "").await?;
                    shown_3.push_str(")++))");
                    shown_3 += &shown(world, &value, ' ', "").await?;
                    Val::from(shown_3)
                },
                op(
                    world,
                    Op::Or,
                    &world.look_up("re:IGNORECASE").await?,
                    &world.look_up("re:MULTILINE").await?,
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::tuple([dotted.clone(), anchored.clone()]))
    })
}

pub(super) static NAMES: Names = &[code!("agent.redact_spaced_cfg:_patterns", patterns)];
