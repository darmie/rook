use std::ops::Range;

/// Byte offset range into source text.
pub type Span = Range<usize>;

/// A value paired with its source location.
pub type Spanned<T> = (T, Span);