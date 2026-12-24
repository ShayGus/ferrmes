//! `uvicorn.Server`: the ports and the requests.

use std::{
    future::pending,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use ferrmes_net::server::{
    self, Ends, Server as Ports,
    axum::{
        Router,
        extract::{ConnectInfo, Request},
        http::{HeaderValue, header},
        response::Response,
    },
};
use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use ferrmes_stdlib::socket;
use futures_util::future::BoxFuture;
use tokio::{
    sync::watch,
    time::{sleep, timeout},
};
use tokio_util::task::TaskTracker;
use tracing::error;

use super::{
    LOG, functions, http, scope_of,
    settings::{BACKLOG, Config},
    socket::{self as line, Line},
};
use crate::common::{lock, no_field, raise};

/// The last pieces get so long to go out.
const LAST_PIECES: Duration = Duration::from_millis(100);

pub(super) struct Server {
    config: Arc<Config>,
    lifespan: Mutex<Val>,
    should_exit: watch::Sender<bool>,
    ports: Mutex<Option<Ports>>,
    has_started: AtomicBool,
    work: Arc<Work>,
}

/// What the server does at this time.
#[derive(Default)]
struct Work {
    tasks: TaskTracker,
    /// The tasks of the store, for the time when the end comes before the last answer.
    running: Mutex<Vec<Val>>,
    lines: Mutex<Vec<Weak<Line>>>,
}

impl Work {
    fn remember(&self, line: &Arc<Line>) {
        let mut lines = lock(&self.lines);
        lines.retain(|line| line.strong_count() > 0);
        lines.push(Arc::downgrade(line));
    }
}

impl Server {
    pub(super) fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            lifespan: Mutex::default(),
            should_exit: watch::Sender::new(false),
            ports: Mutex::default(),
            has_started: AtomicBool::new(false),
            work: Arc::default(),
        }
    }

    /// Opens the ports.
    fn start(&self, sockets: &Val, world: &World) -> Result<()> {
        let sockets = match sockets {
            Val::List(sockets) => sockets.items().clone(),
            Val::Tuple(sockets) => sockets.to_vec(),
            _ => {
                let text = "a listener needs sockets that are open";
                return Err(raise("builtins:TypeError", text));
            }
        };
        let listeners = sockets.iter().map(|given| socket::listener(given, BACKLOG));
        let listeners = listeners.collect::<Result<_>>()?;
        let door = Arc::new(Door {
            app: self.config.load(),
            config: Arc::clone(&self.config),
            work: Arc::clone(&self.work),
            world: world.clone(),
        });
        let answer = move |ConnectInfo(ends): ConnectInfo<Ends>, request: Request| {
            let door = Arc::clone(&door);
            async move {
                if server::wants_socket(&request) {
                    door.open(&ends, request).await
                } else {
                    door.answer(&ends, request).await
                }
            }
        };
        let ports = server::serve_plain(Router::new().fallback(answer), listeners);
        let ports = ports.map_err(|error| raise("builtins:OSError", &error.to_string()))?;
        *lock(&self.ports) = Some(ports);
        self.has_started.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Takes no new request, and gives the last ones some time.
    async fn stop(&self, world: &World) {
        let ports = lock(&self.ports).take();
        let quiet = async {
            if let Some(ports) = &ports {
                ports.stop_within(Duration::MAX).await;
            }
        };
        let end = async {
            let lines = std::mem::take(&mut *lock(&self.work.lines));
            for line in lines.iter().filter_map(Weak::upgrade) {
                timeout(LAST_PIECES, line.stop()).await.ok();
            }
            self.work.tasks.close();
            let last = self.work.tasks.wait();
            let is_late = if let Some(limit) = self.config.last_answers {
                timeout(limit, last).await.is_err()
            } else {
                last.await;
                false
            };
            if is_late {
                let running = std::mem::take(&mut *lock(&self.work.running));
                let open = self.work.tasks.len();
                error!(target: LOG, "Cancel {open} running task(s), timeout graceful shutdown exceeded");
                for task in running {
                    let text = "Task cancelled, timeout graceful shutdown exceeded";
                    let args = Args::default().with("msg", text);
                    world.call(&task, "cancel", args).await.ok();
                }
            }
            sleep(LAST_PIECES).await;
        };
        // The ports close at the start of the wait, and the connections at its end.
        tokio::select! {
            biased;
            () = async { quiet.await; pending::<()>().await } => {}
            () = end => {}
        }
    }
}

