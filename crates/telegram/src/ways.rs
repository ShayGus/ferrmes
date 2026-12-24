//! The ways of one client to the Telegram server.
//!
//! Some networks block the name of the server, or lose what goes to its IPv6 address. So a request first goes to the
//! address that worked last, then to the known IPv4 addresses, and at the end to the name of the server. A request that
//! Telegram can have does not go out again.

use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use tokio::time::Instant;

use super::{
    HOST,
    wire::{Answer, Fault, Request, Wire},
};

/// An address, or `None` for the name of the server.
type Way = Option<Ipv4Addr>;

fn shown(way: Way) -> String {
    way.map_or_else(|| HOST.to_owned(), |address| address.to_string())
}

/// All ways, the best one first. A broken IPv6 address gives no error, only a long wait, so the name comes last.
fn order(good: Option<Way>, addresses: &[Ipv4Addr]) -> Vec<Way> {
    let mut order: Vec<Way> = good.into_iter().collect();
    for way in addresses.iter().copied().map(Some).chain([None]) {
        if !order.contains(&way) {
            order.push(way);
        }
    }
    order
}

/// The part of the time for one way. The first one gets the most, and the others get the same.
fn share(rest: Duration, count: usize, index: usize) -> Duration {
    let left = u32::try_from(count - index).unwrap_or(u32::MAX);
    let part = rest / left;
    if index == 0 && left > 1 {
        rest.saturating_sub(part)
    } else {
        part
    }
}

struct State<W> {
    /// The connections of each way. A request that still runs keeps its own connections alive.
    pools: HashMap<Way, Arc<W>>,
    /// The way that worked last.
    good: Option<Way>,
    /// The way that failed last and its fault, until a request arrives again.
    fault: Option<(String, String)>,
}

/// The ways of one client. Each way has its own connections.
pub struct Ways<W> {
    make: Box<dyn Fn(Way) -> W + Send + Sync>,
    addresses: Vec<Ipv4Addr>,
    /// The time to connect that all ways share.
    budget: Duration,
    state: Mutex<State<W>>,
}

impl<W: Wire> Ways<W> {
    /// `make` makes the connections of one way. Without addresses there is only the name of the server, or the proxy.
    pub fn new(
        make: impl Fn(Option<Ipv4Addr>) -> W + Send + Sync + 'static,
        addresses: Vec<Ipv4Addr>,
        budget: Duration,
    ) -> Self {
        let state = State {
            pools: HashMap::new(),
            good: None,
            fault: None,
        };
        Self {
            make: Box::new(make),
            addresses,
            budget,
            state: Mutex::new(state),
        }
    }

