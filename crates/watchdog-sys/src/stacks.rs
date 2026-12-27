//! Stack sampling for a process that is already committed to a hard exit.

use std::{
    ffi::c_void,
    fmt::Write,
    io, ptr,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

const FRAMES: usize = 100;
const FRAME_LIMIT: i32 = 100;
const SIGNAL: libc::c_int = libc::SIGURG;
const WRITING: usize = usize::MAX;
const READY: usize = usize::MAX - 1;
static TARGET: AtomicUsize = AtomicUsize::new(0);
static LEN: AtomicUsize = AtomicUsize::new(0);
static STACK: [AtomicUsize; FRAMES] = [const { AtomicUsize::new(0) }; FRAMES];

/// Captures native stacks in the current process. Only call from the forensic path, when a separate thread will
/// hard-exit the process if the system unwinder gets stuck. No signal handler is installed during ordinary startup.
///
/// # Errors
/// Returns an OS error if thread enumeration or installing the stack sampling handler fails.
pub fn before_exit() -> io::Result<String> {
    let threads = platform::threads()?;
    prime_unwinder();
    install()?;
    let mut dump = String::new();
    let until = Instant::now() + Duration::from_secs(3);
    for thread in threads.iter().take(100) {
        let id = thread.id();
        let _line = writeln!(dump, "Thread {id}:");
        let frames = (Instant::now() < until).then(|| capture(thread)).flatten();
        if let Some(frames) = frames {
            for frame in frames {
                let _line = writeln!(dump, "  {}", show_frame(frame));
            }
        } else {
            let _line = writeln!(dump, "  native stack unavailable");
        }
    }
    Ok(dump)
}

#[expect(
    unsafe_code,
    reason = "backtrace writes at most one pointer into the provided slot"
)]
fn prime_unwinder() {
    let mut address = ptr::null_mut::<c_void>();
    // Load the unwinder before it can interrupt another thread that holds the loader lock.
    unsafe { libc::backtrace(&raw mut address, 1) };
}

fn capture(thread: &platform::Thread) -> Option<Vec<usize>> {
    let id = thread.id();
    TARGET.store(id, Ordering::Release);
    if id == platform::current() {
        sample(SIGNAL);
    } else if !thread.request() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(25);
    loop {
        let state = TARGET.load(Ordering::Acquire);
        if state == READY {
            let frames = LEN.load(Ordering::Relaxed);
            return Some(
                STACK
                    .iter()
                    .take(frames)
                    .map(|pc| pc.load(Ordering::Relaxed))
                    .collect(),
            );
        }
        // A sampler that won the slot after unwinding now only publishes atomic values.
        if state != WRITING
            && Instant::now() >= deadline
            && TARGET
                .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            return None;
        }
        thread::park_timeout(Duration::from_millis(1));
    }
}

