pub mod interner;

use std::ops::Range;

use lasso::Spur;

/// Byte offset range into source text.
pub type Span = Range<usize>;

/// A value paired with its source location.
pub type Spanned<T> = (T, Span);

/// An interned string identifier. Cheap to copy and compare.
pub type SymbolId = Spur;

pub fn symbol_from_usize(u: usize) -> Spur {
    use lasso::Key;
    SymbolId::try_from_usize(u).unwrap_or_default()
}
