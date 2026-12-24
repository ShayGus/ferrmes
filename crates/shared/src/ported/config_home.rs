//! `hermes_cli.config_home` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_home:_operator_owned_links`
fn operator_owned_links(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let links = locals.take("links");
        let home = locals.take("home");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &links).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let link = thing_3;
                if !((equal(world, &link, &home).await?)
                    || (contains(world, &world.get(&link, "parents").await?, &home).await?))
                {
                    continue;
                }
                all_1.push(link.clone());
            }
            all_1
        }))
    })
}

pub(super) static NAMES: Names = &[code!(
    "hermes_cli.config_home:_operator_owned_links",
    operator_owned_links
)];
