use core::fmt;

const SMALLEST: f32 = 0.01;

fn figure(f: &mut fmt::Formatter<'_>, value: f32, digits: usize) -> fmt::Result {
    let width = f.width().unwrap_or(0);
    if value > 0.0 && value < SMALLEST {
        write!(f, "{:>width$}", "<0.01")
    } else {
        write!(f, "{value:>width$.digits$}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hundredths(pub f32);

impl fmt::Display for Hundredths {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        figure(f, self.0, 2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounded(pub f32);

impl fmt::Display for Rounded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = match self.0 {
            v if v.fract() == 0.0 || v >= 100.0 => 0,
            v if v >= 10.0 => 1,
            _ => 2,
        };
        figure(f, self.0, digits)
    }
}
