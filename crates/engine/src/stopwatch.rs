use core::fmt;
use std::rc::Rc;

#[derive(Clone)]
pub struct Stopwatch(Rc<dyn Fn() -> f64>);

impl fmt::Debug for Stopwatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Stopwatch")
    }
}

impl Stopwatch {
    pub fn new(now_ms: impl Fn() -> f64 + 'static) -> Self {
        Self(Rc::new(now_ms))
    }

    pub fn now_ms(&self) -> f64 {
        (self.0)()
    }
}
