//! A port for a test whose program must know the number before it starts.

use std::{
    net::TcpListener,
    process,
    sync::atomic::{AtomicU16, Ordering},
};

/// A port that no program uses, and that no other scenario gets. The system gives higher numbers to a program that asks
/// for any port, so nobody takes it before the scenario needs it.
pub(crate) fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    loop {
        // Two runs of this test at the same time start at different numbers.
        let number =
            (process::id() * 500 + u32::from(NEXT.fetch_add(1, Ordering::Relaxed))) % 12_000;
        let port = 20_000 + u16::try_from(number).unwrap();
        if TcpListener::bind(("0.0.0.0", port)).is_ok() {
            return port;
        }
    }
}