/// Where the requests come in.
struct Door {
    app: Val,
    config: Arc<Config>,
    work: Arc<Work>,
    world: World,
}

impl Door {
    async fn answer(&self, ends: &Ends, request: Request) -> Response {
        let scope = scope_of(&request, ends, false);
        let (request, answer) = http::open(request.into_body());
        let functions = functions(&request);
        self.start(scope, functions, async move |is_failed| {
            request.end(is_failed).await;
        });
        let mut answer = answer.await;
        if ends.is_old() {
            let close = HeaderValue::from_static("close");
            answer.headers_mut().insert(header::CONNECTION, close);
        }
        answer
    }

    async fn open(&self, ends: &Ends, request: Request) -> Response {
        let scope = scope_of(&request, ends, true);
        let (line, answer) = match line::open(request, self.config.sockets) {
            Ok(opened) => opened,
            Err(answer) => return answer,
        };
        self.work.remember(&line);
        let functions = functions(&line);
        self.start(scope, functions, async move |is_failed| {
            line.end(is_failed).await;
        });
        answer.await
    }

    /// Lets the application work on a request, on the event loop.
    fn start<E>(
        &self,
        scope: Arc<ferrmes_objects::Dict>,
        [receive, send]: [Val; 2],
        end: impl FnOnce(bool) -> E + Send + 'static,
    ) where
        E: Future<Output = ()> + Send + 'static,
    {
        let (app, own) = (self.app.clone(), self.world.clone());
        let args = Args::new([Val::Dict(scope), receive, send]);
        let task = self
            .world
            .start_on_loop(async move { own.run(&app, args).await });
        lock(&self.work.running).push(task.clone());
        let (own, work) = (self.world.clone(), Arc::clone(&self.work));
        self.work.tasks.spawn(async move {
            let result = own.wait(task.clone()).await;
            lock(&work.running).retain(|known| !known.is_equal(&task));
            match &result {
                Ok(Val::None) => {}
                Ok(value) => {
                    let shown = value.to_text();
                    error!(target: LOG, "ASGI callable should return None, but returned '{shown}'.");
                }
                Err(error) if is_gone(error) => {}
                Err(error) => error!(target: LOG, "Exception in ASGI application\n{error}"),
            }
            end(result.is_err()).await;
        });
    }
}

/// The application wrote to a client that is gone.
fn is_gone(error: &Error) -> bool {
    error.class() == "uvicorn.protocols.utils:ClientDisconnected"
}

impl Object for Server {
    fn class(&self) -> &'static str {
        "uvicorn.server:Server"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "config" => Val::Object(Arc::clone(&self.config) as _),
            "lifespan" => lock(&self.lifespan).clone(),
            "started" => self.has_started.load(Ordering::Relaxed).into(),
            "should_exit" => (*self.should_exit.borrow()).into(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "lifespan" => *lock(&self.lifespan) = value,
            "should_exit" => {
                self.should_exit.send_replace(value.is_true());
            }
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        ["startup", "main_loop", "shutdown"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let own = world.clone();
            Ok(match name {
                "startup" => world.later(async move {
                    self.start(args.need(0, "sockets")?, &own)?;
                    Ok(Val::None)
                }),
                "main_loop" => world.later(async move {
                    let mut should_exit = self.should_exit.subscribe();
                    should_exit.wait_for(|should_exit| *should_exit).await.ok();
                    Ok(Val::None)
                }),
                "shutdown" => world.later(async move {
                    let sockets = args.get(0, "sockets").cloned().unwrap_or_default();
                    let sockets = match sockets {
                        Val::List(sockets) => sockets.items().clone(),
                        Val::Tuple(sockets) => sockets.to_vec(),
                        _ => Vec::new(),
                    };
                    for socket in &sockets {
                        own.call(socket, "close", Args::default()).await?;
                    }
                    self.stop(&own).await;
                    Ok(Val::None)
                }),
                _ => return Err(no_field(self.class(), name)),
            })
        })
    }
}
