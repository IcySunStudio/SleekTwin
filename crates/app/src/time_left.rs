//! How long the reading still takes, from its speed.

use std::collections::VecDeque;
use std::time::Duration;

/// Only the last seconds count: a slower disk, or many small files, change the speed on the way.
const WINDOW: Duration = Duration::from_secs(30);
/// Before that, the speed does not say much.
const ENOUGH: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Speed {
    /// The time since the start of the scan, and the bytes read until then.
    samples: VecDeque<(Duration, u64)>,
}

impl Speed {
    pub fn add(&mut self, at: Duration, read: u64) {
        self.samples.push_back((at, read));
        while self.samples.len() > 2 && at.saturating_sub(self.samples[1].0) >= WINDOW {
            self.samples.pop_front();
        }
    }

    /// Nothing at the start, and while nothing can be read.
    pub fn time_for(&self, bytes: u64) -> Option<Duration> {
        let (&(start, before), &(now, after)) = (self.samples.front()?, self.samples.back()?);
        let (time, read) = (now.saturating_sub(start), after.saturating_sub(before));
        if time < ENOUGH || read == 0 {
            return None;
        }
        Duration::try_from_secs_f64(time.as_secs_f64() * bytes as f64 / read as f64).ok()
    }
}

pub fn text(left: Duration) -> String {
    let several = |n: u64, what: &str| {
        let s = if n == 1 { "" } else { "s" };
        format!("About {n} {what}{s} left")
    };
    match left.as_secs() {
        0..60 => "Less than a minute left".into(),
        seconds if seconds < 90 * 60 => several(seconds.div_ceil(60), "minute"),
        seconds => several((seconds + 30 * 60) / 3600, "hour"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn the_time_left_follows_the_speed() {
        let mut speed = Speed::default();
        assert_eq!(speed.time_for(100), None);
        speed.add(seconds(10), 0);
        speed.add(seconds(11), 50);
        // Too early.
        assert_eq!(speed.time_for(100), None);
        speed.add(seconds(14), 200);
        assert_eq!(speed.time_for(100), Some(seconds(2)));

        // Ten times slower. After a while, the first seconds do not count any more.
        for i in 1..=40 {
            speed.add(seconds(14 + i), 200 + 5 * i);
        }
        assert_eq!(speed.time_for(100), Some(seconds(20)));
    }

    #[test]
    fn no_time_left_while_nothing_can_be_read() {
        let mut speed = Speed::default();
        speed.add(seconds(0), 100);
        speed.add(seconds(20), 100);
        assert_eq!(speed.time_for(1), None);
        speed.add(seconds(21), 101);
        // More than a computer can count.
        assert_eq!(speed.time_for(u64::MAX), None);
    }

    #[test]
    fn a_time_is_easy_to_read() {
        let times = [0, 59, 60, 61, 300, 5399, 5400, 9000, 36_000];
        assert_eq!(
            times.map(|n| text(seconds(n))),
            [
                "Less than a minute left",
                "Less than a minute left",
                "About 1 minute left",
                "About 2 minutes left",
                "About 5 minutes left",
                "About 90 minutes left",
                "About 2 hours left",
                "About 3 hours left",
                "About 10 hours left",
            ]
        );
    }
}
