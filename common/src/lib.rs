pub mod interner;

use std::ops::Range;

/// Byte offset range into source text.
pub type Span = Range<usize>;

/// A value paired with its source location.
pub type Spanned<T> = (T, Span);

/// An interned string identifier. Cheap to copy and compare.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct SymbolId(u32);

impl SymbolId {
    /// Get the raw index.
    #[inline]
    pub fn index(self) -> u32 {
        self.0
    }

    /// Create from a raw index (for tests and internal use).
    #[inline]
    pub fn from_raw(index: u32) -> Self {
        Self(index)
    }
}

impl std::fmt::Debug for SymbolId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SymbolId({})", self.0)
    }
}

impl std::fmt::Display for SymbolId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "${}", self.0)
    }
}
