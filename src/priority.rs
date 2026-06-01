// v0.0.1
// src/priority.rs

/// Thread priority. Lower numeric value = higher scheduling priority.
/// Range 0–255. Priority 0 is reserved for the idle thread.
/// Real-time threads: 1–31. Normal threads: 32–231. Idle-class: 232–254.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct Priority(u8);

impl Priority {
    pub const IDLE:        Self = Self(0);
    pub const REALTIME_HI: Self = Self(1);
    pub const REALTIME_LO: Self = Self(31);
    pub const NORMAL:      Self = Self(128);
    pub const NORMAL_HI:   Self = Self(64);
    pub const NORMAL_LO:   Self = Self(191);
    pub const BACKGROUND:  Self = Self(232);

    pub fn new(value: u8) -> Option<Self> {
        // 0 is reserved for idle; callers cannot create it directly.
        if value == 0 { None } else { Some(Self(value)) }
    }

    pub fn as_u8(self) -> u8 { self.0 }
}

impl Default for Priority {
    fn default() -> Self { Self::NORMAL }
}

/// Accumulated scheduling statistics for a thread.
/// Updated by `cephalopod` on each context switch.
/// `seastar` defines the shape; `cephalopod` owns the update logic.
#[derive(Debug, Default, Clone, Copy)]
pub struct SchedulingStats {
    /// Total CPU time consumed, in scheduler ticks.
    pub cpu_ticks: u64,
    /// Number of times this thread has been context-switched in.
    pub context_switches: u64,
    /// Number of times this thread voluntarily yielded the CPU.
    pub voluntary_yields: u64,
}
