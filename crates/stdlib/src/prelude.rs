//! What almost every part needs.

pub(crate) use std::sync::{Arc, Mutex};

pub(crate) use ferrmes_objects::{Args, Error, Names, Native, Object, Path, Result, Val, World};

pub(crate) use crate::{
    arguments::{Arguments, int_of, lock, path_of, text_of},
    errors::{io_error, os_error, type_error, value_error},
    forms::{calling, calls, class, later, quick, quickly, slow, value},
};
