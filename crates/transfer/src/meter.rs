use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(200);

/// Measures speed over the last few seconds.
#[derive(Debug, Default)]
pub(crate) struct Meter(VecDeque<(Instant, u64)>);

impl Meter {
    pub(crate) fn add(&mut self, now: Instant, done: u64) {
        if self.0.back().is_some_and(|(last, _)| now - *last < STEP) {
            return;
        }
        self.0.push_back((now, done));
        while self.0.front().is_some_and(|(first, _)| now - *first > WINDOW) {
            self.0.pop_front();
        }
    }

    pub(crate) fn bytes_per_second(&self) -> u64 {
        let (Some((start, before)), Some((end, after))) = (self.0.front(), self.0.back()) else {
            return 0;
        };
        let seconds = (*end - *start).as_secs_f64();
        if seconds == 0. {
            return 0;
        }
        (after.saturating_sub(*before) as f64 / seconds) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_seconds_count() {
        let start = Instant::now();
        let mut meter = Meter::default();
        assert_eq!(meter.bytes_per_second(), 0);
        for second in 0..10_u32 {
            let done = if second < 5 { 0 } else { u64::from(second - 5) * 1000 };
            meter.add(start + Duration::from_secs(second.into()), done);
        }
        assert_eq!(meter.bytes_per_second(), 1000);
    }
}
