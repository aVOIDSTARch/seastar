# Kernel Integration — `seastar` + `process` wiring

This document covers every change to the **kernel crate** required to
integrate `seastar` (with its embedded `ProcessTable`) and `pincer`.
Apply these after the `seastar` and `pincer` crate files have been placed
in the workspace.

No existing kernel files are deleted. `main.rs` receives two additions.
All new kernel-side code is in two new files.

-----

## 0. Workspace `Cargo.toml`

Add `seastar` and `pincer` to the workspace members list and to the kernel
crate’s dependencies.

```toml
# Root Cargo.toml
[workspace]
members = [
    "kernel",
    "seastar",
    "pincer",
    # cephalopod — add when built
]
```

```toml
# kernel/Cargo.toml  (add to [dependencies])
seastar = { path = "../seastar", features = ["alloc"] }
pincer  = { path = "../pincer" }
```

-----

## 1. New file: `src/arch.rs`

The `IrqControl` implementation for x86_64. This is the only file in the
kernel crate that contains interrupt-flag assembly. All other subsystems
receive IRQ safety through the type system by using `IrqMutex<_, X86IrqControl>`.

```rust
//! Architecture-specific implementations injected into portable crates.
//!
//! `X86IrqControl` is the kernel's concrete implementation of
//! `pincer::psync::IrqControl`. It is passed as the `I` type parameter
//! to `IrqMutex` and `ProcessTable` wherever IRQ-safe locking is required.

use core::arch::asm;
use pincer::psync::IrqControl;

/// x86_64 interrupt flag save/restore via `pushfq`/`popfq` + `cli`.
///
/// Saves the full RFLAGS (including IF) before disabling interrupts.
/// Restores the exact saved state on drop — if interrupts were already
/// disabled at the call site, they remain disabled after the guard drops.
/// This is the correct behaviour for nested IrqMutex acquisitions.
pub struct X86IrqControl {
    saved_flags: u64,
}

impl IrqControl for X86IrqControl {
    fn save_and_disable() -> Self {
        let flags: u64;
        unsafe {
            asm!(
                "pushfq",
                "pop {0}",
                "cli",
                out(reg) flags,
                options(nomem, preserves_flags),
            );
        }
        Self { saved_flags: flags }
    }

    fn restore(self) {
        unsafe {
            asm!(
                "push {0}",
                "popfq",
                in(reg) self.saved_flags,
                options(nomem),
            );
        }
    }
}
```

-----

## 2. New file: `src/process.rs`

Thin wiring layer. Contains no data model — that lives in `seastar`.
Contains no assembly — that lives in `arch.rs`.

