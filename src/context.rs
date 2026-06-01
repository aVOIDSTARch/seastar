// v0.0.1
// src/context.rs

/// Saved x86_64 register state for a suspended thread.
///
/// Only callee-saved registers appear here. Caller-saved registers
/// (rax, rcx, rdx, rsi, rdi, r8–r11) are the responsibility of the
/// interrupted code by the System V ABI — they are either saved by the
/// compiler on the thread's own stack, or considered dead at the switch point.
///
/// `rsp` is the kernel stack pointer at the moment the thread was suspended.
/// On resume, the context switcher loads this value into RSP and then pops
/// the remaining fields in the order they were pushed.
///
/// `rip` is not stored directly. Instead, the context switcher uses the
/// return address on the kernel stack — a `ret` instruction at the end of
/// the switch stub jumps to wherever the thread was last interrupted.
/// A newly created thread must have its entry point placed as a synthetic
/// return address at the top of its kernel stack before it is first scheduled.
///
/// # Alignment
/// `repr(C)` is required. The context switcher is assembly that accesses
/// fields at fixed offsets. Do not reorder fields without updating the
/// assembly in `cephalopod`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct Context {
    /// Kernel stack pointer at the point of suspension.
    /// This is the first field because the switch stub saves RSP before
    /// any other register, and loads it first on resume.
    pub rsp: u64,

    // Callee-saved general-purpose registers (System V AMD64 ABI).
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbx: u64,
    pub rbp: u64, // frame pointer; may be omitted if -Cno-frame-pointers, but keep for now
}

impl Context {
    /// Produce a zeroed context. Only valid as a placeholder before the
    /// context is properly initialised by the thread creation path.
    /// A thread with a zeroed context must never be scheduled.
    pub const fn zeroed() -> Self {
        Self {
            rsp: 0,
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
        }
    }

    /// Construct the initial context for a newly created thread.
    ///
    /// `stack_top` is the virtual address of the top of the thread's kernel
    /// stack (highest address; x86 stacks grow downward). The entry point
    /// address is placed as a synthetic return address at `stack_top - 8`
    /// so that the switch stub's `ret` jumps to it on first schedule.
    ///
    /// # Safety
    /// `stack_top` must point to mapped, writable kernel memory. The 8 bytes
    /// at `stack_top - 8` are written immediately by this function.
    pub unsafe fn new_thread(stack_top: u64, entry_point: u64) -> Self {
        // Place the entry point as a fake return address on the stack.
        let rsp = stack_top - 8;
        let ret_addr_slot = rsp as *mut u64;
        unsafe { ret_addr_slot.write(entry_point); }

        Self {
            rsp,
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
        }
    }
}
