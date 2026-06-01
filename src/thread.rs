// v0.0.1
// src/thread.rs
use crate::{
    context::Context,
    flags::ThreadFlags,
    ids::{ProcessId, ThreadId},
    priority::{Priority, SchedulingStats},
    stack::KernelStack,
    state::ThreadState,
};

/// A schedulable unit of execution within a process.
///
/// One `Thread` exists per OS thread. `cephalopod` holds references to
/// `Thread` instances in its run queues. The kernel proper creates and
/// destroys them; `cephalopod` only mutates `state`, `context`, and `stats`.
///
/// # Field access from interrupt context
/// `context` and `state` may be read or written from the timer IRQ handler
/// (interrupt context). All such accesses must go through the `spin::Mutex`
/// wrappers or use atomic operations. Do not add bare mutable fields that
/// can race with the scheduler tick.
pub struct Thread {
    pub id:      ThreadId,
    pub owner:   ProcessId,
    pub flags:   spin::Mutex<ThreadFlags>,
    pub state:   spin::Mutex<ThreadState>,
    pub context: spin::Mutex<Context>,
    pub priority: Priority,
    pub stats:   spin::Mutex<SchedulingStats>,

    /// Kernel stack. Owned by this thread for its entire lifetime.
    /// `stack.top()` is the value written to `TSS.rsp0` whenever this
    /// thread is scheduled onto a CPU core.
    pub stack: KernelStack,
}

impl Thread {
    /// Create a new thread belonging to `owner`, with its entry point at
    /// `entry_point` (a kernel virtual address).
    ///
    /// # Safety
    /// `entry_point` must be a valid kernel function pointer. The thread is
    /// not scheduled until `cephalopod` places it on a run queue.
    #[cfg(feature = "alloc")]
    pub unsafe fn new(owner: ProcessId, entry_point: u64, priority: Priority) -> Self {
        let stack = KernelStack::new();
        let context = unsafe { Context::new_thread(stack.top(), entry_point) };

        Self {
            id:       ThreadId::new(),
            owner,
            flags:    spin::Mutex::new(ThreadFlags::MAIN_THREAD),
            state:    spin::Mutex::new(ThreadState::Created),
            context:  spin::Mutex::new(context),
            priority,
            stats:    spin::Mutex::new(SchedulingStats::default()),
            stack,
        }
    }

    /// The stack top address to write into `TSS.rsp0` when this thread
    /// is scheduled. Called by `cephalopod` on every context switch.
    pub fn kernel_stack_top(&self) -> u64 {
        self.stack.top()
    }
}

impl core::fmt::Debug for Thread {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Thread")
            .field("id",    &self.id)
            .field("owner", &self.owner)
            .field("state", &*self.state.lock())
            .field("priority", &self.priority)
            .finish()
    }
}
