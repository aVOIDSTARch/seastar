# seastar

**Process, thread, and context data models for a bare-metal x86_64 kernel.**

`seastar` is a pure data crate. It owns the canonical definition of every type
that describes a schedulable unit of execution and its saved hardware state.
It does not touch hardware, perform context switches, or implement scheduling
policy. If you find yourself reaching for a port read or an MSR write inside
this crate, you are in the wrong crate.

Its consumers are:

- **The kernel proper** — creates and destroys `Process` and `Thread` instances.
- **`cephalopod`** (scheduler) — reads `ProcessState`, reads and writes `Context`,
  walks run queues.
- **The interrupt subsystem** — reads `Thread::kernel_stack_top()` to update
  `TSS.rsp0` on every context switch.

-----

## Crate structure

```
seastar
├── ids.rs      — ProcessId, ThreadId newtypes
├── state.rs    — ProcessState, ThreadState, BlockedReason enums
├── context.rs  — Context (saved register file + kernel RSP)
├── stack.rs    — KernelStack (owned stack allocation)
├── thread.rs   — Thread struct
├── process.rs  — Process struct + ProcessTable trait implementations
├── priority.rs — Priority, SchedulingStats
├── flags.rs    — ProcessFlags, ThreadFlags bitfields
└── table.rs    — ProcessTable, Pid, ProcessRef, Allocator + traits
```

All public types are re-exported at the crate root. Import via
`use seastar::*` or name types individually.

-----

## Features

| Feature | Default | What it enables |
|---------|---------|-----------------|
| `alloc` | on | `Vec`-backed thread list in `Process`; `KernelStack::new()`; `Thread::new()` |

Disable with `default-features = false` on targets without a heap allocator.
All `#[cfg(feature = "alloc")]` call sites are marked explicitly.

-----

## Quick start

### 1. Add to `Cargo.toml`

```toml
[dependencies]
seastar = { path = "../seastar" }
```

### 2. Implement `IrqControl` (via `pincer`) for your platform

`ProcessTable` is parameterised over an `IrqControl` implementation from
`pincer`. Supply one from your kernel crate:

```rust
use core::arch::asm;
use pincer::psync::IrqControl;

pub struct X86IrqControl { flags: u64 }

impl IrqControl for X86IrqControl {
    fn save_and_disable() -> Self {
        let flags: u64;
        unsafe { asm!("pushfq", "pop {0}", "cli", out(reg) flags, options(nomem, preserves_flags)) }
        Self { flags }
    }
    fn restore(self) {
        unsafe { asm!("push {0}", "popfq", in(reg) self.flags, options(nomem)) }
    }
}
```

### 3. Create a kernel process

```rust
use seastar::{Process, Priority};

// Requires heap allocator to be initialised first.
let idle = unsafe { Process::new_kernel(idle_loop as u64) };

fn idle_loop() -> ! {
    loop { x86_64::instructions::hlt(); }
}
```

### 4. Insert into the process table

```rust
use seastar::ProcessTable;

static TABLE: ProcessTable<Process, MyAllocator, 1024, X86IrqControl> =
    ProcessTable::new(MyAllocator::new());

let (pid, proc_ref) = TABLE.insert(idle).expect("table full");
```

`pid` is safe to return to userspace. `proc_ref` is a kernel-internal O(1)
handle — discard it after the operation that required it.

-----

## Type overview

### `ProcessId` / `ThreadId` (`ids.rs`)

Newtypes over `u64`. Not constructible from arbitrary integers — passing a
raw `u64` where a `ProcessId` is expected is a compile error. `ProcessId` is
issued exclusively by `ProcessTable::insert`. `ThreadId` self-allocates
monotonically via an atomic counter.

### `ProcessState` / `ThreadState` / `BlockedReason` (`state.rs`)

State machine enumerations. `ProcessState` tracks address-space lifecycle;
`ThreadState` tracks per-thread lifecycle. `BlockedReason` tells the scheduler
which event will wake a blocked thread.

```
Created -> Ready <-> Running -> Zombie
                  \-> Blocked(reason) -> Ready
```

### `Context` (`context.rs`)

Saved x86_64 register state: `rsp` plus the six callee-saved general-purpose
registers (`r15`, `r14`, `r13`, `r12`, `rbx`, `rbp`). `repr(C)` is required
— the context switcher assembly in `cephalopod` accesses fields at fixed
offsets. Do not reorder fields without updating the switch stub.

`rip` is not stored directly: the context switcher uses a `ret` from the
switch stub, which pops the return address from the kernel stack. A newly
created thread has its entry point placed there by `Context::new_thread`.

### `KernelStack` (`stack.rs`)

Owned 16 KiB allocation per thread. Freed on drop. The thread must not be
running when its `KernelStack` is dropped — no type system guard exists at
this layer. `stack.top()` is the value written to `TSS.rsp0` on every
context switch.

### `Thread` (`thread.rs`)

One instance per OS thread. Fields accessed from interrupt context
(`state`, `context`) are wrapped in `spin::Mutex`. `cephalopod` holds
references to `Thread` in its run queues; the kernel proper creates and
destroys them.

