//! `ruamel.yaml.mergevalue` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.mergevalue:MergeValue.__init__`
fn merge_value_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "value", list(vec![])).await?;
        world.set(&this, "sequence", Val::None).await?;
        world.set(&this, "merge_pos", Val::None).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.__getitem__`
fn merge_value_getitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        item(world, &world.get(&this, "value").await?, &index).await
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.__setitem__`
fn merge_value_setitem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let index = locals.take("index");
        let val = locals.take("val");
        let new_1 = val.clone();
        put_item(world, &world.get(&this, "value").await?, &index, new_1).await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.__repr__`
fn merge_value_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("MergeValue(");
            shown_1 += &shown(world, &world.get(&this, "value").await?, 'r', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.__len__`
fn merge_value_len(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "value").await?]),
        )
        .await
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.append`
fn merge_value_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let elem = locals.take("elem");
        world
            .call(
                &world.get(&this, "value").await?,
                "append",
                Args::new([elem.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.extend`
fn merge_value_extend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let elements = locals.take("elements");
        world
            .call(
                &world.get(&this, "value").await?,
                "extend",
                Args::new([elements.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.mergevalue:MergeValue.set_sequence`
fn merge_value_set_sequence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let seq = locals.take("seq");
        world.set(&this, "sequence", seq.clone()).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "ruamel.yaml.mergevalue:MergeValue.__init__",
        merge_value_init
    ),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.__getitem__",
        merge_value_getitem
    ),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.__setitem__",
        merge_value_setitem
    ),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.__repr__",
        merge_value_repr
    ),
    code!("ruamel.yaml.mergevalue:MergeValue.__len__", merge_value_len),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.append",
        merge_value_append
    ),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.extend",
        merge_value_extend
    ),
    code!(
        "ruamel.yaml.mergevalue:MergeValue.set_sequence",
        merge_value_set_sequence
    ),
];
