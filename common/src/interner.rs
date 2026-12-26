// Todo: Implement string interner

use crate::SymbolId;

#[derive(Debug)]
pub struct Interner {
    inner: lasso::ThreadedRodeo,
}

impl Interner {
    pub fn new() -> Self {
        Self {
            inner: lasso::ThreadedRodeo::new(),
        }
    }
    pub fn intern(&mut self, string: &str) -> SymbolId {
        self.inner.get_or_intern(string)
    }

    pub fn resolve(&self, key: &SymbolId) -> &str {
        self.inner.resolve(key)
    }
}