```rust
//! Kernel process table wiring.
//!
//! Connects `seastar::ProcessTable` to `SlabCache<Process>` and exposes
//! a global accessor. No data model or assembly lives here.
//!
//! ## Invariants
//!
//! - `init()` must be called after `memory::heap::init()`.
//! - `init()` must be called before interrupts are enabled and before any
//!   code calls `get()`.
//! - `get()` panics if called before `init()`.

use spin::Once;
use core::ptr::NonNull;

use crate::arch::X86IrqControl;
use crate::slab::SlabCache;
use seastar::{
    Process,
    table::{Allocator, ProcessTable},
};

// ── Compile-time size/alignment guard ─────────────────────────────────────────

// Verify Process is a valid slab element before any allocation occurs.
// This fires a compile error (not a runtime panic) if Process is too small
// or over-aligned for the slab allocator. The constant is never read;
// its evaluation is the check.
const _: () = crate::slab::assert_slab_compatible::<Process>();

// ── SlabBacked allocator ──────────────────────────────────────────────────────

struct SlabBacked(SlabCache<Process>);

impl Allocator<Process> for SlabBacked {
    fn alloc(&self) -> Option<NonNull<Process>> {
        self.0.alloc()
    }

    unsafe fn dealloc(&self, ptr: NonNull<Process>) {
        // SAFETY: contract forwarded from ProcessTable::remove.
        unsafe { self.0.dealloc(ptr) }
    }
}

// ── Global table ──────────────────────────────────────────────────────────────

/// Maximum concurrent processes. 1024 slots occupy ≈ 24 KiB in .bss.
/// Increase if the kernel needs to support more simultaneous processes.
const PROCESS_CAP: usize = 1024;

type KernelTable = ProcessTable<Process, SlabBacked, PROCESS_CAP, X86IrqControl>;

static TABLE: Once<KernelTable> = Once::new();

/// Initialise the process table. Call once, after `memory::heap::init()`,
/// before enabling interrupts.
pub fn init() {
    TABLE.call_once(|| {
        // slab_order = 0: one 4 KiB page per slab.
        // If Process grows large enough that fewer than 2 instances fit in
        // 4 KiB, increase to slab_order = 1 (8 KiB slabs).
        // The compile-time guard above will not catch this case automatically;
        // monitor slab utilisation if Process gains large fields.
        ProcessTable::new(SlabBacked(SlabCache::new(0)))
    });
}

/// Return a reference to the global process table.
///
/// # Panics
/// Panics if `process::init()` has not been called.
pub fn get() -> &'static KernelTable {
    TABLE.get().expect("process::init() not called before process::get()")
}
```

-----

## 3. Edit `src/main.rs`

Two additions only. No existing lines are removed or reordered.

### 3a. Module declarations

Add after the existing `mod memory;` line:

```rust
mod arch;
mod process;
```

### 3b. Init call

Add after the `serial_println!("[kernel] heap ok");` line (Step 3 in
`kernel_main`), before the VMM init:

```rust
process::init();
serial_println!("[kernel] process table ok");
```

The complete Step 3 block should look like:

```rust
// ── Step 3: heap ─────────────────────────────────────────────────────────
memory::heap::init(
    boot.regions(),
    boot.kernel_phys_start,
    boot.kernel_phys_end,
    boot.hhdm_offset,
);
serial_println!("[kernel] heap ok");

process::init();
serial_println!("[kernel] process table ok");
```

-----

## 4. Verify the build

```sh
cargo build --target x86_64-unknown-none
```

Expected: zero errors, zero new warnings.

The process table is not yet called from any meaningful path, so no
behavioral change occurs at runtime. The `serial_println!("[kernel] process table ok")` line confirms `init()` ran to completion.

-----

## 5. Invariants to preserve going forward

- `Pid` is `u64` internally. Truncate to `u32` only in syscall return paths
  via `Pid::as_u32_for_syscall()`. Never truncate inside the kernel.
- `ProcessRef<T>` must never be returned to userspace, serialised, stored to
  disk, or placed in a shared ring buffer. It is a kernel-internal handle
  for the duration of a single operation.
- `process::get()` returns a `&'static KernelTable`. The table’s index lock
  (`IrqMutex`) disables interrupts on every acquisition. Do not hold a
  guard across code that may sleep or yield — release it first.
- `Process::id` and `Process::generation` are written exactly once, by
  `ProcessTable::insert`, before the slot is visible to any other thread.
  They must not be mutated after insertion. The `StampPid` and
  `StampGeneration` trait implementations enforce this structurally — do
  not add other write paths to those fields.
- The slab order of `0` allocates one 4 KiB page per slab. If `Process`
  grows to the point where fewer than two instances fit in 4 KiB, increase
  to `slab_order = 1` in `process::init()`. The compile-time guard in
  `process.rs` checks minimum size and alignment but does not check
  instances-per-slab capacity.
- `process::init()` → `memory::heap::init()` ordering is mandatory.
  The `SlabCache` calls the buddy allocator on first `insert`; the buddy
  must be seeded before that happens. The `Once` guard prevents double-init
  but does not enforce ordering relative to the heap.