#[expect(
    unsafe_code,
    reason = "sigaction associates one C ABI handler with SIGURG only on the fatal path"
)]
fn install() -> io::Result<()> {
    // SAFETY: sigset_t is initialized by sigemptyset before being passed to the OS.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = sample as *const () as usize;
    action.sa_flags = libc::SA_RESTART;
    let result = unsafe {
        libc::sigemptyset(&raw mut action.sa_mask);
        libc::sigaction(SIGNAL, &raw const action, ptr::null_mut())
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[expect(
    unsafe_code,
    reason = "the platform unwinder writes at most FRAME_LIMIT pointers into the stack array"
)]
extern "C" fn sample(_signal: libc::c_int) {
    let id = platform::current();
    if id == 0 || TARGET.load(Ordering::Acquire) != id {
        return;
    }
    let mut addresses = [ptr::null_mut::<c_void>(); FRAMES];
    // The unwinder may take a native lock. Only the independent, lock-free exit escort bounds this call.
    let count = unsafe { libc::backtrace(addresses.as_mut_ptr(), FRAME_LIMIT) };
    if TARGET
        .compare_exchange(id, WRITING, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let count = usize::try_from(count).unwrap_or_default().min(FRAMES);
    for (pc, value) in STACK.iter().zip(addresses).take(count) {
        pc.store(value.addr(), Ordering::Relaxed);
    }
    LEN.store(count, Ordering::Relaxed);
    TARGET.store(READY, Ordering::Release);
}

#[expect(
    unsafe_code,
    reason = "dladdr maps a sampled instruction address without dereferencing it"
)]
fn show_frame(address: usize) -> String {
    use std::ffi::CStr;

    let mut info = std::mem::MaybeUninit::<libc::Dl_info>::uninit();
    // SAFETY: dladdr initializes info on success and reports null for unavailable names.
    let result = unsafe { libc::dladdr(ptr::without_provenance(address), info.as_mut_ptr()) };
    if result == 0 {
        return format!("{address:#x}");
    }
    let info = unsafe { info.assume_init() };
    let name = |pointer: *const libc::c_char| {
        if pointer.is_null() {
            return std::borrow::Cow::Borrowed("?");
        }
        unsafe { CStr::from_ptr(pointer) }.to_string_lossy()
    };
    let file = name(info.dli_fname);
    let symbol = name(info.dli_sname);
    let offset = address.saturating_sub(info.dli_fbase.addr());
    format!("{address:#x} {symbol} ({file}+{offset:#x})")
}

#[cfg(target_os = "linux")]
mod platform {
    use std::{fs, io};

    pub(super) struct Thread(libc::pid_t);

    impl Thread {
        pub(super) fn id(&self) -> usize {
            usize::try_from(self.0).unwrap_or_default()
        }

        #[expect(
            unsafe_code,
            reason = "tgkill is restricted to a thread of this process"
        )]
        pub(super) fn request(&self) -> bool {
            unsafe { libc::syscall(libc::SYS_tgkill, libc::getpid(), self.0, super::SIGNAL) == 0 }
        }
    }

    #[expect(
        unsafe_code,
        reason = "gettid takes no arguments and only returns the current thread ID"
    )]
    pub(super) fn current() -> usize {
        usize::try_from(unsafe { libc::syscall(libc::SYS_gettid) }).unwrap_or_default()
    }

    pub(super) fn threads() -> io::Result<Vec<Thread>> {
        let files = fs::read_dir("/proc/self/task")?;
        let mut ids: Vec<_> = files
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .map(Thread)
            .collect();
        ids.sort_unstable_by_key(Thread::id);
        Ok(ids)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::{io, ptr};

    #[expect(
        unsafe_code,
        reason = "Mach C ABI for the task port and releasing a send right"
    )]
    unsafe extern "C" {
        static mach_task_self_: libc::mach_port_t;
        fn mach_port_deallocate(
            task: libc::mach_port_t,
            port: libc::mach_port_t,
        ) -> libc::kern_return_t;
    }

    pub(super) struct Thread {
        port: libc::thread_act_t,
        pthread: libc::pthread_t,
        id: usize,
    }

    impl Thread {
        pub(super) fn id(&self) -> usize {
            self.id
        }

        #[expect(
            unsafe_code,
            reason = "pthread_kill targets a thread found in this task"
        )]
        pub(super) fn request(&self) -> bool {
            // A Mach send right can outlive the pthread. Darwin validates the pthread against its live list.
            unsafe { libc::pthread_kill(self.pthread, super::SIGNAL) == 0 }
        }
    }

    impl Drop for Thread {
        #[expect(
            unsafe_code,
            reason = "task_threads returns one send right that the caller must release per thread"
        )]
        fn drop(&mut self) {
            unsafe { mach_port_deallocate(mach_task_self_, self.port) };
        }
    }

    #[expect(
        unsafe_code,
        reason = "pthread_threadid_np writes the current thread id into a local integer"
    )]
    pub(super) fn current() -> usize {
        let mut id = 0;
        unsafe { libc::pthread_threadid_np(0, &raw mut id) };
        usize::try_from(id).unwrap_or_default()
    }

    #[expect(
        unsafe_code,
        reason = "task_threads returns a Mach-owned list valid until vm_deallocate"
    )]
    pub(super) fn threads() -> io::Result<Vec<Thread>> {
        let mut list: libc::thread_act_array_t = ptr::null_mut();
        let mut count = 0;
        let task = unsafe { mach_task_self_ };
        let result = unsafe { libc::task_threads(task, &raw mut list, &raw mut count) };
        if result != libc::KERN_SUCCESS {
            return Err(io::Error::other(format!("task_threads: {result}")));
        }
        let count = usize::try_from(count).map_err(io::Error::other)?;
        let mut threads = Vec::with_capacity(count);
        if !list.is_null() {
            for &port in unsafe { std::slice::from_raw_parts(list, count) } {
                let pthread = unsafe { libc::pthread_from_mach_thread_np(port) };
                let mut id = 0;
                if pthread != 0
                    && unsafe { libc::pthread_threadid_np(pthread, &raw mut id) } == 0
                    && let Ok(id) = usize::try_from(id)
                {
                    threads.push(Thread { port, pthread, id });
                } else {
                    unsafe { mach_port_deallocate(task, port) };
                }
            }
            unsafe {
                libc::vm_deallocate(
                    task,
                    list.addr(),
                    count * std::mem::size_of::<libc::thread_act_t>(),
                )
            };
        }
        Ok(threads)
    }
}
