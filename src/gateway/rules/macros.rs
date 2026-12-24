//! Short forms of an entry in the list of a piece. The closure gets the arguments with their types. An argument of
//! another type means that Python must do the work.

/// A function that needs nothing from Python while it works.
macro_rules! plain {
    ($name:expr, $needs:expr, || $work:expr) => {
        $crate::gateway::rules::Rule::plain($name, $needs, |_| {
            $crate::gateway::rules::Answer::of(&$work)
        })
    };
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::plain($name, $needs, |$call| {
            $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
            $crate::gateway::rules::Answer::of(&$work)
        })
    };
}

/// A function that uses the objects of Python. The work is a future with a [`Result`]. It can have a list of needs too.
macro_rules! flow {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::macros::flow!($name, &[], |$call $(, $param: $type)*| $work)
    };
    ($name:expr, $needs:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, $needs, |call| {
            Box::pin(async move {
                let $call = &call;
                $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
                $crate::gateway::rules::macros::answer($work.await)
            })
        })
        .in_step()
    };
}

/// A function of Rust that a function of Python calls without `await`, such as the end of a write or of a task.
macro_rules! inner {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let $call = &call;
                $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
                $crate::gateway::rules::macros::answer($work.await)
            })
        })
    };
}

pub(in crate::gateway) use {flow, inner, plain};

use serde::Serialize;

use super::{Answer, HermesError};

const FOR_PYTHON: &str = "ferrmes:for_python";

/// The error of a function that found a value that Rust cannot hold. Python does all of the work then, so nothing may
/// have changed before.
pub(in crate::gateway) fn for_python() -> HermesError {
    HermesError::new(FOR_PYTHON, "Python must do this")
}

/// The answer of a function that can fail. The error goes on in Python.
pub(in crate::gateway) fn answer(result: Result<impl Serialize, HermesError>) -> Option<Answer> {
    match result {
        Ok(value) => Answer::of(&value),
        Err(error) if error.is(FOR_PYTHON) => None,
        Err(error) => Some(Answer::raises(error)),
    }
}
