use std::time::{Duration, SystemTime};

use time::{Date, OffsetDateTime};

pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
    fn today(&self) -> Date {
        OffsetDateTime::from(self.now()).date()
    }
    fn sleep(&self, duration: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}