    /// Changes the state. No step in here waits.
    fn state<T>(&self, change: impl FnOnce(&mut State<W>) -> T) -> T {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn pool(&self, way: Way) -> Arc<W> {
        self.state(|state| {
            let pool = state.pools.entry(way);
            pool.or_insert_with(|| Arc::new((self.make)(way))).clone()
        })
    }

    /// Lets go of the connections of a way, if they are still these.
    fn drop_pool(&self, way: Way, pool: &Arc<W>) -> bool {
        self.state(|state| {
            let is_same = state
                .pools
                .get(&way)
                .is_some_and(|now| Arc::ptr_eq(now, pool));
            if is_same {
                state.pools.remove(&way);
            }
            is_same
        })
    }

    /// Lets go of all connections. The next request makes new ones.
    pub fn close(&self) {
        self.state(|state| state.pools.clear());
    }

    /// Sends a request to Telegram. `is_usual` says that it goes to the usual server, which has more than one address.
    pub(crate) async fn send(&self, request: &Request, is_usual: bool) -> Result<Answer, Fault> {
        if is_usual && !self.addresses.is_empty() {
            return self.walk(request).await;
        }
        let pool = self.pool(None);
        let answer = pool.send(request).await;
        if matches!(&answer, Err(fault) if fault.kind.is_maybe_sent()) {
            self.drop_pool(None, &pool);
        }
        answer
    }

    /// Tries one way after the other, until Telegram answers.
    async fn walk(&self, request: &Request) -> Result<Answer, Fault> {
        let order = order(self.state(|state| state.good), &self.addresses);
        let begin = Instant::now();
        let mut faults: Vec<(String, Fault)> = Vec::new();
        for (index, way) in order.iter().copied().enumerate() {
            let rest = self.budget.saturating_sub(begin.elapsed());
            let time = share(rest, order.len(), index);
            if time.is_zero() && !faults.is_empty() {
                break;
            }
            let mut request = request.clone();
            request.limits.connect =
                Some(request.limits.connect.map_or(time, |limit| limit.min(time)));
            let pool = self.pool(way);
            match pool.send(&request).await {
                Ok(answer) => {
                    self.keep(way);
                    return Ok(answer);
                }
                Err(fault) => {
                    if fault.kind.is_maybe_sent() {
                        self.retire(way, &pool);
                    }
                    if !fault.kind.is_not_sent() {
                        if !faults.is_empty() {
                            let (way, fault) = (shown(way), fault.shown());
                            let what =
                                format!("failed on {way} ({fault}) after earlier paths failed");
                            warn(&what, &faults);
                        }
                        return Err(fault);
                    }
                    self.forget(way, &pool, &fault);
                    faults.push((shown(way), fault));
                }
            }
        }
        let what = if faults.len() == order.len() {
            "unreachable via all paths"
        } else {
            "connect budget exhausted before all paths were tried"
        };
        warn(what, &faults);
        // There is always a way, the name of the server. So one of them failed.
        Err(faults.pop().map_or_else(
            || {
                Fault::new(
                    super::wire::FaultKind::ConnectError,
                    "All connection attempts failed",
                )
            },
            |(_, fault)| fault,
        ))
    }

    /// The way works. The next request takes it first.
    fn keep(&self, way: Way) {
        let (fault, is_new) = self.state(|state| {
            let is_new = state.good != Some(way);
            state.good = Some(way);
            (state.fault.take(), is_new)
        });
        if let Some((failed, fault)) = fault {
            tracing::info!(
                "[Telegram] Telegram API transport recovered via {} after {failed} failed: {fault}",
                shown(way)
            );
        }
        if let (Some(address), true) = (way, is_new) {
            tracing::info!(
                "[Telegram] Using sticky IPv4 Telegram API path {address} (dual-stack hostname tried last — #87015)"
            );
        }
    }

    /// The way is not the good one any more, if it was.
    fn is_no_longer_good(&self, way: Way) -> bool {
        self.state(|state| state.good.take_if(|good| *good == way).is_some())
    }

    /// There was no connection on this way.
    fn forget(&self, way: Way, pool: &Arc<W>, fault: &Fault) {
        let text = fault.shown();
        self.state(|state| state.fault = Some((shown(way), text.clone())));
        if self.is_no_longer_good(way) {
            tracing::info!(
                "[Telegram] Sticky Telegram path {} failed; re-walking IPv4 literals before the hostname",
                shown(way)
            );
        }
        match way {
            None => tracing::info!("[Telegram] Dual-stack {HOST} path failed ({text})"),
            Some(address) => {
                tracing::info!("[Telegram] IPv4 Telegram API IP {address} failed: {text}");
            }
        }
        self.drop_pool(way, pool);
    }

    /// A request got lost after it left. The connections of this way must not serve another one.
    fn retire(&self, way: Way, pool: &Arc<W>) {
        if self.drop_pool(way, pool) {
            self.is_no_longer_good(way);
            tracing::info!(
                "[Telegram] Retired the {} pool after a failure past the request write",
                shown(way)
            );
        }
    }
}

fn warn(what: &str, faults: &[(String, Fault)]) {
    let all = faults
        .iter()
        .map(|(way, fault)| format!("{way} ({})", fault.shown()));
    let all = all.collect::<Vec<_>>().join("; ");
    tracing::warn!("[Telegram] Telegram API {what}: {all}");
}

#[cfg(test)]
mod tests {
    use super::{
        super::wire::{FaultKind, Limits},
        *,
    };

    const FIRST: Ipv4Addr = Ipv4Addr::new(149, 154, 166, 110);
    const SECOND: Ipv4Addr = Ipv4Addr::new(149, 154, 167, 220);

    /// What each way does, and which requests it got with which time to connect.
    #[derive(Clone, Default)]
    struct Net {
        faults: Arc<Mutex<HashMap<Way, FaultKind>>>,
        seen: Arc<Mutex<Vec<(Way, u64)>>>,
        pools: Arc<Mutex<Vec<Way>>>,
    }

