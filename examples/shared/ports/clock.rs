use std::time::Duration;

pub trait Clock {
    fn sleep(&mut self, duration: Duration);
}
