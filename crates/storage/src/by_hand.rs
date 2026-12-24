//! What the script does not write.

use ferrmes_objects::{Dict, Names, Native, Val};

pub(crate) static NAMES: Names = &[
    // `persistence.core.aio:_repository_protocols` of Hermes reads the annotations of a class. `store.aio` needs them only
    // to say no to a verb that gives an iterator. Without them such a verb gives its iterator.
    (
        "persistence.core.aio:_repository_protocols",
        Native::Function(|_, _| Box::pin(async { Ok(Val::Dict(Dict::default().into())) })),
    ),
];
