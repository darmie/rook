use rook_common::{Span, Spanned, SymbolId, interner::Interner};
use rook_diagnostics::Diagnostic;

use crate::{
    ast::{Attribute, Module, Stmt, SuperClassDecl},
    lexer::{Docs, Lexeme, Token, lex},
};

pub mod ast;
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

    fn class_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
    ) -> Option<Spanned<Stmt>> {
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

    fn parse_type_args(&mut self) -> Vec<Spanned<SymbolId>> {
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

    fn parse_attributes(&mut self) -> Vec<Spanned<Attribute>> {
        Vec::new()
    }
}

#[cfg(test)]
mod ast_tests {
    use crate::ast::Stmt;

    use super::*;

    #[test]
    fn test_class_declaration() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Person {}
        "#;
        let result = parser.parse(source);
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..24);
    }

    #[test]
    fn test_class_declaration_error_unclosed() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Person {
        "#;
        let result = parser.parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );

        result.diagnostics[0].eprint(source);
        assert_eq!(
            result.diagnostics[0].message,
            "expected '}' after class body"
        );

        // Check if error doesn't panic the parser
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..24);
    }

    #[test]
    fn test_generic_class_declaration() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Map<K, V> {}
        "#;
        let result = parser.parse(source);

        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..27);
        if let Stmt::Class(class_decl) = stmt {
            assert_eq!(class_decl.type_args.len(), 2);
        }
    }

    #[test]
    fn test_generic_class_declaration_error_unclosed() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Map<K
        "#;
        let result = parser.parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );

        result.diagnostics[0].eprint(source);
        assert_eq!(result.diagnostics[0].message, "expected '>'");

        // Check if error doesn't panic the parser
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..21);
        if let Stmt::Class(class_decl) = stmt {
            assert_eq!(class_decl.type_args.len(), 1);
        }
    }

    // ---- Helpers ----

    fn parse(source: &str) -> ParserResult {
        Parser::new(Interner::new()).parse(source)
    }

    fn class_decls(result: &ParserResult) -> Vec<&crate::ast::ClassDecl> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Class(decl) => Some(decl),
                _ => None,
            })
            .collect()
    }

    fn messages(result: &ParserResult) -> Vec<&str> {
        result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect()
    }

    fn assert_clean(result: &ParserResult) {
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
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

    // ---- Class declarations ----

    #[test]
    fn test_class_defaults() {
        let result = parse("class Person {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        let class = decls[0];
        assert_eq!(class.name.1, 6..12);
        assert!(!class.is_foreign);
        assert!(class.parent.is_none());
        assert!(class.type_args.is_empty());
        assert!(class.methods.is_empty());
        assert!(class.attributes.is_empty());
        assert_eq!(result.module[0].1, 0..15);
    }

    #[test]
    fn test_foreign_class() {
        let result = parse("foreign class Handle {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].is_foreign);
        assert_eq!(decls[0].name.1, 14..20);
        assert_eq!(result.module[0].1, 0..23);
    }

    #[test]
    fn test_foreign_generic_class() {
        let result = parse("foreign class Buffer<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].is_foreign);
        assert_eq!(decls[0].type_args.len(), 1);
    }

    #[test]
    fn test_multiple_classes() {
        let result = parse("class A {}\nclass B {}\n\nclass C {}");
        assert_clean(&result);
        let spans: Vec<_> = result.module.iter().map(|(_, s)| s.clone()).collect();
        assert_eq!(spans, vec![0..10, 11..21, 23..33]);
        let names: Vec<_> = class_decls(&result)
            .iter()
            .map(|c| c.name.1.clone())
            .collect();
        assert_eq!(names, vec![6..7, 17..18, 29..30]);
    }

    #[test]
    fn test_class_body_across_lines() {
        let result = parse("class A\n{\n}\n");
        assert_clean(&result);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 0..11);
    }

    #[test]
    fn test_blank_lines_around_class() {
        let result = parse("\n\n\nclass A {}\n\n\n");
        assert_clean(&result);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 3..13);
    }

    #[test]
    fn test_class_after_comments() {
        let result = parse("// first\n/* second */\nclass A {}");
        assert_clean(&result);
        assert_eq!(result.docs.len(), 2);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 22..32);
    }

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

    // ---- Type arguments ----

    #[test]
    fn test_type_argument_counts() {
        for (source, count) in [
            ("class A {}", 0),
            ("class A<T> {}", 1),
            ("class A<K, V> {}", 2),
            ("class A<X, Y, Z> {}", 3),
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(class_decls(&result)[0].type_args.len(), count, "{source}");
        }
    }

    #[test]
    fn test_type_argument_spans() {
        let result = parse("class Map<K, V> {}");
        assert_clean(&result);
        let spans: Vec<_> = class_decls(&result)[0]
            .type_args
            .iter()
            .map(|(_, s)| s.clone())
            .collect();
        assert_eq!(spans, vec![10..11, 13..14]);
    }

    #[test]
    fn test_type_arguments_may_wrap_lines() {
        for source in [
            "class Map<\nK, V> {}",
            "class Map<K, V\n> {}",
            "class Map<K, V>\n{}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(class_decls(&result)[0].type_args.len(), 2, "{source:?}");
        }
    }

    #[test]
    fn test_type_argument_errors() {
        for (source, first) in [
            ("class A<> {}", "expected type argument"),
            ("class A<K,> {}", "expected type argument"),
            ("class A<1> {}", "expected type argument"),
            ("class A<", "expected type argument"),
            ("class A<K V> {}", "expected '>'"),
            ("class A<K", "expected '>'"),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], first, "{source}");
            assert_eq!(class_decls(&result).len(), 1, "{source}");
        }
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_missing_class_name() {
        for source in [
            "class {}",
            "class 42 {}",
            "class \"A\" {}",
            "class class {}",
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source}");
            assert!(result.module.is_empty(), "{source}");
        }
        let result = parse("class {}");
        assert_eq!(result.diagnostics[0].labels[0].span, 6..7);
    }

    #[test]
    fn test_missing_class_name_at_end_of_input() {
        let result = parse("class");
        assert_eq!(messages(&result), vec!["expected class name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 5..5);
    }

    #[test]
    fn test_unclosed_class_label_points_after_the_brace() {
        for source in [
            "class Person {",
            "class Person {\n",
            "class Person {\n    \n",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, 14..14, "{source:?}");
        }
    }

    #[test]
    fn test_missing_open_brace() {
        let result = parse("class A");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert_eq!(result.module.len(), 1);
    }

    #[test]
    fn test_second_class_on_the_same_line() {
        let result = parse("class A {} class B {}");
        assert_eq!(messages(&result), vec!["expected newline after statement"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 11..16);
        assert_eq!(class_decls(&result).len(), 2);
    }

    #[test]
    fn test_recovery_after_a_bad_class_header() {
        let result = parse("class {}\nclass B {}");
        assert_eq!(messages(&result), vec!["expected class name"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 15..16);
    }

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

    // ---- Superclasses ----

    #[test]
    fn test_class_with_superclass() {
        let result = parse("class Dog is Animal {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(13..19)
        );
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_foreign_class_with_superclass() {
        let result = parse("foreign class Handle is Resource {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].is_foreign);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(24..32)
        );
    }

    #[test]
    fn test_generic_class_with_superclass() {
        let result = parse("class Box<T> is Container {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls[0].type_args.len(), 1);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(16..25)
        );
    }

    #[test]
    fn test_superclass_may_wrap_lines() {
        for source in [
            "class Dog is\nAnimal {}",
            "class Dog is Animal\n{}",
            "class Dog is Animal {\n}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert!(class_decls(&result)[0].parent.is_some(), "{source:?}");
        }
    }

    #[test]
    fn test_superclass_chain() {
        let result = parse("class A {}\nclass B is A {}\nclass C is B {}");
        assert_clean(&result);
        let parents: Vec<_> = class_decls(&result)
            .iter()
            .map(|c| c.parent.as_ref().map(|(_, s)| s.clone()))
            .collect();
        assert_eq!(parents, vec![None, Some(22..23), Some(38..39)]);
    }

    #[test]
    fn test_class_span_with_superclass_excludes_the_newline() {
        let result = parse("class Dog is Animal {}\n");
        assert_clean(&result);
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_missing_superclass_name() {
        for source in [
            "class Dog is {}",
            "class Dog is 42 {}",
            "class Dog is \"A\" {}",
            "class Dog is class Animal {}",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["expected superclass name"],
                "{source}"
            );
            assert!(result.module.is_empty(), "{source}");
        }
        let result = parse("class Dog is {}");
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
    }

    #[test]
    fn test_missing_superclass_name_at_end_of_input() {
        let result = parse("class Dog is");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 12..12);
    }

    #[test]
    fn test_superclass_must_come_before_the_brace() {
        let result = parse("class Dog { is Animal }");
        assert_eq!(messages(&result)[0], "expected '}' after class body");
        assert!(class_decls(&result)[0].parent.is_none());
    }

    #[test]
    fn test_only_one_superclass() {
        let result = parse("class Dog is Animal is Pet {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
    }

    #[test]
    fn test_unclosed_class_with_superclass() {
        let result = parse("class Dog is Animal {");
        assert_eq!(messages(&result), vec!["expected '}' after class body"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 21..21);
        assert!(class_decls(&result)[0].parent.is_some());
    }

    #[test]
    fn test_missing_brace_after_superclass() {
        let result = parse("class Dog is Animal");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert!(class_decls(&result)[0].parent.is_some());
    }

    #[test]
    fn test_recovery_after_a_missing_superclass_name() {
        let result = parse("class Dog is {}\nclass B {}");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 22..23);
    }

    // ---- Superclass type arguments ----

    fn parent_of(decl: &crate::ast::ClassDecl) -> &crate::ast::SuperClassDecl {
        &decl.parent.as_ref().expect("class has a superclass").0
    }

    fn arg_spans(args: &[Spanned<SymbolId>]) -> Vec<Span> {
        args.iter().map(|(_, s)| s.clone()).collect()
    }

    #[test]
    fn test_superclass_type_arguments() {
        let result = parse("class Dog is Animal<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.name.1, 13..19);
        assert_eq!(arg_spans(&parent.type_args), vec![20..21]);
        assert!(decls[0].type_args.is_empty());
    }

    #[test]
    fn test_superclass_with_several_type_arguments() {
        let result = parse("class Pair is Tuple<A, B, C> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.name.1, 14..19);
        assert_eq!(arg_spans(&parent.type_args), vec![20..21, 23..24, 26..27]);
    }

    #[test]
    fn test_superclass_without_type_arguments_has_none() {
        let result = parse("class Dog is Animal {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(parent_of(decls[0]).type_args.is_empty());
    }

    #[test]
    fn test_class_and_superclass_type_arguments_are_kept_apart() {
        let result = parse("class Box<K, V> is Container<V> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![10..11, 13..14]);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.name.1, 19..28);
        assert_eq!(arg_spans(&parent.type_args), vec![29..30]);
    }

    #[test]
    fn test_foreign_generic_class_with_generic_superclass() {
        let result = parse("foreign class Buffer<T> is Resource<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].is_foreign);
        assert_eq!(decls[0].type_args.len(), 1);
        assert_eq!(parent_of(decls[0]).type_args.len(), 1);
    }

    #[test]
    fn test_superclass_type_arguments_may_wrap_lines() {
        for source in [
            "class Dog is Animal<\nT> {}",
            "class Dog is Animal<T\n> {}",
            "class Dog is Animal<T>\n{}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(parent_of(decls[0]).type_args.len(), 1, "{source:?}");
        }
    }

    #[test]
    fn test_generic_superclass_chain() {
        let result = parse("class A<T> {}\nclass B<T> is A<T> {}\nclass C is B<Num> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 3);
        assert!(decls[0].parent.is_none());
        assert_eq!(arg_spans(&parent_of(decls[1]).type_args), vec![30..31]);
        assert_eq!(arg_spans(&parent_of(decls[2]).type_args), vec![49..52]);
    }

    #[test]
    fn test_superclass_span_covers_its_type_arguments() {
        for (source, expected) in [
            ("class Dog is Animal {}", 13..19),
            ("class Dog is Animal<T> {}", 13..22),
            ("class Pair is Tuple<A, B> {}", 14..25),
            ("class Dog is Animal<T>\n{}", 13..22),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let span = decls[0].parent.as_ref().expect("superclass").1.clone();
            assert_eq!(span, expected, "{source:?}");
        }
    }

    #[test]
    fn test_superclass_type_argument_errors() {
        for (source, first) in [
            ("class Dog is Animal<> {}", "expected type argument"),
            ("class Dog is Animal<T,> {}", "expected type argument"),
            ("class Dog is Animal<1> {}", "expected type argument"),
            ("class Dog is Animal<", "expected type argument"),
            ("class Dog is Animal<T U> {}", "expected '>'"),
            ("class Dog is Animal<T {}", "expected '>'"),
            ("class Dog is Animal<T", "expected '>'"),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], first, "{source}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_some(), "{source}");
        }
    }

    #[test]
    fn test_unclosed_superclass_type_arguments_label() {
        let result = parse("class Dog is Animal<T {}");
        assert_eq!(messages(&result), vec!["expected '>'"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 22..23);
    }

    #[test]
    fn test_recovery_after_bad_superclass_type_arguments() {
        let result = parse("class A is B<> {}\nclass C {}");
        assert_eq!(messages(&result)[0], "expected type argument");
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[1].name.1, 24..25);
    }

    #[test]
    fn test_second_class_on_the_line_of_a_generic_superclass() {
        let result = parse("class A is B<T> {} class C {}");
        assert_eq!(messages(&result), vec!["expected newline after statement"]);
        assert_eq!(class_decls(&result).len(), 2);
    }

    #[test]
    fn test_parse_never_panics_on_cut_generic_class_headers() {
        let source = "foreign class Box<K, V> is Container<K, V> {\n}\nclass Dog is Animal<T> {}\n";
        for end in 0..=source.len() {
            let _ = parse(&source[..end]);
        }
        for start in 0..=source.len() {
            let _ = parse(&source[start..]);
        }
    }

    // ---- Newline before `is` ----

    #[test]
    fn test_newline_before_is() {
        for source in [
            "class Dog\nis Animal {}",
            "class Dog\n\nis Animal {}",
            "class Dog<T>\nis Animal {}",
            "class Dog\nis\nAnimal\n{}",
            "foreign class Handle\nis Resource {}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].parent.is_some(), "{source:?}");
        }
    }

    #[test]
    fn test_newline_before_is_keeps_spans() {
        let result = parse("class Dog\nis Animal {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(parent_of(decls[0]).name.1, 13..19);
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_newline_before_is_with_type_arguments() {
        let result = parse("class Dog<T>\nis Animal<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![10..11]);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.name.1, 16..22);
        assert_eq!(arg_spans(&parent.type_args), vec![23..24]);
    }

    #[test]
    fn test_newline_before_is_and_before_the_brace() {
        let result = parse("class Dog\nis Animal<T>\n{\n}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(parent_of(decls[0]).type_args.len(), 1);
        assert_eq!(result.module[0].1, 0..26);
    }

    #[test]
    fn test_missing_superclass_name_after_a_newline() {
        let result = parse("class Dog\nis {}");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
    }

    #[test]
    fn test_only_one_superclass_after_a_newline() {
        let result = parse("class Dog\nis Animal\nis Pet {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
    }

    #[test]
    fn test_name_followed_by_a_newline_and_another_class() {
        let result = parse("class A\nclass B {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert_eq!(result.diagnostics[0].labels[0].span, 8..13);
        assert_eq!(class_decls(&result).len(), 2);
    }
}
