// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

/// A cell borrowed only inside a scope that no JS handle can enter.
///
/// A scope is a `fn` item or a closure that captures nothing. Its argument is `Send + 'static` and
/// its result is `'static`. A JS handle carries the lifetime of its context, so none can reach the
/// scope. The `Send` bound keeps out every value that is tied to its thread, such as an `Rc` or a
/// type that holds one: a shared engine, another shared cell or a stored callback.
///
/// The bound is on the argument alone. A scope still reads the other cell of
/// [`Self::with_viewing`], [`Self::with_mut_viewing`] and [`Self::with_mut_both`], whatever it
/// holds, and can reach a `static` or a thread local. Borrowing the same cell again from inside a
/// scope panics.
///
/// ```
/// use inca_jsfence::ScopedCell;
///
/// let cell = ScopedCell::new(vec![1]);
/// cell.with_mut(|values, value| values.push(value), 2);
/// assert_eq!(cell.with(|values, ()| values.len(), ()), 2);
/// ```
///
/// A scope cannot capture:
///
/// ```compile_fail,E0308
/// # let cell = inca_jsfence::ScopedCell::new(0);
/// let outside = 1;
/// cell.with_mut(|value, ()| *value += outside, ());
/// ```
///
/// Nor can it take a borrowed argument:
///
/// ```compile_fail,E0597
/// # let cell = inca_jsfence::ScopedCell::new(0);
/// let outside = 1;
/// cell.with_mut(|value, more: &i32| *value += more, &outside);
/// ```
///
/// Nor can it take a value that is not `Send`:
///
/// ```compile_fail,E0277
/// # let cell = inca_jsfence::ScopedCell::new(0);
/// let call: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(|| {});
/// cell.with_mut(|_, call: std::rc::Rc<dyn Fn()>| call(), call);
/// ```
// `ScopedCell` wraps this cell and hands it out only inside a scope.
// An engine is kept out only while `rquickjs` is built without `parallel`, which makes it `Send`.
#[allow(clippy::disallowed_types)]
#[derive(Debug, Default)]
pub struct ScopedCell<T: ?Sized>(std::cell::RefCell<T>);

impl<T> ScopedCell<T> {
    /// A cell over `value`.
    // `ScopedCell` wraps this cell and hands it out only inside a scope.
    #[allow(clippy::disallowed_types)]
    #[must_use]
    pub fn new(value: T) -> Self {
        Self(std::cell::RefCell::new(value))
    }
}

impl<T: ?Sized> ScopedCell<T> {
    /// Runs `scope` with a shared borrow of the value.
    ///
    /// # Panics
    ///
    /// Panics inside a `with_mut` scope of the same cell.
    pub fn with<A: Send + 'static, R: 'static>(&self, scope: fn(&T, A) -> R, arg: A) -> R {
        scope(&self.0.borrow(), arg)
    }

    /// Runs `scope` with a mutable borrow of the value.
    ///
    /// # Panics
    ///
    /// Panics inside any scope of the same cell.
    pub fn with_mut<A: Send + 'static, R: 'static>(&self, scope: fn(&mut T, A) -> R, arg: A) -> R {
        scope(&mut self.0.borrow_mut(), arg)
    }

    /// Runs `scope` with a shared borrow of the value and of `other`.
    ///
    /// # Panics
    ///
    /// Panics inside a `with_mut` scope of either cell.
    pub fn with_viewing<V: ?Sized, A: Send + 'static, R: 'static>(
        &self,
        other: &ScopedCell<V>,
        scope: fn(&T, &V, A) -> R,
        arg: A,
    ) -> R {
        scope(&self.0.borrow(), &other.0.borrow(), arg)
    }

    /// Runs `scope` with a mutable borrow of the value and a shared borrow of `other`.
    ///
    /// # Panics
    ///
    /// Panics inside any scope of this cell, or inside a `with_mut` scope of `other`.
    pub fn with_mut_viewing<V: ?Sized, A: Send + 'static, R: 'static>(
        &self,
        other: &ScopedCell<V>,
        scope: fn(&mut T, &V, A) -> R,
        arg: A,
    ) -> R {
        scope(&mut self.0.borrow_mut(), &other.0.borrow(), arg)
    }

    /// Runs `scope` with a mutable borrow of the value and of `other`.
    ///
    /// # Panics
    ///
    /// Panics inside any scope of either cell, or if `other` is this cell.
    pub fn with_mut_both<V: ?Sized, A: Send + 'static, R: 'static>(
        &self,
        other: &ScopedCell<V>,
        scope: fn(&mut T, &mut V, A) -> R,
        arg: A,
    ) -> R {
        scope(&mut self.0.borrow_mut(), &mut other.0.borrow_mut(), arg)
    }
}

#[cfg(test)]
mod tests {
    use super::ScopedCell;

    #[test]
    fn a_scope_writes_one_cell_while_it_reads_another() {
        let written = ScopedCell::new(Vec::new());
        let read: &ScopedCell<[u8]> = &ScopedCell::new([1, 2]);
        written.with_mut_viewing(read, |out, read, more| out.push(read.len() + more), 1);
        assert_eq!(written.with(|out, ()| out.clone(), ()), [3]);
    }

    #[test]
    fn a_scope_writes_two_cells() {
        let first = ScopedCell::new(1);
        let second = ScopedCell::new(2);
        first.with_mut_both(&second, |a, b, ()| std::mem::swap(a, b), ());
        assert_eq!(first.with(|a, ()| *a, ()), 2);
        assert_eq!(second.with(|b, ()| *b, ()), 1);
    }

    #[test]
    fn a_shared_scope_reads_two_cells() {
        let first = ScopedCell::new(1);
        let second = ScopedCell::new(2);
        assert_eq!(first.with_viewing(&second, |a, b, ()| a + b, ()), 3);
    }
}
