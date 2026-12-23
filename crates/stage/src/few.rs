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

    pub const fn one(item: T) -> Self {
        let mut few = Self::EMPTY;
        if let Some(first) = few.0.first_mut() {
            *first = Some(item);
        }
        few
    }

    pub fn push_or_end_with(&mut self, item: T, last: T) {
        if self.push(item).is_err()
            && let Some(place) = self.0.last_mut()
        {
            *place = Some(last);
        }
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
