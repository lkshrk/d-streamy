//! Test hook: logs spans in which this process was not scheduled.

use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Names the file both test binaries append to, one `start end` pair of Unix microseconds per line.
pub const STALL_LOG_ENV: &str = "DSTREAMY_TEST_STALL_LOG";

const TICK: Duration = Duration::from_millis(2);
/// macOS coalesces an idle process's timers, which stretches a tick to about 18 ms.
const MIN: Duration = Duration::from_millis(40);

/// Runs on a plain thread, so a blocked async runtime is not mistaken for a frozen process.
pub fn start_from_env() {
    let Some(path) = std::env::var_os(STALL_LOG_ENV) else {
        return;
    };
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open the stall log");
    std::thread::spawn(move || {
        loop {
            let before = Instant::now();
            std::thread::sleep(TICK);
            let slept = before.elapsed();
            if is_freeze(slept) {
                let end = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                let start = end.saturating_sub(slept);
                let line = format!("{} {}\n", start.as_micros(), end.as_micros());
                if log.write_all(line.as_bytes()).is_err() {
                    return;
                }
            }
        }
    });
}

fn is_freeze(slept: Duration) -> bool {
    slept >= MIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coalesced_timer_is_not_a_freeze() {
        assert!(!is_freeze(Duration::from_millis(18)));
        assert!(is_freeze(Duration::from_millis(140)));
    }
}
