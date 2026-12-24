//! What Git says about a folder: the branch, and the folder at the top of the repository. The answer "no repository"
//! holds for a short time only, because a person can make one there.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::Path,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    super::{
        loose::Items,
        step::{Step, new},
    },
    paths::split,
};
use crate::{
    python::strip,
    rules::{Rule, live::Live, macros::inner},
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.git_probe:run_git", |call| {
        let any = Live::name(&call, "tui_gateway.git_probe:bounded_git_probe");
        let folder: Option<String> = call.get("cwd")?;
        let words: Items<String> = call.get("args")?;
        async {
            let folder = folder.unwrap_or_default();
            if !Path::new(&folder).is_dir() {
                return Ok(String::new());
            }
            let mut line = vec!["git".to_owned(), "-C".to_owned(), folder];
            line.extend(words.into_vec());
            any.call_named("", [line], json!({"timeout": LONGEST_SECONDS}))
                .await
        }
        .await
    }),
    function!("tui_gateway.git_probe:branch", |call| {
        let git = Git::of(&call);
        let folder: Option<String> = call.get("cwd")?;
        git.branch(&folder.unwrap_or_default()).await
    }),
    function!("tui_gateway.git_probe:repo_root", |call| {
        let git = Git::of(&call);
        let folder: Option<String> = call.get("cwd")?;
        git.top(&folder.unwrap_or_default()).await
    }),
    function!("tui_gateway.git_probe:common_repo_root", |call| {
        let git = Git::of(&call);
        let folder: Option<String> = call.get("cwd")?;
        git.main(&folder.unwrap_or_default()).await
    }),
    function!("tui_gateway.git_probe:resolve", |call| {
        let git = Git::of(&call);
        let folder: Option<String> = call.get("cwd")?;
        async {
            let folder = folder.unwrap_or_default();
            let here = git.top(&folder).await?;
            if here.is_empty() {
                return Ok(None);
            }
            let main = git.main(&folder).await?;
            let main = if main.is_empty() { here.clone() } else { main };
            Step::Ok(Some(json!({"repo_root": main, "worktree_root": here})))
        }
        .await
    }),
    function!("tui_gateway.git_probe:_RootCache.unsettled", |call| {
        let folders: Vec<String> = call.get("cwds")?;
        let slots = slots();
        let known = |key: &str| {
            let slot = slots.get(key)?.try_lock().ok()?;
            slot.as_ref().filter(|known| known.holds()).cloned()
        };
        let open = folders.into_iter().filter(|folder| {
            let is_settled = known(folder)
                .is_some_and(|here| here.root.is_empty() || known(&key_of_main(folder)).is_some());
            !is_settled
        });
        let open: Vec<String> = open.collect();
        Step::Ok(open)
    }),
    inner!("tui_gateway.git_probe:invalidate", |call| async {
        // Something changed a repository, for example a new worktree.
        let known = Live::name(call, "tui_gateway.git_probe:_cache");
        known.call::<()>("invalidate", ()).await
    }),
    inner!("tui_gateway.git_probe:_warm_executor", |call| async {
        threads(&Live::name(call, POOL)).await
    }),
    inner!("tui_gateway.git_probe:warm_roots", |call| async {
        let any = Live::name(call, "tui_gateway.git_probe:resolve");
        find_all(&any, &Live::argument(call, "cwds")).await
    }),
    function!("tui_gateway.git_probe:_RootCache.invalidate", |_call| {
        slots().clear();
        Step::Ok(())
    }),
];

const POOL: &str = "tui_gateway.git_probe:_warm_pool";
/// How many programs of Git run at the same time.
const MOST: &str = "tui_gateway.git_probe:_WARM_WORKERS";
const LONGEST_SECONDS: f64 = 1.5;

/// The folder at the top of a repository. It is empty when there is no repository.
#[derive(Clone)]
struct Known {
    root: String,
    until: Option<Instant>,
}

impl Known {
    fn holds(&self) -> bool {
        self.until.is_none_or(|until| until > Instant::now())
    }
}

/// While one call asks Git for a folder, the others wait for its answer.
type Slot = Arc<tokio::sync::Mutex<Option<Known>>>;

/// It is `tui_gateway.git_probe:_RootCache.__init__` of Hermes, once for the process.
/// Python makes a new one in a copy of the process, see `tui_gateway.git_probe:_reset_after_fork` of Hermes. Rust starts
/// each program without such a copy.
static SLOTS: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(Mutex::default);

fn slots() -> MutexGuard<'static, HashMap<String, Slot>> {
    SLOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key_of_main(folder: &str) -> String {
    format!("common:{folder}")
}

