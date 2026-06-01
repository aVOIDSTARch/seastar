// v0.0.1
// src/state.rs

/// The lifecycle state of a process.
///
/// Transitions:
///   Created → Ready (when initial thread is scheduled)
///   Ready ↔ Running (scheduler decision)
///   Running → Blocked (syscall, I/O wait, mutex)
///   Blocked → Ready (event delivery)
///   Running → Zombie (exit() called; resources not yet reaped)
///   Zombie → (destroyed, no further state)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    /// Allocated but not yet on any run queue. Initial state.
    Created,
    /// On a run queue; eligible to run.
    Ready,
    /// Currently executing on a CPU core.
    Running,
    /// Waiting for an event. Not on any run queue.
    Blocked(BlockedReason),
    /// `exit()` called. Waiting for parent to reap exit status.
    Zombie,
}

/// The lifecycle state of an individual thread.
///
/// Mirrors `ProcessState` but at thread granularity. A process is `Running`
/// if any of its threads is `Running`; `Blocked` if all threads are `Blocked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    Created,
    Ready,
    Running,
    Blocked(BlockedReason),
    /// Thread has exited. Not yet joined by another thread.
    Dead,
}

/// Why a thread is blocked. Passed to the scheduler so it can efficiently
/// wake threads on the correct event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockedReason {
    /// Waiting for a specific duration (sleep, timeout).
    Sleep,
    /// Waiting on a mutex, semaphore, or condition variable.
    Synchronisation,
    /// Waiting for I/O completion (disk, network, keyboard).
    Io,
    /// Waiting for a child process to exit.
    WaitChild,
    /// Reason not categorised; scheduler treats as opaque.
    Other,
}