### `Process` (`process.rs`)

One instance per address space. Contains a `Vec<Thread>` (feature: `alloc`),
a CR3 value, state and flags behind `pincer::psync::SpinMutex`, and an
atomic exit code. Implements the four `ProcessTable` traits:
`HasGeneration`, `HasPid`, `StampGeneration`, `StampPid`.

`cr3 = 0` is the kernel-process sentinel — the context switcher skips the
CR3 load for kernel processes.

### `Priority` / `SchedulingStats` (`priority.rs`)

`Priority` is a `u8` newtype. Lower value = higher urgency. Named constants:
`IDLE` (0), `REALTIME_HI` (1), `REALTIME_LO` (31), `NORMAL_HI` (64),
`NORMAL` (128), `NORMAL_LO` (191), `BACKGROUND` (232). Priority 0 is
reserved for the idle thread and cannot be constructed via `Priority::new`.

`SchedulingStats` holds cumulative `cpu_ticks`, `context_switches`, and
`voluntary_yields`. Shape defined here; update logic belongs to `cephalopod`.

### `ProcessFlags` / `ThreadFlags` (`flags.rs`)

`bitflags!` types. `ProcessFlags`: `KERNEL_PROCESS`, `EXITING`, `TRACED`,
`SIGNAL_PENDING`. `ThreadFlags`: `MAIN_THREAD`, `EXITING`, `FPU_STATE_DIRTY`,
`IN_SYSCALL`.

### `ProcessTable<T, A, CAP, I>` (`table.rs`)

Fixed-capacity, generation-tagged process table.

| Operation | Complexity |
|---|---|
| `insert` | O(CAP) amortised |
| `remove` | O(CAP) |
| `lookup(Pid)` | O(CAP) — cold path |
| `ProcessRef::get` | O(1) — hot path |

`CAP` defaults to 1024 (≈ 24 KiB of index in `.bss`). `I` is your
`IrqControl` implementation — the index lock is an `IrqMutex`, so the table
is safe to call from both thread and interrupt context.

`ProcessRef<T>` is a kernel-internal fat pointer (raw ptr + generation).
Never expose to userspace. Never serialise. Check liveness with
`ProcessRef::get` — returns `None` if the process was removed after this
handle was created.

-----

## Integration guide

### TSS `rsp0` update

Every context switch must update `TSS.rsp0` to the incoming thread's kernel
stack top before the `iretq` or first interrupt fires on the new thread:

```rust
// In cephalopod's switch path:
kernel::gdt::set_kernel_stack(incoming_thread.kernel_stack_top());
```

### CR3 switching

```rust
if let Some(cr3) = incoming_process.cr3_for_switch() {
    unsafe {
        core::arch::asm!("mov cr3, {}", in(reg) cr3, options(nostack, preserves_flags));
    }
}
```

Skip the CR3 load when switching between threads in the same process —
a redundant load flushes the TLB for no benefit.

### Idle process

Create before enabling the scheduler; pass to `cephalopod`:

```rust
let idle = unsafe { seastar::Process::new_kernel(idle_loop as u64) };
cephalopod::set_idle_process(idle);
```

-----

## Scope boundaries

`seastar` deliberately does not own:

- **Context switch assembly.** The `switch_to` stub belongs in `cephalopod`.
  `seastar` defines `Context`'s field layout; the assembly must match it.
- **Run queues.** `Vec<Thread>` inside `Process` is a thread roster, not a
  run queue. `cephalopod` maintains its own run queues.
- **Page table management.** `cr3` is a raw physical address. Allocating and
  freeing page tables belongs to the VMM subsystem.
- **Signal delivery.** `SIGNAL_PENDING` is a marker flag only.
- **File descriptor tables.** Not present. Add behind a feature flag when
  the VFS layer exists.
- **Timing.** `cpu_ticks` is a counter. Tick semantics belong to `cephalopod`
  and the timer subsystem.
- **FPU state.** `FPU_STATE_DIRTY` is the hook for lazy FPU switching.
  Add an `FpuState` field to `Thread` when the `#NM` handler is implemented.

-----

## Type relationship diagram

```
Process
  |- ProcessId          (ids.rs)
  |- ProcessState       (state.rs)
  |- ProcessFlags       (flags.rs)
  |- cr3: u64           (VMM-assigned physical address)
  `- threads: Vec<Thread>
       `- Thread
            |- ThreadId         (ids.rs)
            |- ProcessId        (owner back-reference)
            |- ThreadState      (state.rs)
            |- ThreadFlags      (flags.rs)
            |- Context          (context.rs)
            |    |- rsp: u64
            |    |- r15-r12: u64
            |    |- rbx: u64
            |    `- rbp: u64
            |- Priority         (priority.rs)
            |- SchedulingStats  (priority.rs)
            `- KernelStack      (stack.rs)
                 `- stack_top: u64  <- written to TSS.rsp0 on switch
```

-----

## Crate metadata

- `#![no_std]` throughout.
- MSRV: Rust 1.76.
- Dependencies: `pincer` (sync primitives), `bitflags` 2.4, `spin` 0.12.
- License: to be determined by the kernel project.
