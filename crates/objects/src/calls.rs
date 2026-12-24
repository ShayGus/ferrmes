//! Which function of Hermes called which, for `sys._getframe`, and the error that a function works on, for
//! `sys.exception`.

use std::sync::Arc;

use crate::{Error, Object, Val, function::Function, world::World};

/// A function that runs now, and the one that called it.
struct Frame {
    function: Arc<Function>,
    above: Option<Arc<Self>>,
}

tokio::task_local! {
    static NOW: Arc<Frame>;
    static HANDLED: Error;
}

/// `sys.exception()`: the error of the `except` block that runs now.
pub fn handled() -> Option<Error> {
    HANDLED.try_with(Clone::clone).ok()
}

/// Runs a step of an `except` block that has this error.
pub fn handling<T>(error: Error, step: impl FnOnce() -> T) -> T {
    HANDLED.sync_scope(error, step)
}

/// The same, for the whole work.
pub(crate) async fn work_on<T>(error: Error, work: impl Future<Output = T>) -> T {
    HANDLED.scope(error, work).await
}

/// Runs the work of a function.
pub(crate) async fn run<T>(function: &Arc<Function>, work: impl Future<Output = T>) -> T {
    let frame = Frame {
        function: Arc::clone(function),
        above: NOW.try_with(Arc::clone).ok(),
    };
    NOW.scope(Arc::new(frame), work).await
}

/// `sys._getframe(depth)`. Below the first function of Hermes there is the program itself.
pub fn frame(depth: usize, world: &World) -> Option<Val> {
    let mut frame = NOW.try_with(Arc::clone).ok();
    for _ in 0..depth {
        frame = frame.and_then(|frame| frame.above.clone());
    }
    Some(shown(frame, world))
}

fn shown(frame: Option<Arc<Frame>>, world: &World) -> Val {
    Val::object(Shown {
        frame,
        world: world.clone(),
    })
}

/// A frame as an object of Python.
struct Shown {
    frame: Option<Arc<Frame>>,
    world: World,
}

impl Object for Shown {
    fn class(&self) -> &'static str {
        "builtins:frame"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let frame = self.frame.as_ref();
        Some(match name {
            "f_code" => {
                let name = frame.map_or("__main__:<module>", |frame| &frame.function.name);
                let (module, path) = name.split_once(':').unwrap_or_default();
                Val::object(Code {
                    file: self.world.file_of(module).unwrap_or_default(),
                    // The name of a lambda has its line at the end.
                    path: path.split(':').next().unwrap_or_default().to_owned(),
                })
            }
            "f_back" => match frame {
                Some(frame) => shown(frame.above.clone(), &self.world),
                None => Val::None,
            },
            "f_lineno" => 0.into(),
            _ => return None,
        })
    }
}

/// `frame.f_code`. Two calls of one function have the same code.
struct Code {
    file: String,
    path: String,
}

impl Object for Code {
    fn class(&self) -> &'static str {
        "builtins:code"
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            self.file.as_str().into(),
            self.path.as_str().into(),
        ]))
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "co_filename" => self.file.as_str().into(),
            "co_qualname" => self.path.as_str().into(),
            "co_name" => self.path.rsplit('.').next().unwrap_or_default().into(),
            "co_firstlineno" => 0.into(),
            _ => return None,
        })
    }
}
