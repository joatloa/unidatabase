//! Connections that are thrown away if a migration is cancelled.

use std::ops::{Deref, DerefMut};

use crate::interface::{Context, Dialect, Target};

// -------------------- Discard --------------------

/// A guard whose connection may have to be thrown away.
pub(crate) trait Discard {
    /// Closes the connection once it is released, instead of reusing it.
    fn discard(&mut self);
}

/// A connection borrowed from the caller, who decides what happens to it.
impl<C> Discard for &mut C {
    fn discard(&mut self) {}
}

// -------------------- Session --------------------

/// Discards the connection unless [`finish`](Self::finish) is called.
///
/// A cancelled migration may have left MySQL's lock behind, which belongs to the
/// connection. The other databases have nothing to clean up, and closing the
/// connection would lose an in-memory SQLite database.
pub(crate) struct Session<G: Discard> {
    guard: G,
    armed: bool,
}

impl<G> Session<G>
where
    G: Discard + DerefMut<Target: Context>,
{
    pub(crate) fn new(guard: G) -> Self {
        Self {
            guard,
            armed: <<G::Target as Context>::Target as Target>::DIALECT == Dialect::MySql,
        }
    }

    pub(crate) fn finish(mut self) {
        self.armed = false;
    }
}

impl<G: Discard + Deref> Deref for Session<G> {
    type Target = G::Target;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<G: Discard + DerefMut> DerefMut for Session<G> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

impl<G: Discard> Drop for Session<G> {
    fn drop(&mut self) {
        if self.armed {
            self.guard.discard();
        }
    }
}
