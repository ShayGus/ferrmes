//! The application, and the server that runs it.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::Local;
use ferrmes_net::server::{
    self, NotFree, Server,
    axum::{self, extract::Request as Wire, response::Response},
};
use ferrmes_objects::{Args, Error, Object, Result, Table, Val, World};
use futures_util::future::BoxFuture;
use tokio::sync::oneshot;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{error, info};

use super::{
    answer::Answer,
    request::{Request, address, storage},
    router::Router,
};
use crate::common::{given, itself, lock, no_field, raise, seconds, text_of};

/// The largest body when Hermes gives no other limit.
const MOST: usize = 1024 * 1024;
/// So long a server waits for its last answers.
const LAST_ANSWERS: Duration = Duration::from_mins(1);

struct Application {
    router: Arc<Router>,
    /// The functions between the server and a handler. The first one is the outer one.
    between: Vec<Val>,
    most: Val,
    /// `app["name"]`
    kept: Mutex<Table>,
}

pub(super) fn application(args: &Args) -> Val {
    let between = match args.named("middlewares") {
        Some(Val::List(list)) => list.items().clone(),
        Some(Val::Tuple(items)) => items.to_vec(),
        _ => Vec::new(),
    };
    let most = given(args, "client_max_size").cloned();
    Val::object(Application {
        router: Arc::default(),
        between,
        most: most.unwrap_or_else(|| MOST.into()),
        kept: Mutex::default(),
    })
}

impl Application {
    async fn answer(self: Arc<Self>, request: Arc<Request>, world: &World) -> Result {
        let (handler, parts) = match self.router.find(&request) {
            Ok(found) => found,
            // The functions between see this answer too.
            Err(error) => (Val::object(Refuse(error)), Vec::new()),
        };
        request.enter(itself(&self), parts);
        let handler = self.between.iter().rfold(handler, |next, function| {
            let function = function.clone();
            Val::object(Before { function, next })
        });
        world.run(&handler, Args::new([itself(&request)])).await
    }
}

impl Object for Application {
    fn class(&self) -> &'static str {
        "aiohttp.web_app:Application"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "router" => Some(itself(&self.router)),
            "_client_max_size" => Some(self.most.clone()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        [
            "freeze",
            "_handle",
            "get",
            "__getitem__",
            "__setitem__",
            "__contains__",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                // Nobody adds a route after this.
                "freeze" => Ok(Val::None),
                "_handle" => {
                    let request = args.need(0, "request")?.as_object::<Request>();
                    let request =
                        request.ok_or_else(|| raise("builtins:TypeError", "no Request"))?;
                    let own = world.clone();
                    Ok(world.later(async move { self.answer(request, &own).await }))
                }
                name => storage(&self.kept, name, &args)
                    .unwrap_or_else(|| Err(no_field(self.class(), name))),
            }
        })
    }
}

/// The handler when there is none for the address.
struct Refuse(Error);

impl Object for Refuse {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, world: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move { Ok(world.later(async move { Err(self.0.clone()) })) })
    }
}

/// A function between, together with the handler that comes after it.
struct Before {
    function: Val,
    next: Val,
}

impl Object for Before {
    fn class(&self) -> &'static str {
        "functools:partial"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        let args = args.with("handler", self.next.clone());
        Box::pin(async move { world.call(&self.function, "__call__", args).await })
    }
}

/// `AppRunner`: an application with the places where it listens.
struct Runner {
    app: Arc<Application>,
    world: World,
    /// The log gets one line for each request.
    logs: bool,
    last_answers: Duration,
    sites: Mutex<Vec<Arc<Site>>>,
    /// The handlers that run, and their end.
    work: TaskTracker,
    end: CancellationToken,
}

pub(super) fn runner(args: &Args, world: &World) -> Result {
    let app = args.need(0, "app")?.as_object::<Application>();
    let app = app.ok_or_else(|| {
        let text = "The first argument should be web.Application instance";
        raise("builtins:TypeError", text)
    })?;
    let last_answers = given(args, "shutdown_timeout").and_then(seconds);
    Ok(Val::object(Runner {
        app,
        world: world.clone(),
        logs: given(args, "access_log").is_none_or(|log| !log.is_none()),
        last_answers: last_answers.unwrap_or(LAST_ANSWERS),
        sites: Mutex::default(),
        work: TaskTracker::new(),
        end: CancellationToken::new(),
    }))
}

impl Runner {
    /// The answer of the application. The handler can go on after it, as with an answer that goes out piece by piece.
    fn take(self: Arc<Self>, wire: Wire) -> oneshot::Receiver<Response> {
        let (request, answer) = Request::of(wire, self.app.most.clone());
        let own = Arc::clone(&self);
        let task = self.world.start_on_loop(async move {
            own.work_on(Arc::clone(&request)).await;
            request.drop_rest().await;
            Ok(Val::None)
        });
        let (work, end, world) = (self.work.clone(), self.end.clone(), self.world.clone());
        work.spawn(async move {
            let result = end.run_until_cancelled(world.wait(task.clone())).await;
            if result.is_none() {
                world.call(&task, "cancel", Args::default()).await.ok();
                world.wait(task).await.ok();
            }
        });
        answer
    }

