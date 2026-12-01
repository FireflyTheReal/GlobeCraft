//! Data compared by identity in caches' keys. A key holding only an `Arc`'s address
//! can be fooled: once the data is freed, new data can take its place in memory and
//! pass for it (audit 2026-12-01). `Held` keeps the data alive while the key lives.
use std::sync::Arc;

/// `Arc`-shared data, equal only to the very same data.
#[derive(Debug)]
pub struct Held<T: ?Sized>(pub Arc<T>);

impl<T: ?Sized> Held<T> {
    pub fn of(data: &Arc<T>) -> Self {
        Self(data.clone())
    }
}

impl<T: ?Sized> Clone for Held<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: ?Sized> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: ?Sized> Eq for Held<T> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_contents_are_not_the_same_data() {
        let a = Arc::new(1);
        assert_eq!(Held::of(&a), Held::of(&a));
        assert_ne!(Held::of(&a), Held::of(&Arc::new(1)));
    }
}
