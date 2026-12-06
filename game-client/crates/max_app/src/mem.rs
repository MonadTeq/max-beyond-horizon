//! Process memory and CPU for soak runs (P4) and the resource sampler (Ar10).
//!
//! **RSS and its peak** prove that 100+ turns do not cause linear memory growth;
//! **virtual memory**, the cumulative **process CPU time** and the system's
//! total RAM feed the resource metrics of `docs/qa/resource-metrics-design.md`.
//! There are no external crates: on Linux we read `/proc/self/status`
//! (`VmRSS`/`VmHWM`/`VmSize`), `/proc/meminfo` and `getrusage`; on Windows —
//! `GetProcessMemoryInfo` (psapi), `GetProcessTimes` and `GlobalMemoryStatusEx`.
//! On other platforms the readers return `None`, and the logs print
//! «unavailable» — this is not an error.
//!
//! Memory values are in **kilobytes** (like `VmRSS`) so that the log matches
//! `/proc`; CPU time is in **seconds**.

/// Process memory snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemory {
    /// Current RSS, KiB.
    pub rss_kb: u64,
    /// Peak RSS over the process lifetime, KiB (0 — platform does not report it).
    pub peak_kb: u64,
    /// Virtual address space, KiB (Linux `VmSize`, Windows `PagefileUsage`;
    /// 0 when the platform does not report it).
    pub virtual_kb: u64,
}

/// Cumulative process CPU time (Ar10/R2).
///
/// The sampler records the delta between two reads into
/// `process_cpu_seconds_total`; Prometheus derives `rate(...)` = cores used, so
/// no percentage is computed in-process.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProcessCpuTime {
    /// User-mode seconds since the process start.
    pub user_seconds: f64,
    /// Kernel-mode seconds since the process start.
    pub system_seconds: f64,
}

impl ProcessCpuTime {
    /// User + kernel seconds (the `self` series of the counter).
    pub fn total_seconds(self) -> f64 {
        self.user_seconds + self.system_seconds
    }
}

impl ProcessMemory {
    /// RSS growth relative to `start`, KiB (may be negative — memory was
    /// returned to the OS).
    pub fn growth_kb(self, start: Self) -> i64 {
        self.rss_kb as i64 - start.rss_kb as i64
    }

    /// Log line: `rss=12345 KiB peak=23456 KiB`.
    pub fn line(self) -> String {
        let peak = if self.peak_kb == 0 {
            "peak=n/a".to_string()
        } else {
            format!("peak={} KiB", self.peak_kb)
        };

        format!("rss={} KiB {peak}", self.rss_kb)
    }
}

/// Current process memory; `None` — platform/source unavailable.
pub fn process_memory() -> Option<ProcessMemory> {
    platform::read()
}

/// Memory log line (`rss=… KiB peak=… KiB` or `rss=unavailable`).
pub fn memory_line() -> String {
    process_memory()
        .map(|memory| memory.line())
        .unwrap_or_else(|| "rss=unavailable".to_string())
}

/// Cumulative process CPU time; `None` — the platform/source is unavailable.
pub fn process_cpu_time() -> Option<ProcessCpuTime> {
    platform::cpu_time()
}

/// Total physical RAM of the system, bytes; `None` — unavailable.
pub fn system_total_memory_bytes() -> Option<u64> {
    platform::system_total_memory()
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)] // `getrusage` is the one OS read without a std equivalent
mod platform {
    use super::{ProcessCpuTime, ProcessMemory};

    /// `struct timeval` of the Linux ABI (`sys/time.h`; `time_t`/`suseconds_t`
    /// are 64-bit on the x86_64/aarch64 targets the client builds for).
    #[repr(C)]
    struct Timeval {
        seconds: i64,
        microseconds: i64,
    }

    /// `struct rusage` (`sys/resource.h`, glibc layout): full size required, the
    /// kernel writes every member.
    #[repr(C)]
    struct Rusage {
        user: Timeval,
        system: Timeval,
        max_rss: i64,
        ix_rss: i64,
        id_rss: i64,
        is_rss: i64,
        minor_faults: i64,
        major_faults: i64,
        swaps: i64,
        block_inputs: i64,
        block_outputs: i64,
        messages_sent: i64,
        messages_received: i64,
        signals: i64,
        voluntary_switches: i64,
        involuntary_switches: i64,
    }

    const RUSAGE_SELF: i32 = 0;

    extern "C" {
        fn getrusage(who: i32, usage: *mut Rusage) -> i32;
    }

    pub fn read() -> Option<ProcessMemory> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;

