//! `plugins.platforms.whatsapp.bridge_ownership` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.whatsapp.bridge_ownership:secondary_bridge_port`
fn secondary_bridge_port(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let explicit = locals.take("explicit");
        let record = op(
            world,
            Op::Div,
            &home,
            &text("platforms/whatsapp/bridge_port"),
        )
        .await?;
        let mut port = Val::None;
        if !explicit.is_none() {
            port = call(world, "builtins:int", Args::new([explicit.clone()])).await?;
        } else if world
            .is_true(&world.call(&record, "exists", Args::default()).await?)
            .await?
        {
            port = call(
                world,
                "plugins.platforms.whatsapp.bridge_ownership:_read_port_record",
                Args::new([record.clone()]),
            )
            .await?;
        } else {
            let claimed = call(
                world,
                "plugins.platforms.whatsapp.bridge_ownership:_sibling_claims",
                Args::new([home.clone()]),
            )
            .await?;
            port = {
                let mut found_1 = None;
                let mut each_3 = Each::of(world, &call(world, "builtins:range", Args::new([world.look_up("plugins.platforms.whatsapp.bridge_ownership:SECONDARY_PORT_FIRST").await?, op(world, Op::Add, &world.look_up("plugins.platforms.whatsapp.bridge_ownership:SECONDARY_PORT_LAST").await?, &Val::Int(1)).await?])).await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    if !((!contains(world, &claimed, &p).await?)
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "plugins.platforms.whatsapp.bridge_ownership:port_is_free",
                                    Args::new([p.clone()]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    found_1 = Some(p.clone());
                    break 'search_2;
                }
                match found_1 {
                    Some(found_1) => found_1,
                    None => Val::None,
                }
            };
            if port.is_none() {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("No free bridge port in ");
shown_5 += &shown(world, &world.look_up("plugins.platforms.whatsapp.bridge_ownership:SECONDARY_PORT_FIRST").await?, ' ', "").await?;
shown_5.push_str("..");
shown_5 += &shown(world, &world.look_up("plugins.platforms.whatsapp.bridge_ownership:SECONDARY_PORT_LAST").await?, ' ', "").await?;
Val::from(shown_5) }])).await?).await);
            }
            let mkdir_under_hermes_home = world
                .look_up("hermes_constants:mkdir_under_hermes_home")
                .await?;
            world
                .call(
                    &mkdir_under_hermes_home,
                    "__call__",
                    Args::new([world.get(&record, "parent").await?]),
                )
                .await?;
            world
                .call(
                    &record,
                    "write_text",
                    Args::new([call(world, "builtins:str", Args::new([port.clone()])).await?])
                        .with("encoding", text("utf-8")),
                )
                .await?;
        }
        if !('compare: {
            let side_9 = Val::Int(1);
            let side_7 = port.clone();
            if !(ordered(world, &side_9, &side_7, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            let side_8 = Val::Int(65_535);
            if !(ordered(world, &side_7, &side_8, std::cmp::Ordering::is_le).await?) {
                break 'compare false;
            }
            true
        }) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("Invalid bridge port ");
                        shown_6 += &shown(world, &port, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(port.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.whatsapp.bridge_ownership:secondary_bridge_port",
    secondary_bridge_port
)];
