use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{self, Attribute, Stmt, Type},
    lexer::Token,
};

impl Parser {
    pub(crate) fn class_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
        is_view: bool,
        is_foreign: bool,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();

        if !self.check(&Token::Class) {
            return None;
        } else {
            self.advance();
            self.skip_new_lines();
        }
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
            if is_foreign {
                let span = self.cur_span();
                self.diagnostics.push(
                    Diagnostic::error("foreign class can not have a superclass")
                        .with_label(span, "here"),
                );
                return None;
            }
            self.skip_new_lines();
            if self.is_at_end() {
                self.diagnostics.push(
                    Diagnostic::error("expected superclass").with_label(self.cur_span(), "here"),
                );
                return None;
            }
            match self.type_expression(false, true) {
                Some((t, pos)) => match t {
                    Type::Path { .. } => {
                        if let Some(with_binding) =
                            self.with_binding_expression((t.clone(), pos.clone()), pos.start)
                        {
                            Some(with_binding)
                        } else {
                            Some((t, pos))
                        }
                    }
                    _ => {
                        let span = self.prev_span();
                        self.diagnostics.push(
                            Diagnostic::error("invalid superclass type")
                                .with_label(span, "here")
                                .with_note("Provide a class name or path"),
                        );
                        None
                    }
                },
                None => {
                    self.diagnostics.push(
                        Diagnostic::error("expected superclass")
                            .with_label(self.cur_span(), "here"),
                    );
                    None
                }
            }
        } else {
            None
        };

        let mut members = vec![];
        let mut end = self.prev_span().end;
        self.skip_new_lines();
        if !self.check(&Token::LeftBrace) {
            self.diagnostics
                .push(Diagnostic::error("expected '{'").with_label(start..end, "here"));
        }
        if self.match_token(&Token::LeftBrace) {
            end = self.prev_span().end;
            self.skip_new_lines();

            match self.peek() {
                Some(Token::Class | Token::Function | Token::Protocol) => {
                    self.skip_new_lines();
                }
                _ => {
                    members = self.parse_members(is_foreign, false);
                }
            }
            if self.expect(&Token::RightBrace, "expected '}' after class body") {
                end = self.prev_span().end;
            } else {
                if !self.is_at_end() {
                    end = self.prev_span().end;
                } else {
                    end = self.cur_span().end;
                }
            }
        }
        self.expect_statement_end();
        Some((
            Stmt::Class(ast::ClassDecl {
                name: (class_sym, class_name_span),
                parent: superclass,
                is_foreign,
                is_view,
                members,
                type_args,
                attributes,
            }),
            start..end,
        ))
    }
}

#[cfg(test)]
mod class_decl_test;
