use core::f64::consts::{LN_2, PI, TAU};

const MANTISSA: u64 = (1 << 52) - 1;
const EXPONENT_BIAS: i32 = 1_023;

pub(crate) const fn ln(x: f64) -> f64 {
    let bits = x.to_bits();
    let exponent = (bits >> 52) as i32 - EXPONENT_BIAS;
    let mantissa = f64::from_bits((bits & MANTISSA) | ((EXPONENT_BIAS as u64) << 52));
    let ratio = (mantissa - 1.0) / (mantissa + 1.0);
    let mut term = ratio;
    let mut sum = 0.0;
    let mut odd = 1.0;
    while odd < 45.0 {
        sum += term / odd;
        term *= ratio * ratio;
        odd += 2.0;
    }
    2.0 * sum + exponent as f64 * LN_2
}

pub(crate) const fn exp(x: f64) -> f64 {
    let doublings = floor(x / LN_2);
    let rest = x - doublings as f64 * LN_2;
    let mut term = 1.0;
    let mut sum = 0.0;
    let mut rank = 1.0;
    while rank < 24.0 {
        sum += term;
        term *= rest / rank;
        rank += 1.0;
    }
    sum * f64::from_bits(((EXPONENT_BIAS + doublings) as u64) << 52)
}

pub(crate) const fn sin(x: f64) -> f64 {
    let mut angle = x - floor(x / TAU) as f64 * TAU;
    if angle > PI {
        angle -= TAU;
    }
    let mut term = angle;
    let mut sum = 0.0;
    let mut odd = 1.0;
    while odd < 35.0 {
        sum += term;
        term *= -angle * angle / ((odd + 1.0) * (odd + 2.0));
        odd += 2.0;
    }
    sum
}

const fn floor(x: f64) -> i32 {
    let whole = x as i32;
    if (whole as f64) > x { whole - 1 } else { whole }
}

pub(crate) const fn round(x: f64) -> i32 {
    floor(x + 0.5)
}