    struct Pool(Net, Way);

    impl Wire for Pool {
        async fn send(&self, request: &Request) -> Result<Answer, Fault> {
            let Self(net, way) = self;
            let limit = request.limits.connect.unwrap();
            net.seen
                .lock()
                .unwrap()
                .push((*way, u64::try_from(limit.as_millis()).unwrap()));
            let fault = net.faults.lock().unwrap().get(way).copied();
            match fault {
                Some(kind) => {
                    if kind == FaultKind::ConnectTimeout {
                        tokio::time::sleep(limit).await;
                    }
                    Err(Fault::new(kind, ""))
                }
                None => Ok(Answer {
                    status: 200,
                    body: bytes::Bytes::new(),
                }),
            }
        }
    }

    impl Net {
        fn ways(&self) -> Ways<Pool> {
            let net = self.clone();
            let make = move |way| {
                net.pools.lock().unwrap().push(way);
                Pool(net.clone(), way)
            };
            Ways::new(make, vec![FIRST, SECOND], Duration::from_secs(15))
        }

        fn set(&self, way: Way, fault: Option<FaultKind>) {
            let mut faults = self.faults.lock().unwrap();
            match fault {
                Some(fault) => faults.insert(way, fault),
                None => faults.remove(&way),
            };
        }

        fn seen(&self) -> Vec<Way> {
            let seen = std::mem::take(&mut *self.seen.lock().unwrap());
            seen.into_iter().map(|(way, _)| way).collect()
        }
    }

    fn request() -> Request {
        let limit = Some(Duration::from_secs(10));
        Request {
            address: String::new(),
            form: None,
            limits: Limits {
                connect: limit,
                read: limit,
                write: limit,
                pool: limit,
            },
        }
    }

    #[tokio::test]
    async fn the_way_that_worked_last_comes_first() {
        let net = Net::default();
        let ways = net.ways();
        net.set(Some(FIRST), Some(FaultKind::ConnectError));
        ways.send(&request(), true).await.unwrap();
        assert_eq!(net.seen(), [Some(FIRST), Some(SECOND)]);
        ways.send(&request(), true).await.unwrap();
        assert_eq!(net.seen(), [Some(SECOND)]);
        net.set(Some(SECOND), Some(FaultKind::PoolTimeout));
        ways.send(&request(), true).await.unwrap();
        assert_eq!(net.seen(), [Some(SECOND), Some(FIRST), None]);
        ways.send(&request(), true).await.unwrap();
        assert_eq!(net.seen(), [None]);
    }

    #[tokio::test]
    async fn a_request_that_telegram_can_have_does_not_go_out_again() {
        let net = Net::default();
        let ways = net.ways();
        for fault in [FaultKind::ReadTimeout, FaultKind::RemoteProtocolError] {
            net.set(Some(FIRST), Some(fault));
            let answer = ways.send(&request(), true).await;
            assert_eq!(answer.unwrap_err().kind, fault);
            assert_eq!(net.seen(), [Some(FIRST)]);
        }
        net.set(Some(FIRST), None);
        ways.send(&request(), true).await.unwrap();
        ways.send(&request(), true).await.unwrap();
        // Each of the two faults took its connections away.
        assert_eq!(*net.pools.lock().unwrap(), [Some(FIRST); 3]);
    }

    #[tokio::test(start_paused = true)]
    async fn all_ways_share_the_time_to_connect() {
        let net = Net::default();
        let ways = net.ways();
        for way in [Some(FIRST), Some(SECOND), None] {
            net.set(way, Some(FaultKind::ConnectTimeout));
        }
        let begin = Instant::now();
        let answer = ways.send(&request(), true).await;
        assert_eq!(answer.unwrap_err().kind, FaultKind::ConnectTimeout);
        assert_eq!(begin.elapsed(), Duration::from_secs(15));
        let seen = net.seen.lock().unwrap().clone();
        assert_eq!(
            seen,
            [(Some(FIRST), 10_000), (Some(SECOND), 2500), (None, 2500)]
        );
    }

    #[tokio::test]
    async fn an_own_server_has_only_its_name() {
        let net = Net::default();
        let ways = net.ways();
        net.set(None, Some(FaultKind::ConnectError));
        assert!(ways.send(&request(), false).await.is_err());
        assert_eq!(net.seen(), [None]);
    }
}
