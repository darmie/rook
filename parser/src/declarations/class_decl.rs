use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{Parser, ast::{self, Attribute, Stmt, SuperClassDecl}, lexer::Token};

impl Parser {
    pub (crate) fn class_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        let is_foreign = self.match_token(&Token::Foreign);
        self.expect(&Token::Class, "expected 'class'");
        self.skip_new_lines();

        if !self.check(&Token::Ident) {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error("expected class name").with_label(span, "here"));
            return None;
        }
        self.advance();

        let class_name = self.previous().text.clone();
        let class_name_span = self.previous().span.clone();
        let class_sym = self.interner.intern(&class_name);

        let type_args = if self.check(&Token::Lt) {
            self.parse_type_args()
        } else {
            Vec::new()
        };

        self.skip_new_lines();

        // class Dog is Animal
        let superclass = if self.match_token(&Token::Is) {
            self.skip_new_lines();
            if !self.check(&Token::Ident) {
                let span = self.cur_span();
                self.diagnostics
                    .push(Diagnostic::error("expected superclass name").with_label(span, "here"));
                return None;
            }
            self.advance();

            let s_class_name = self.previous().text.clone();
            let s_class_name_span = self.previous().span.clone();
            let s_class_sym = self.interner.intern(&s_class_name);

            let s_type_args = if self.check(&Token::Lt) {
                self.parse_type_args()
            } else {
                Vec::new()
            };

            Some((
                SuperClassDecl {
                    name: (s_class_sym, s_class_name_span.clone()),
                    type_args: s_type_args,
                },
                s_class_name_span.start..self.prev_span().end,
            ))
        } else {
            None
        };

        self.skip_new_lines();
        self.expect(&Token::LeftBrace, "expected '{' after class name");
        self.skip_new_lines();

        let methods = Vec::new();

        self.expect(&Token::RightBrace, "expected '}' after class body");
        let end = self.prev_span().end;
        self.expect_statement_end();

        Some((
            Stmt::Class(ast::ClassDecl {
                name: (class_sym, class_name_span),
                parent: superclass,
                is_foreign,
                methods,
                type_args,
                attributes,
            }),
            start..end,
        ))
    }
}
