//! `ruamel.yaml.timestamp` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `ruamel.yaml.timestamp:TimeStamp.__init__`
fn time_stamp_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_yaml",
                call(
                    world,
                    "builtins:dict",
                    Args::default()
                        .with("t", Val::Bool(false))
                        .with("tz", Val::None)
                        .with("delta", Val::Int(0)),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `ruamel.yaml.timestamp:TimeStamp.__new__`
fn time_stamp_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let args_ = locals.take("args");
        let kw = locals.take("kw");
        call(
            world,
            "datetime:datetime.__new__",
            Args::new([cls.clone()])
                .all(&args_, world)
                .await?
                .all_named(&kw, world)
                .await?,
        )
        .await
    })
}

/// `ruamel.yaml.timestamp:TimeStamp.__deepcopy__`
fn time_stamp_deepcopy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let ts = call(
            world,
            "ruamel.yaml.timestamp:TimeStamp",
            Args::new([
                world.get(&this, "year").await?,
                world.get(&this, "month").await?,
                world.get(&this, "day").await?,
                world.get(&this, "hour").await?,
                world.get(&this, "minute").await?,
                world.get(&this, "second").await?,
            ]),
        )
        .await?;
        world
            .set(
                &ts,
                "_yaml",
                call(
                    world,
                    "copy:deepcopy",
                    Args::new([world.get(&this, "_yaml").await?]),
                )
                .await?,
            )
            .await?;
        Ok(ts.clone())
    })
}

/// `ruamel.yaml.timestamp:TimeStamp.replace`
fn time_stamp_replace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut year = locals.take("year");
        let mut month = locals.take("month");
        let mut day = locals.take("day");
        let mut hour = locals.take("hour");
        let mut minute = locals.take("minute");
        let mut second = locals.take("second");
        let mut microsecond = locals.take("microsecond");
        let mut tzinfo = locals.take("tzinfo");
        let mut fold = locals.take("fold");
        if year.is_none() {
            year = world.get(&this, "year").await?;
        }
        if month.is_none() {
            month = world.get(&this, "month").await?;
        }
        if day.is_none() {
            day = world.get(&this, "day").await?;
        }
        if hour.is_none() {
            hour = world.get(&this, "hour").await?;
        }
        if minute.is_none() {
            minute = world.get(&this, "minute").await?;
        }
        if second.is_none() {
            second = world.get(&this, "second").await?;
        }
        if microsecond.is_none() {
            microsecond = world.get(&this, "microsecond").await?;
        }
        if matches!(tzinfo.clone(), Val::Bool(true)) {
            tzinfo = world.get(&this, "tzinfo").await?;
        }
        if fold.is_none() {
            fold = world.get(&this, "fold").await?;
        }
        let ts = world
            .call(
                &call(world, "builtins:type", Args::new([this.clone()])).await?,
                "__call__",
                Args::new([
                    year.clone(),
                    month.clone(),
                    day.clone(),
                    hour.clone(),
                    minute.clone(),
                    second.clone(),
                    microsecond.clone(),
                    tzinfo.clone(),
                ])
                .with("fold", fold.clone()),
            )
            .await?;
        world
            .set(
                &ts,
                "_yaml",
                call(
                    world,
                    "copy:deepcopy",
                    Args::new([world.get(&this, "_yaml").await?]),
                )
                .await?,
            )
            .await?;
        Ok(ts.clone())
    })
}

/// `ruamel.yaml.timestamp:TimeStamp.__str__`
fn time_stamp_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "isoformat",
                Args::new([
                    if world
                        .is_true(&item(world, &world.get(&this, "_yaml").await?, &text("t")).await?)
                        .await?
                    {
                        text("T")
                    } else {
                        text(" ")
                    },
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("ruamel.yaml.timestamp:TimeStamp.__init__", time_stamp_init),
    code!("ruamel.yaml.timestamp:TimeStamp.__new__", time_stamp_new),
    code!(
        "ruamel.yaml.timestamp:TimeStamp.__deepcopy__",
        time_stamp_deepcopy
    ),
    code!(
        "ruamel.yaml.timestamp:TimeStamp.replace",
        time_stamp_replace
    ),
    code!("ruamel.yaml.timestamp:TimeStamp.__str__", time_stamp_str),
];
