use rook_common::{Spanned, SymbolId};
use rook_diagnostics::Diagnostic;

use crate::{Parser, lexer::Token};

impl Parser {
    pub (crate) fn parse_type_args(&mut self) -> Vec<Spanned<SymbolId>> {
        let mut type_args = Vec::new();
        // <
        if self.match_token(&Token::Lt) {
            self.skip_new_lines();

            if !self.check(&Token::Ident) {
                let span = self.cur_span();
                self.diagnostics
                    .push(Diagnostic::error("expected type argument").with_label(span, "here"));
                return type_args;
            }
            self.skip_new_lines();
            self.advance();

            let type_name = self.previous().text.clone();
            let type_name_span = self.previous().span.clone();
            let type_sym = self.interner.intern(&type_name);

            type_args.push((type_sym, type_name_span));

            self.skip_new_lines();

            while self.match_token(&Token::Comma) {
                self.skip_new_lines();
                if !self.check(&Token::Ident) {
                    let span = self.cur_span();
                    self.diagnostics
                        .push(Diagnostic::error("expected type argument").with_label(span, "here"));
                    break;
                }
                self.skip_new_lines();
                self.advance();

                let type_name = self.previous().text.clone();
                let type_name_span = self.previous().span.clone();
                let type_sym = self.interner.intern(&type_name);

                type_args.push((type_sym, type_name_span));
            }

            self.skip_new_lines();
            self.expect(&Token::Gt, "expected '>'");
        }

        type_args
    }
}
