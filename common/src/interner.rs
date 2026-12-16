// Todo: Implement string interner

use crate::SymbolId;

pub struct Interner {}

impl Interner {
    pub fn new() -> Self {
        Self {}
    }
    pub fn intern(&mut self, _string: &str) -> SymbolId {
        SymbolId(0)
    }
}
