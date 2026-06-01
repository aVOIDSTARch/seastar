// v0.0.1
// src/flags.rs
use bitflags::bitflags;

bitflags! {
    /// Per-process flags. Accessed from interrupt context; use atomic operations
    /// or a spin lock when modifying from multiple contexts.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ProcessFlags: u32 {
        /// Process is a kernel process (ring 0 only; no user address space).
        const KERNEL_PROCESS   = 1 << 0;
        /// Process has called exit() but has not been reaped.
        const EXITING          = 1 << 1;
        /// Process is being traced (e.g., via a future ptrace equivalent).
        const TRACED           = 1 << 2;
        /// Process has received a signal that has not yet been delivered.
        const SIGNAL_PENDING   = 1 << 3;
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ThreadFlags: u32 {
        /// Thread is the main thread of its process.
        const MAIN_THREAD      = 1 << 0;
        /// Thread has called exit() or been cancelled.
        const EXITING          = 1 << 1;
        /// FPU/SIMD state is stale; must restore before first FPU instruction.
        /// Used by the lazy FPU switch path in `cephalopod`.
        const FPU_STATE_DIRTY  = 1 << 2;
        /// Thread is currently executing in a kernel syscall path.
        const IN_SYSCALL       = 1 << 3;
    }
}