    async fn work_on(&self, request: Arc<Request>) {
        let start = Local::now();
        let result = Arc::clone(&self.app).answer(Arc::clone(&request), &self.world);
        let answer = match result.await {
            Ok(value) => {
                let Some(answer) = value.as_object::<Answer>() else {
                    let shown = value.repr();
                    error!(target: "aiohttp.server", "Web-handler should return a response instance, got {shown}");
                    request.door.send(server::plain(500));
                    return;
                };
                answer
            }
            // The end of the server came first.
            Err(error)
                if self
                    .world
                    .comes_from(error.class(), "asyncio.exceptions:CancelledError") =>
            {
                return;
            }
            Err(error) => match Answer::of_error(&error) {
                Some(answer) => answer,
                None => return self.broken(&request, &error).await,
            },
        };
        answer.finish(&request).await;
        if self.logs {
            let header = |name| request.header(name).unwrap_or_else(|| "-".to_owned());
            // `hermes logs` hides the passwords in these lines. It knows them by the name of the logger.
            info!(
                target: "aiohttp.access",
                "{} {} \"{}\" {} {} \"{}\" \"{}\"",
                request.remote(),
                start.format("[%d/%b/%Y:%H:%M:%S %z]"),
                request.first_line(),
                answer.status(),
                answer.size(),
                header("Referer"),
                header("User-Agent"),
            );
        }
    }

    /// The handler ended with an error that is no answer.
    async fn broken(&self, request: &Request, error: &Error) {
        let is_late = self
            .world
            .comes_from(error.class(), "builtins:TimeoutError");
        error!(target: "aiohttp.server", "Error handling request from {}: {error}", request.remote());
        let open = lock(&request.door.open).take();
        if let Some(open) = open {
            open.fail().await;
        }
        request.door.send(if is_late {
            server::too_late()
        } else {
            server::problem(request.wire_headers.get("accept"))
        });
    }

    async fn stop(&self) {
        let sites = std::mem::take(&mut *lock(&self.sites));
        for site in sites {
            site.stop(self.last_answers).await;
        }
        self.end.cancel();
        self.work.close();
        self.work.wait().await;
    }
}

impl Object for Runner {
    fn class(&self) -> &'static str {
        "aiohttp.web_runner:AppRunner"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let sites = || lock(&self.sites).clone();
        Some(match name {
            "app" => itself(&self.app),
            "sites" => sites().iter().map(itself).collect(),
            "addresses" => sites()
                .iter()
                .flat_map(|site| site.addresses())
                .map(address)
                .collect(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["setup", "cleanup"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "setup" => world.later(async { Ok(Val::None) }),
                "cleanup" => world.later(async move {
                    self.stop().await;
                    Ok(Val::None)
                }),
                _ => return Err(no_field(self.class(), name)),
            })
        })
    }
}

/// `TCPSite`: a port that a runner listens on.
struct Site {
    runner: Arc<Runner>,
    host: Option<String>,
    port: u16,
    reuse: bool,
    server: Mutex<Option<Arc<Server>>>,
}

pub(super) fn site(args: &Args) -> Result {
    let runner = args.need(0, "runner")?.as_object::<Runner>();
    let runner = runner.ok_or_else(|| raise("builtins:TypeError", "no AppRunner"))?;
    let port = args.get(2, "port").map_or(Some(8080), Val::int);
    let port = port.and_then(|port| u16::try_from(port).ok());
    let port = port.ok_or_else(|| {
        let text = "bind(): port must be 0-65535.";
        raise("builtins:OverflowError", text)
    })?;
    Ok(Val::object(Site {
        runner,
        host: args.get(1, "host").map(text_of),
        port,
        reuse: args.named("reuse_address").is_none_or(Val::is_true),
        server: Mutex::default(),
    }))
}

impl Site {
    async fn start(self: Arc<Self>) -> Result<()> {
        let listeners = server::listen(self.host.as_deref(), self.port, self.reuse).await;
        let runner = Arc::clone(&self.runner);
        let app = axum::Router::new().fallback(async move |request: Wire| {
            let accept = request.headers().get("accept").cloned();
            let answer = runner.take(request).await;
            answer.unwrap_or_else(|_| server::problem(accept.as_ref()))
        });
        let server = listeners.and_then(|listeners| server::serve(app, listeners));
        let server = server.map_err(|error| {
            let text = error.to_string();
            let not_free = error
                .get_ref()
                .and_then(|error| error.downcast_ref::<NotFree>());
            let class = match error.kind() {
                std::io::ErrorKind::PermissionDenied => "builtins:PermissionError",
                _ => "builtins:OSError",
            };
            match not_free.and_then(NotFree::number) {
                Some(number) => {
                    let args = vec![Val::Int(number.into()), text.as_str().into()];
                    Error::with_args(class, args)
                        .with("errno", Val::Int(number.into()))
                        .with("strerror", text)
                }
                None => raise(class, &text),
            }
        })?;
        *lock(&self.server) = Some(Arc::new(server));
        lock(&self.runner.sites).push(Arc::clone(&self));
        Ok(())
    }

    async fn stop(&self, last_answers: Duration) {
        let server = lock(&self.server).take();
        if let Some(server) = server {
            server.stop_within(last_answers).await;
        }
    }

    fn addresses(&self) -> Vec<SocketAddr> {
        let server = lock(&self.server);
        server
            .as_ref()
            .map_or_default(|server| server.addresses().to_vec())
    }
}

impl Object for Site {
    fn class(&self) -> &'static str {
        "aiohttp.web_runner:TCPSite"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "port" => {
                let bound = self.addresses().first().map(SocketAddr::port);
                usize::from(bound.unwrap_or(self.port)).into()
            }
            "name" => {
                let host = self.host.as_deref().unwrap_or("0.0.0.0");
                format!("http://{host}:{}", self.port).into()
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["start", "stop"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "start" => world.later(async move { Ok(self.start().await?.into()) }),
                "stop" => world.later(async move {
                    self.stop(LAST_ANSWERS).await;
                    lock(&self.runner.sites).retain(|site| !Arc::ptr_eq(site, &self));
                    Ok(Val::None)
                }),
                _ => return Err(no_field(self.class(), name)),
            })
        })
    }
}
