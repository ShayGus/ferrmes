//! The line between the gateway in Rust and the agent of the installed Hermes, which is Python.
//!
//! ferrmes is the process that others know. Next to it runs one Python program with the agent, the tools and the
//! plugins. It starts with the first question for it. Both can ask each other, see `python/line.py`. [`Agent`] is this
//! program for the store of the live objects.

mod contexts;
mod environ;
pub mod launch;
mod line;
mod modules;
mod names;
mod objects;
mod program;
mod values;

use std::{process::ExitStatus, sync::Arc};

use ferrmes_objects::{Args, Error, Form, Outside, Result, Val, World};
use futures_util::future::BoxFuture;
use tokio::sync::{OnceCell, oneshot, watch};

use launch::{Launch, LaunchError};
use line::Line;
use program::{Program, Work};

pub use modules::NAMES;
pub use program::ProgramError;

type Launcher = Box<dyn Fn() -> std::result::Result<Launch, LaunchError> + Send + Sync>;

/// The Python program with the agent.
pub struct Agent {
    launch: Launcher,
    line: OnceCell<Arc<Line>>,
    end: watch::Sender<Option<ExitStatus>>,
}

impl Agent {
    /// `launch` says how the Python of Hermes starts, see [`launch::command`].
    pub fn new(
        launch: impl Fn() -> std::result::Result<Launch, LaunchError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            launch: Box::new(launch),
            line: OnceCell::new(),
            end: watch::Sender::new(None),
        }
    }

    /// Runs the `hermes` command in the program. It asks for `gateway.run_bootstrap:start_gateway` when it is ready for
    /// the gateway, and it does what is left after that function. Returns when the program ends.
    pub async fn run_command(
        &self,
        world: &World,
    ) -> std::result::Result<ExitStatus, ProgramError> {
        self.line
            .get_or_try_init(|| self.start(Work::Command, world))
            .await?;
        let mut end = self.end.subscribe();
        let end = end.wait_for(Option::is_some).await;
        Ok(end.ok().and_then(|end| *end).unwrap_or_default())
    }

    async fn line(&self, world: &World) -> Result<&Arc<Line>> {
        let line = self
            .line
            .get_or_try_init(|| self.start(Work::Answers, world));
        line.await.map_err(|error| {
            tracing::error!(%error, "the agent program did not start");
            Error::new("builtins:RuntimeError", error.to_string())
        })
    }

    async fn start(
        &self,
        work: Work,
        world: &World,
    ) -> std::result::Result<Arc<Line>, ProgramError> {
        let program = program::start((self.launch)()?, work).await?;
        Ok(self.serve(program, world))
    }

    /// Reads and writes the lines of the program until it ends.
    fn serve(&self, program: Program, world: &World) -> Arc<Line> {
        let Program {
            mut child,
            mut input,
            mut output,
        } = program;
        let (line, mut messages) = Line::new();
        // Python reads the first line in another way, so nothing can come after it before Python says something.
        let (begin, has_begun) = oneshot::channel::<()>();
        let writer = Arc::clone(&line);
        tokio::spawn(async move {
            if has_begun.await.is_ok()
                && let Err(error) = writer.write(&mut output, &mut messages).await
            {
                tracing::debug!(%error, "the agent program does not read any more");
            }
        });
        let (reader, world) = (Arc::clone(&line), world.clone());
        tokio::spawn(async move {
            let mut begin = Some(begin);
            loop {
                match input.next_line().await {
                    Ok(Some(text)) => {
                        if let Some(begin) = begin.take() {
                            begin.send(()).ok();
                        }
                        if let Err(error) = reader.receive(&text, &world) {
                            tracing::error!(%error, "a line of the agent program is broken");
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        tracing::error!(%error, "the connection to the agent program broke");
                        break;
                    }
                }
            }
            reader.end();
        });
        let end = self.end.clone();
        tokio::spawn(async move {
            match child.wait().await {
                Ok(status) => drop(end.send_replace(Some(status))),
                Err(error) => {
                    tracing::error!(%error, "nobody knows how the agent program ended");
                    end.send_replace(Some(ExitStatus::default()));
                }
            }
        });
        line
    }
}

impl Outside for Agent {
    fn ask<'a>(
        &'a self,
        on: Option<&'a Val>,
        path: &'a str,
        args: Option<Args>,
        form: Form,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if modules::OPTIONAL.contains(&path) && self.line.get().is_none() {
                return Ok(Val::None);
            }
            self.line(world)
                .await?
                .ask(on, path, args, form, world)
                .await
        })
    }

    fn end_thread(&self, number: u64) {
        if let Some(line) = self.line.get() {
            line.end_thread(number);
        }
    }

    fn bases(&self, class: &str) -> Vec<String> {
        self.line
            .get()
            .map_or_default(|line| line.objects.bases(class))
    }

    fn log(&self, logger: &str, level: &str, text: &str) {
        if let Some(line) = self.line.get() {
            line.log(logger, level, text);
        } else {
            tracing::info!(logger, level, "{text}");
        }
    }
}
