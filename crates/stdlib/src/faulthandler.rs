//! `faulthandler`. There are no stacks of Python here, so its lists have the tasks and what they wait for.

use std::fmt::Write;

use ferrmes_objects::{Args, Error, Names, Result, Val, World};
use tokio::signal::unix::{SignalKind, signal};

use crate::{
    arguments::Arguments,
    errors::{InPython, type_error},
    forms::{calls, quick},
};

/// Writes a list of all tasks into a file.
async fn write(file: &Val, world: &World) -> Result<()> {
    let all = world.look_up("asyncio:all_tasks").await?;
    let mut text = "Current thread 0x1 (most recent call first):\n".to_owned();
    for task in world
        .items(&world.run(&all, Args::default()).await?)
        .await?
    {
        let shown = world.text(&task).await?;
        writeln!(text, "  {shown}").ok();
    }
    world.call(file, "write", Args::new([text.into()])).await?;
    world.call(file, "flush", Args::default()).await.map(drop)
}

/// `register(signum, file, all_threads, chain)`: writes the list each time that the signal comes.
async fn register(args: Args, world: &World) -> Result<()> {
    let number = i32::try_from(args.need_whole(0, "signum")?);
    let number = number.map_err(|_| type_error("a signal is a small number"))?;
    let file = file_of(&args, 1, world).await?;
    let mut signals = signal(SignalKind::from_raw(number)).here()?;
    let world = world.clone();
    tokio::spawn(async move {
        while signals.recv().await.is_some() {
            let (own, file) = (world.clone(), file.clone());
            let work = async move { write(&file, &own).await.map(|()| Val::None) };
            if let Err(error) = world.on_loop(work).await {
                tracing::error!(%error, "nobody can read the tasks");
            }
        }
    });
    Ok(())
}

async fn file_of(args: &Args, place: usize, world: &World) -> Result {
    match args.given(place, "file") {
        Some(file) if !file.is_none() => Ok(file.clone()),
        _ => world.look_up("sys:stderr").await,
    }
}

async fn dump(args: Args, world: &World) -> Result<()> {
    write(&file_of(&args, 0, world).await?, world).await
}

pub(crate) const NAMES: Names = &[
    // It writes the stacks when a pointer is wrong, and safe Rust has none of these.
    ("faulthandler:enable", quick!(|_: &Args| Ok::<_, Error>(()))),
    ("faulthandler:register", calls!(register)),
    ("faulthandler:dump_traceback", calls!(dump)),
];
