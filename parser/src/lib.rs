use rook_common::{Span, Spanned, interner::Interner};
use rook_diagnostics::Diagnostic;

use crate::{
    ast::{Module, Stmt},
    lexer::{Docs, Lexeme, Token, lex},
};

pub mod ast;
mod declarations;
mod num;
mod lexer;

pub struct ParserResult {
    pub module: Module,
    pub docs: Vec<Docs>,
    pub diagnostics: Vec<Diagnostic>,
    pub interner: Interner,
}

pub struct Parser {
    tokens: Vec<Lexeme>,
    curr_pos: usize,
    diagnostics: Vec<Diagnostic>,
    docs: Vec<Docs>,
    interner: Interner,
}

impl Parser {
    pub fn new(interner: Interner) -> Self {
        Self {
            tokens: Vec::new(),
            curr_pos: 0,
            diagnostics: Vec::new(),
            docs: Vec::new(),
            interner,
        }
    }
    pub fn parse(mut self, source: &str) -> ParserResult {
        let (lexemes, docs, errors) = lex(source);
        self.tokens = lexemes;
        self.docs = docs;
        self.diagnostics = errors;

        ParserResult {
            module: self.parse_statements(),
            docs: std::mem::take(&mut self.docs),
            diagnostics: self.diagnostics,
            interner: self.interner,
        }
    }

    pub fn is_at_end(&self) -> bool {
        self.curr_pos >= self.tokens.len()
    }

    pub fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.curr_pos).map(|lexeme| &lexeme.token)
    }

    pub fn peek_lexeme(&self) -> Option<&Lexeme> {
        self.tokens.get(self.curr_pos)
    }

    pub fn peek_next(&self) -> Option<&Token> {
        if !self.is_at_end() {
            return self
                .tokens
                .get(self.curr_pos + 1)
                .map(|lexeme| &lexeme.token);
        }

        None
    }

    pub fn peek_next_lexeme(&self) -> Option<&Lexeme> {
        if !self.is_at_end() {
            return self.tokens.get(self.curr_pos + 1);
        }

        None
    }

    pub fn previous(&self) -> &Lexeme {
        &self.tokens[self.curr_pos - 1]
    }

    pub fn check(&self, tok: &Token) -> bool {
        self.peek() == Some(tok)
    }

    pub fn match_token(&mut self, tok: &Token) -> bool {
        if self.check(tok) {
            self.advance();
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, tok: &Token, error: &str) -> bool {
        if self.match_token(tok) {
            true
        } else {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error(error).with_label(span, "here"));
            false
        }
    }

    pub fn advance(&mut self) {
        self.curr_pos += 1;
    }

    pub fn skip_new_lines(&mut self) {
        while self.check(&Token::Newline) {
            self.advance();
        }
    }

    pub fn cur_span(&self) -> Span {
        if let Some(lexeme) = self.peek_lexeme() {
            lexeme.span.clone()
        } else if let Some(lexeme) = self.tokens.iter().rev().find(|t| t.token != Token::Newline) {
            lexeme.span.end..lexeme.span.end
        } else {
            0..0
        }
    }

    pub fn prev_span(&self) -> Span {
        if self.curr_pos > 0 {
            self.tokens[self.curr_pos - 1].span.clone()
        } else {
            0..0
        }
    }

    fn parse_statements(&mut self) -> ast::Module {
        let mut statements = ast::Module::new();

        self.skip_new_lines();

        // loop through all tokens until end
        while !self.is_at_end() {
            match self.declaration() {
                Some(stmt) => statements.push(stmt),
                None => {
                    // Error recovery: parser doesn't panic
                    self.advance();
                    self.skip_new_lines();
                }
            }
            self.skip_new_lines();
        }

        statements
    }

    fn expect_statement_end(&mut self) {
        if self.is_at_end() {
            return;
        }
        if self.check(&Token::Newline) || self.check(&Token::RightBrace) {
            if self.check(&Token::Newline) {
                self.advance();
            }
            return;
        }
        // `else` terminates the then-branch body of an if statement
        if self.check(&Token::Else) {
            return;
        }
        // Allow semicolons if we ever add them
        let span = self.cur_span();
        self.diagnostics
            .push(Diagnostic::error("expected newline after statement").with_label(span, "here"));
    }

    fn declaration(&mut self) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        let start = self.cur_span().start;

        // A declaration could begin with an attribute
        let attributes = self.parse_attributes();

        match self.peek()? {
            Token::Class | Token::Foreign => self.class_decl(start, attributes),

            _ => None,
        }
    }
}

#[cfg(test)]
mod ast_tests {
    use crate::ast::Stmt;
    use rook_common::SymbolId;

    use super::*;

    // ---- Helpers ----

    pub(crate) fn parse(source: &str) -> ParserResult {
        Parser::new(Interner::new()).parse(source)
    }

    pub(crate) fn class_decls(result: &ParserResult) -> Vec<&crate::ast::ClassDecl> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Class(decl) => Some(decl),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn messages(result: &ParserResult) -> Vec<&str> {
        result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect()
    }

    pub(crate) fn assert_clean(result: &ParserResult) {
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
    }

    pub(crate) fn parent_of(decl: &crate::ast::ClassDecl) -> &crate::ast::SuperClassDecl {
        &decl.parent.as_ref().expect("class has a superclass").0
    }

    pub(crate) fn arg_spans(args: &[Spanned<SymbolId>]) -> Vec<Span> {
        args.iter().map(|(_, s)| s.clone()).collect()
    }

    // ---- Empty and trivial modules ----

    #[test]
    fn test_empty_source() {
        let result = parse("");
        assert_clean(&result);
        assert!(result.module.is_empty());
    }

    #[test]
    fn test_blank_source() {
        let result = parse("  \n\n\t\n  ");
        assert_clean(&result);
        assert!(result.module.is_empty());
    }

    #[test]
    fn test_comments_only_source() {
        let result = parse("// a\n/* b */\n//! c\n/// d\n");
        assert_clean(&result);
        assert!(result.module.is_empty());
        assert_eq!(result.docs.len(), 4);
    }

    // ---- Documentation comments ----

    #[test]
    fn test_docs_are_collected() {
        let result = parse("//! about\n/// the class\nclass A {}");
        assert_clean(&result);
        assert_eq!(result.docs.len(), 2);
        assert!(matches!(result.docs[0].kind, crate::lexer::DocKind::Module));
        assert!(matches!(
            result.docs[1].kind,
            crate::lexer::DocKind::Declaration
        ));
        assert_eq!(crate::lexer::module_docs(&result.docs), "about");
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_unsupported_top_level_tokens_do_not_hide_later_classes() {
        let result = parse("class A {}\nfoo bar baz\nclass B {}");
        assert_eq!(class_decls(&result).len(), 2);
    }

    #[test]
    fn test_lexer_diagnostics_come_first() {
        let result = parse("\"a\\qb\"\nclass {}");
        assert_eq!(
            messages(&result),
            vec!["unknown escape sequence '\\q'", "expected class name"]
        );
    }

    #[test]
    fn test_unterminated_string_is_reported_by_parse() {
        let result = parse("class A {} \"oops");
        assert!(
            messages(&result)
                .iter()
                .any(|m| m.contains("Unterminated string")),
            "{:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_parse_never_panics_on_truncated_or_cut_input() {
        let source =
            "var x = 1\nforeign class Map<K, V> {\n}\nclass Dog {\n}\nif (x) {}\n\"s %(x)\"\n";
        for end in 0..=source.len() {
            let _ = parse(&source[..end]);
        }
        for start in 0..=source.len() {
            let _ = parse(&source[start..]);
        }
    }
}
