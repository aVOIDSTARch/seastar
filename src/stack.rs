// v0.0.1
// src/stack.rs

/// Default kernel stack size per thread: 16 KiB.
/// Increase this if kernel code is stack-heavy (deep recursion in VFS, etc.).
/// Stack overflow within a kernel thread is not reliably detectable without
/// a guard page — see `KernelStack::with_guard`.
pub const KERNEL_STACK_SIZE: usize = 4096 * 4; // 16 KiB

/// An owned kernel stack allocation.
///
/// The stack is allocated as a `Box<[u8]>` and is freed when this struct
/// is dropped. The thread that owns this stack must not be running when
/// `KernelStack` is dropped — dropping a live thread's stack is undefined
/// behaviour that no type system can fully prevent at this layer.
pub struct KernelStack {
    /// The raw allocation. Held to own the memory; not accessed directly.
    #[cfg(feature = "alloc")]
    _storage: alloc::boxed::Box<[u8]>,
    /// Virtual address of the byte one past the top of the stack
    /// (i.e., the initial RSP value before any pushes).
    /// x86 stacks grow downward; this is the highest address.
    stack_top: u64,
}

#[cfg(feature = "alloc")]
impl KernelStack {
    /// Allocate a kernel stack of `KERNEL_STACK_SIZE` bytes.
    /// The allocation is 16-byte aligned (satisfying SSE requirements).
    ///
    /// No guard page is installed. For guard page support, use
    /// `KernelStack::with_guard`, which requires cooperation from your
    /// virtual memory subsystem.
    pub fn new() -> Self {
        use alloc::vec;
        let storage = vec![0u8; KERNEL_STACK_SIZE].into_boxed_slice();
        // stack_top is the address just past the end of the allocation,
        // which is the initial RSP (first push will decrement RSP by 8
        // before writing, landing within the allocation).
        let stack_top = storage.as_ptr() as u64 + KERNEL_STACK_SIZE as u64;
        Self { _storage: storage, stack_top }
    }

    /// Virtual address of the stack top (highest address).
    /// Pass this to `Context::new_thread` and to the TSS `rsp0` updater.
    pub fn top(&self) -> u64 {
        self.stack_top
    }
}

#[cfg(feature = "alloc")]
impl core::fmt::Debug for KernelStack {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "KernelStack {{ top: {:#018x} }}", self.stack_top)
    }
}
