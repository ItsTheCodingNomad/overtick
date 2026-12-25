//! CPU metering for the sandboxes that run bots; the simulation itself reads no clock.

use std::time::Instant;

/// Stops a bot that the machine gives hardly any CPU.
pub const BOT_WALL_LIMIT_MS: u64 = 5_000;

/// CPU time of the current thread, like the official `isolate.cpuTime`: a bot does not pay while
/// the machine runs something else. Start and read it on the same thread.
#[derive(Debug, Clone, Copy)]
pub struct ThreadClock {
    #[cfg(unix)]
    start: rustix::time::Timespec,
    // Windows counts thread time in steps of 15.6 ms, too coarse for a tick.
    #[cfg(not(unix))]
    start: Instant,
}

impl ThreadClock {
    #[must_use]
    pub fn start() -> Self {
        Self { start: now() }
    }

    #[must_use]
    pub fn elapsed_ms(&self) -> f64 {
        #[cfg(unix)]
        {
            let now = now();
            (now.tv_sec - self.start.tv_sec) as f64 * 1e3
                + (now.tv_nsec - self.start.tv_nsec) as f64 / 1e6
        }
        #[cfg(not(unix))]
        {
            self.start.elapsed().as_secs_f64() * 1e3
        }
    }
}

#[cfg(unix)]
fn now() -> rustix::time::Timespec {
    rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime)
}

#[cfg(not(unix))]
fn now() -> Instant {
    Instant::now()
}

/// When to stop a bot: once it used its CPU, or after `wall_ms` if it gets hardly any.
#[derive(Debug, Clone, Copy)]
pub struct CpuDeadline {
    cpu: ThreadClock,
    wall: Instant,
    cpu_ms: f64,
    wall_ms: f64,
}

impl CpuDeadline {
    #[must_use]
    pub fn start(cpu_ms: u64, wall_ms: u64) -> Self {
        Self {
            cpu: ThreadClock::start(),
            wall: Instant::now(),
            cpu_ms: cpu_ms as f64,
            wall_ms: wall_ms as f64,
        }
    }

    #[must_use]
    pub fn passed(&self) -> bool {
        self.cpu.elapsed_ms() >= self.cpu_ms
            || self.wall.elapsed().as_secs_f64() * 1e3 >= self.wall_ms
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{thread::sleep, time::Duration};

    use super::*;

    #[test]
    fn waiting_uses_the_wall_limit_and_no_cpu() {
        let clock = ThreadClock::start();
        let patient = CpuDeadline::start(20, 60_000);
        let hurried = CpuDeadline::start(20, 30);
        sleep(Duration::from_millis(40));
        assert!(clock.elapsed_ms() < 20.0);
        assert!(!patient.passed());
        assert!(hurried.passed());
    }
}
