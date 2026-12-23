use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Few<T, const MAX: usize>([Option<T>; MAX]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full {
    pub max: usize,
}

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a list already holds its {} items", self.max)
    }
}

impl core::error::Error for Full {}

impl<T: Copy, const MAX: usize> Few<T, MAX> {
    pub const EMPTY: Self = Self([None; MAX]);

    pub fn push(&mut self, item: T) -> Result<(), Full> {
        let free = self.0.iter_mut().find(|place| place.is_none());
        *free.ok_or(Full { max: MAX })? = Some(item);
        Ok(())
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        self.0.iter().flatten().copied()
    }
}

impl<T: Copy, const MAX: usize> Default for Few<T, MAX> {
    fn default() -> Self {
        Self::EMPTY
    }
}