        Some(ProcessMemory {
            rss_kb: value(&status, "VmRSS:")?,
            peak_kb: value(&status, "VmHWM:").unwrap_or(0),
            virtual_kb: value(&status, "VmSize:").unwrap_or(0),
        })
    }

    pub fn cpu_time() -> Option<ProcessCpuTime> {
        // SAFETY: `getrusage` writes the whole `struct rusage` into the
        // zero-initialised buffer, whose layout and size match the Linux ABI.
        let mut usage: Rusage = unsafe { std::mem::zeroed() };
        // SAFETY: `RUSAGE_SELF` is the documented selector, `usage` is a valid
        // writable `struct rusage` for the duration of the call.
        let code = unsafe { getrusage(RUSAGE_SELF, &mut usage) };

        if code != 0 {
            return None;
        }

        Some(ProcessCpuTime {
            user_seconds: seconds(usage.user),
            system_seconds: seconds(usage.system),
        })
    }

    pub fn system_total_memory() -> Option<u64> {
        let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
        let kb: u64 = line["MemTotal:".len()..]
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;

        Some(kb * 1024)
    }

    fn seconds(value: Timeval) -> f64 {
        value.seconds as f64 + value.microseconds as f64 / 1_000_000.0
    }

    fn value(status: &str, key: &str) -> Option<u64> {
        let line = status.lines().find(|line| line.starts_with(key))?;
        let number = line[key.len()..].split_whitespace().next()?;

        number.parse().ok()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // the only exception to `#![deny(unsafe_code)]`: OS memory/CPU statistics
mod platform {
    use super::{ProcessCpuTime, ProcessMemory};

    /// `PROCESS_MEMORY_COUNTERS` (`psapi.h`): the fields follow consecutively, `cb` is the
    /// size of the structure. Values are in bytes.
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }

    /// `FILETIME` (`minwinbase.h`): 100 ns units, split into two 32-bit halves.
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn ticks(self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }

        fn seconds(self) -> f64 {
            self.ticks() as f64 / 10_000_000.0
        }
    }

    /// `MEMORYSTATUSEX` (`sysinfoapi.h`): `length` is its own size.
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        available_phys: u64,
        total_page_file: u64,
        available_page_file: u64,
        total_virtual: u64,
        available_virtual: u64,
        available_extended_virtual: u64,
    }

    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn GetProcessTimes(
            process: *mut core::ffi::c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }

    pub fn cpu_time() -> Option<ProcessCpuTime> {
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();

        // SAFETY: `GetCurrentProcess` returns a pseudo-handle of the current
        // process (never closed); every `FileTime` is a valid writable
        // `FILETIME` of the documented layout.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };

        if ok == 0 {
            return None;
        }

        Some(ProcessCpuTime {
            user_seconds: user.seconds(),
            system_seconds: kernel.seconds(),
        })
    }

    pub fn system_total_memory() -> Option<u64> {
        let mut status = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            available_phys: 0,
            total_page_file: 0,
            available_page_file: 0,
            total_virtual: 0,
            available_virtual: 0,
            available_extended_virtual: 0,
        };

        // SAFETY: `status` is a valid `MEMORYSTATUSEX` whose `length` field is
        // its own size, as the API requires.
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };

        if ok == 0 {
            return None;
        }

        Some(status.total_phys)
    }

    pub fn read() -> Option<ProcessMemory> {
        let mut counters = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            PageFaultCount: 0,
            PeakWorkingSetSize: 0,
            WorkingSetSize: 0,
            QuotaPeakPagedPoolUsage: 0,
            QuotaPagedPoolUsage: 0,
            QuotaPeakNonPagedPoolUsage: 0,
            QuotaNonPagedPoolUsage: 0,
            PagefileUsage: 0,
            PeakPagefileUsage: 0,
        };

        // SAFETY: `GetCurrentProcess` returns a pseudo-handle of the current
        // process (it must not be closed), `counters` is a valid structure
        // of the required size, `cb` matches its size.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };

        if ok == 0 {
            return None;
        }

        Some(ProcessMemory {
            rss_kb: (counters.WorkingSetSize / 1024) as u64,
            peak_kb: (counters.PeakWorkingSetSize / 1024) as u64,
            virtual_kb: (counters.PagefileUsage / 1024) as u64,
        })
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod platform {
    use super::{ProcessCpuTime, ProcessMemory};

    pub fn read() -> Option<ProcessMemory> {
        None
    }

    pub fn cpu_time() -> Option<ProcessCpuTime> {
        None
    }

    pub fn system_total_memory() -> Option<u64> {
        None
    }
}

#[cfg(test)]
#[path = "mem_tests.rs"]
mod tests;