/// The threads that wait for Git. The first call makes them.
async fn threads<'a>(pool: &Live<'a>) -> Step<Live<'a>> {
    let find = async {
        if let Some(threads) = pool.child("").await? {
            return Ok(threads);
        }
        let most: Value = pool.other(MOST).field("").await?;
        let named = json!({"max_workers": most, "thread_name_prefix": "git-warm"});
        let make = pool.other("tui_gateway.git_probe:ThreadPoolExecutor");
        let threads = make.part_of_named("", (), named).await?;
        let module = new(
            "importlib:import_module",
            ["tui_gateway.git_probe"],
            json!({}),
        );
        let set = pool.other("builtins:setattr");
        set.call::<()>("", (module, "_warm_pool", &threads)).await?;
        Ok(threads)
    };
    let lock = pool.other("tui_gateway.git_probe:_warm_pool_lock");
    lock.hold("", find).await
}

/// Asks for the repositories of many folders at the same time. A list of chats has hundreds of folders.
async fn find_all(resolve: &Live<'_>, folders: &Live<'_>) -> Step<()> {
    let folders: Vec<Option<String>> = resolve.function("builtins:list", [folders]).await?;
    let folders = folders.into_iter().flatten();
    let folders: BTreeSet<_> = folders.map(|folder| strip(&folder).to_owned()).collect();
    let folders: Vec<_> = folders
        .into_iter()
        .filter(|folder| !folder.is_empty())
        .collect();
    let known = resolve.other("tui_gateway.git_probe:_cache");
    let open: Vec<String> = known.call("unsettled", [&folders]).await?;
    match &open[..] {
        // The other threads of Python get their turn before the long work with the list.
        [] if folders.len() > 1 => resolve.function("time:sleep", [0]).await,
        [] => Ok(()),
        [folder] => resolve.call::<IgnoredAny>("", [folder]).await.map(drop),
        _ => {
            let threads = resolve.other("tui_gateway.git_probe:_warm_executor");
            let threads = threads.part_of("", ()).await?;
            let all = threads.part_of("map", (resolve, open)).await?;
            resolve
                .function::<IgnoredAny>("builtins:list", [all])
                .await
                .map(drop)
        }
    }
}

struct Git<'a> {
    run: Live<'a>,
}

impl<'a> Git<'a> {
    fn of(call: &'a crate::rules::Call) -> Self {
        Self {
            run: Live::name(call, "tui_gateway.git_probe:run_git"),
        }
    }

    async fn says(&self, folder: &str, words: &[&str]) -> Step<String> {
        let line: Vec<&str> = [folder].into_iter().chain(words.iter().copied()).collect();
        self.run.call("", line).await
    }

    async fn branch(&self, folder: &str) -> Step<String> {
        let name = self.says(folder, &["branch", "--show-current"]).await?;
        if name.is_empty() {
            self.says(folder, &["rev-parse", "--short", "HEAD"]).await
        } else {
            Ok(name)
        }
    }

    /// The top of the checkout. Each linked worktree has its own.
    async fn top(&self, folder: &str) -> Step<String> {
        if folder.is_empty() {
            return Ok(String::new());
        }
        self.kept(folder.to_owned(), async || {
            self.says(folder, &["rev-parse", "--show-toplevel"]).await
        })
        .await
    }

    /// The top of the main checkout. All worktrees have the same.
    async fn main(&self, folder: &str) -> Step<String> {
        // This answer is known more often, and spares a second start of Git for a folder without a repository.
        let top = self.top(folder).await?;
        if top.is_empty() {
            return Ok(top);
        }
        self.kept(key_of_main(folder), async || {
            let words = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
            let git = self.says(folder, &words).await?;
            let real = fs::canonicalize(&git).ok();
            let git = real
                .and_then(|real| real.into_os_string().into_string().ok())
                .unwrap_or(git);
            Ok(match split(&git) {
                (main, ".git") => main.replace(std::path::MAIN_SEPARATOR, "/"),
                _ => top,
            })
        })
        .await
    }

    /// It is `tui_gateway.git_probe:_RootCache.resolve` of Hermes.
    async fn kept(&self, key: String, ask: impl AsyncFnOnce() -> Step<String>) -> Step<String> {
        let slot = slots().entry(key).or_default().clone();
        let mut slot = slot.lock().await;
        if let Some(known) = slot.as_ref().filter(|known| known.holds()) {
            return Ok(known.root.clone());
        }
        let answer = ask().await;
        let root = answer.as_deref().unwrap_or_default().to_owned();
        let until = if root.is_empty() {
            let seconds: f64 = self
                .run
                .other("tui_gateway.git_probe:_NEG_TTL")
                .field("")
                .await?;
            Some(Instant::now() + Duration::from_secs_f64(seconds))
        } else {
            None
        };
        *slot = Some(Known { root, until });
        answer
    }
}
