//! `atexit`: work for the end of the program.

use std::sync::Weak;

use crate::prelude::*;

/// The functions of `atexit.register`, the oldest first.
static WORK: Mutex<Vec<(Val, Args)>> = Mutex::new(Vec::new());

/// The objects of `weakref.finalize`.
pub(crate) static FINALIZERS: Mutex<Vec<Weak<dyn Object>>> = Mutex::new(Vec::new());

fn register(args: &Args) -> Result {
    let mut args = args.clone();
    if args.items.is_empty() {
        return Err(type_error("register() takes at least 1 argument (0 given)"));
    }
    let function = args.items.remove(0);
    lock(&WORK).push((function.clone(), args));
    Ok(function)
}

fn unregister(args: &Args) -> Result<()> {
    let function = args.need(0, "func")?;
    lock(&WORK).retain(|(known, _)| !crate::operator::is_same(known, function));
    Ok(())
}

/// The work of the end of the program, the newest first. An error of one function does not stop the others, and the
/// last one comes back. The program calls this when its last task is over.
///
/// # Errors
///
/// The last error of a function.
pub async fn run(world: &World) -> Result<()> {
    let mut answer = Ok(());
    loop {
        let next = lock(&WORK).pop();
        let Some((function, args)) = next else { break };
        if let Err(error) = world.call(&function, "__call__", args).await {
            answer = Err(error);
        }
    }
    let finalizers = std::mem::take(&mut *lock(&FINALIZERS));
    for finalize in finalizers.into_iter().rev() {
        let finalize = finalize.upgrade();
        let finalize = finalize.filter(|it| it.get("atexit").is_some_and(|it| it.is_true()));
        if let Some(finalize) = finalize
            && let Err(error) = finalize.call("__call__", Args::default(), world).await
        {
            answer = Err(error);
        }
    }
    answer
}

pub(crate) static NAMES: Names = &[
    ("atexit:register", quick!(register)),
    ("atexit:unregister", quick!(unregister)),
];
