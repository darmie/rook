// Todo: Implement string interner

use crate::SymbolId;

#[derive(Debug)]
pub struct Interner {}

impl Interner {
    pub fn new() -> Self {
        Self {}
    }
    pub fn intern(&mut self, _string: &str) -> SymbolId {
        SymbolId(0)
    }
}
