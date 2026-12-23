use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{Parser, ast::{Attribute, ProtocolDecl, Stmt}, lexer::Token};

impl Parser {
    pub(crate) fn protocol_decl(&mut self,   start: usize,
        attributes: Vec<Spanned<Attribute>>,) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        self.match_token(&Token::Protocol);
        self.skip_new_lines();
        if !self.check(&Token::Ident) {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error("expected protocol name").with_label(span, "here"));
            return None;
        }
        self.advance();

        let proto_name = self.previous().text.clone();
        let proto_name_span = self.previous().span.clone();
        let proto_sym = self.interner.intern(&proto_name);

        let type_args = if self.check(&Token::Lt) {
            self.parse_type_args()
        } else {
            Vec::new()
        };

        self.skip_new_lines();
        self.expect(&Token::LeftBrace, "expected '{' after protocol name");
        self.skip_new_lines();

        let methods = Vec::new();

        self.expect(&Token::RightBrace, "expected '}'");
        let end = self.prev_span().end;
        self.expect_statement_end();

        Some((Stmt::Protocol(ProtocolDecl{ name: (proto_sym, proto_name_span), methods, type_args, attributes }), start..end))
    }
}

#[cfg(test)]
mod protocol_decl_test {
    use rook_common::{Span, Spanned, interner::Interner};
    use rook_diagnostics::Diagnostic;

    use crate::{
        Parser, ParserResult,
        ast::{ProtocolDecl, Stmt, Type},
        lexer::lex,
        parser_tests,
    };

    // ---- Helpers ----

    /// What one call to `protocol_decl` produced.
    struct Outcome {
        stmt: Option<Spanned<Stmt>>,
        diagnostics: Vec<Diagnostic>,
        /// The source from the first token the call left unread.
        rest: String,
    }

    fn parser_for(source: &str) -> Parser {
        let (lexemes, _docs, errors) = lex(source);
        let mut parser = Parser::new(Interner::new());
        parser.tokens = lexemes;
        parser.diagnostics = errors;
        parser
    }

    /// Calls `protocol_decl` the way `declaration` does: after the newlines,
    /// with the offset of the first token.
    fn read(parser: &mut Parser) -> Option<Spanned<Stmt>> {
        parser.skip_new_lines();
        let start = parser.cur_span().start;
        parser.protocol_decl(start, vec![])
    }

    fn rest_of(parser: &Parser, source: &str) -> String {
        parser
            .peek_lexeme()
            .map(|lexeme| source[lexeme.span.start..].to_string())
            .unwrap_or_default()
    }

    fn run(source: &str) -> Outcome {
        let mut parser = parser_for(source);
        let stmt = read(&mut parser);
        let rest = rest_of(&parser, source);
        Outcome {
            stmt,
            diagnostics: parser.diagnostics,
            rest,
        }
    }

    fn protocol(stmt: &Stmt) -> &ProtocolDecl {
        match stmt {
            Stmt::Protocol(decl) => decl,
            other => panic!("expected a protocol, found {other:?}"),
        }
    }

    /// The statement of a source that reads without a diagnostic.
    fn clean(source: &str) -> Spanned<Stmt> {
        let outcome = run(source);
        assert!(
            outcome.diagnostics.is_empty(),
            "{source:?}: {:?}",
            outcome.diagnostics
        );
        outcome
            .stmt
            .unwrap_or_else(|| panic!("{source:?}: no protocol was read"))
    }

    fn messages(outcome: &Outcome) -> Vec<&str> {
        outcome
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect()
    }

    fn first_label(outcome: &Outcome) -> Span {
        outcome.diagnostics[0].labels[0].span.clone()
    }

    fn arg_spans(decl: &ProtocolDecl) -> Vec<Span> {
        decl.type_args
            .iter()
            .map(|(_, span)| span.clone())
            .collect()
    }

    /// Holds for any source, valid or not: the statement and everything in it
    /// lie inside the source, and the name and the arguments lie inside the
    /// statement.
    fn check_stmt(source: &str, stmt: &Spanned<Stmt>) {
        let (node, span) = stmt;
        assert!(
            span.start <= span.end && span.end <= source.len(),
            "{source:?}: bad span {span:?}"
        );
        let decl = protocol(node);
        let inside = |child: &Span| child.start >= span.start && child.end <= span.end;
        assert!(
            inside(&decl.name.1),
            "{source:?}: bad name {:?}",
            decl.name.1
        );
        for (_, arg) in &decl.type_args {
            assert!(inside(arg), "{source:?}: bad argument {arg:?} in {span:?}");
        }
    }

    /// Reads protocols until the source ends or a call makes no progress.
    fn check_source(source: &str) {
        let mut parser = parser_for(source);
        for _ in 0..16 {
            if parser.is_at_end() {
                break;
            }
            let before = parser.curr_pos;
            if let Some(stmt) = read(&mut parser) {
                check_stmt(source, &stmt);
            }
            if parser.curr_pos == before {
                break;
            }
        }
        for diagnostic in &parser.diagnostics {
            for label in &diagnostic.labels {
                assert!(label.span.end <= source.len(), "{source:?}: {label:?}");
            }
        }
    }

    // ---- Names ----

    #[test]
    fn test_a_protocol_has_a_name_and_an_empty_body() {
        for (source, name) in [
            ("protocol Comparable {}", "Comparable"),
            ("protocol Comparable{}", "Comparable"),
            ("protocol  A  {  }", "A"),
            ("protocol A {\n}", "A"),
            ("protocol A {\n\n}", "A"),
            ("protocol A\n{}", "A"),
            ("protocol\nComparable\n{\n}", "Comparable"),
        ] {
            let outcome = run(source);
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.rest, "", "{source:?}");
            let (stmt, span) = outcome.stmt.expect(source);
            let decl = protocol(&stmt);
            assert_eq!(&source[decl.name.1.clone()], name, "{source:?}");
            assert_eq!(span, 0..source.len(), "{source:?}");
            assert!(decl.methods.is_empty(), "{source:?}");
            assert!(decl.type_args.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_starts_at_its_keyword() {
        for (source, span) in [
            ("// c\nprotocol A {}", 5..18),
            ("\n\nprotocol A {}", 2..15),
            ("protocol A {} // c", 0..13),
        ] {
            let (_, found) = clean(source);
            assert_eq!(found, span, "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_ends_at_its_brace_and_takes_the_newline_after_it() {
        let source = "protocol A {}\nprotocol B {}\n";
        let mut parser = parser_for(source);
        let first = read(&mut parser).expect("first protocol");
        assert_eq!(first.1, 0..13);
        assert_eq!(rest_of(&parser, source), "protocol B {}\n");
        let second = read(&mut parser).expect("second protocol");
        assert_eq!(second.1, 14..27);
        assert_eq!(rest_of(&parser, source), "");
        assert!(parser.diagnostics.is_empty());
        assert_ne!(protocol(&first.0).name.0, protocol(&second.0).name.0);
    }

    #[test]
    fn test_protocols_with_the_same_name_share_a_symbol() {
        let source = "protocol A {}\nprotocol A {}";
        let mut parser = parser_for(source);
        let first = read(&mut parser).expect("first protocol");
        let second = read(&mut parser).expect("second protocol");
        assert_eq!(protocol(&first.0).name.0, protocol(&second.0).name.0);
    }

    // ---- Type arguments ----

    #[test]
    fn test_a_protocol_may_have_type_arguments() {
        for (source, spans) in [
            ("protocol A<T> {}", vec![11..12]),
            ("protocol A<K, V> {}", vec![11..12, 14..15]),
            ("protocol A<T,> {}", vec![11..12]),
            ("protocol A<\nT\n> {}", vec![12..13]),
            ("protocol A<T: Comparable> {}", vec![11..24]),
            ("protocol A<T: B with C> {}", vec![11..22]),
        ] {
            let (stmt, span) = clean(source);
            assert_eq!(arg_spans(protocol(&stmt)), spans, "{source:?}");
            assert_eq!(span, 0..source.len(), "{source:?}");
            check_stmt(source, &(stmt, span));
        }
    }

    #[test]
    fn test_a_protocol_without_type_arguments_has_none() {
        let (stmt, _) = clean("protocol A {}");
        assert!(protocol(&stmt).type_args.is_empty());
    }

    #[test]
    fn test_a_protocol_type_argument_keeps_its_bound() {
        let source = "protocol A<T: Comparable> {}";
        let (stmt, _) = clean(source);
        let decl = protocol(&stmt);
        let Type::Bound { name, binding } = &decl.type_args[0].0 else {
            panic!("expected a bound, found {:?}", decl.type_args[0].0);
        };
        assert_eq!(&source[name.1.clone()], "T");
        assert_eq!(&source[binding.1.clone()], "Comparable");
    }

    // ---- Errors ----

    #[test]
    fn test_a_protocol_without_a_name_is_reported() {
        for (source, label, rest) in [
            ("protocol {}", 9..10, "{}"),
            ("protocol 42 {}", 9..11, "42 {}"),
            ("protocol class {}", 9..14, "class {}"),
            ("protocol", 8..8, ""),
        ] {
            let outcome = run(source);
            assert!(outcome.stmt.is_none(), "{source:?}");
            assert_eq!(messages(&outcome), ["expected protocol name"], "{source:?}");
            assert_eq!(first_label(&outcome), label, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_without_a_brace_is_still_read() {
        for (source, end) in [("protocol A", 10), ("protocol A<T>", 13)] {
            let outcome = run(source);
            assert_eq!(
                messages(&outcome),
                ["expected '{' after protocol name", "expected '}'"],
                "{source:?}"
            );
            assert_eq!(first_label(&outcome), end..end, "{source:?}");
            let (stmt, span) = outcome.stmt.expect(source);
            assert_eq!(span, 0..end, "{source:?}");
            assert_eq!(&source[protocol(&stmt).name.1.clone()], "A", "{source:?}");
        }
    }

    #[test]
    fn test_an_unclosed_protocol_is_reported() {
        for (source, end) in [("protocol A {", 12), ("protocol A {\n", 13)] {
            let outcome = run(source);
            assert_eq!(messages(&outcome), ["expected '}'"], "{source:?}");
            let (_, span) = outcome.stmt.expect(source);
            assert_eq!(span, 0..end, "{source:?}");
        }
    }

    #[test]
    fn test_a_token_after_a_protocol_on_its_line_is_reported() {
        for (source, label, rest) in [
            ("protocol A {} x", 14..15, "x"),
            ("protocol A {} protocol B {}", 14..22, "protocol B {}"),
        ] {
            let outcome = run(source);
            assert_eq!(
                messages(&outcome),
                ["expected newline after statement"],
                "{source:?}"
            );
            assert_eq!(first_label(&outcome), label, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
            let (stmt, span) = outcome.stmt.expect(source);
            assert_eq!(span, 0..13, "{source:?}");
            assert_eq!(&source[protocol(&stmt).name.1.clone()], "A", "{source:?}");
        }
    }

    #[test]
    fn test_an_unclosed_type_argument_list_keeps_the_protocol() {
        let source = "protocol A<T {}";
        let outcome = run(source);
        assert_eq!(messages(&outcome), ["expected '>'"]);
        assert_eq!(first_label(&outcome), 13..14);
        assert_eq!(outcome.rest, "");
        let (stmt, span) = outcome.stmt.expect(source);
        assert_eq!(span, 0..15);
        assert_eq!(arg_spans(protocol(&stmt)), vec![11..12]);
    }

    #[test]
    fn test_an_empty_type_argument_list_is_reported_first() {
        let source = "protocol A<> {}";
        let outcome = run(source);
        assert_eq!(messages(&outcome)[0], "expected type argument");
        assert_eq!(first_label(&outcome), 11..12);
        let (stmt, _) = outcome.stmt.expect(source);
        assert_eq!(&source[protocol(&stmt).name.1.clone()], "A");
    }

    // ---- Spans hold for every source ----

    #[test]
    fn test_spans_of_valid_and_invalid_protocols_stay_inside_the_source() {
        for source in [
            "protocol A {}",
            "protocol A<T> {}",
            "protocol A<K, V,> {}",
            "protocol A<T: B with C> {}",
            "protocol\nA\n{\n}",
            "protocol",
            "protocol A",
            "protocol A<",
            "protocol A<T",
            "protocol A<T>",
            "protocol A {",
            "protocol A<> {}",
            "protocol A {} x",
            "protocol {}",
            "protocol A with B {}",
            "protocol A is B {}",
            "protocol A { <(other: Self): Bool }",
        ] {
            check_source(source);
        }
    }

    #[test]
    fn test_every_cut_of_protocols_is_read_without_a_panic() {
        let source = "protocol Comparable<T: A with B> {\n  <(other: Self): Bool\n}\nprotocol P with C {}\nprotocol Q is R {}\nprotocol S<K, V> {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                check_source(cut);
            }
        }
    }
    // ---- In a module ----

    fn protocols(result: &ParserResult) -> Vec<&ProtocolDecl> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Protocol(decl) => Some(decl),
                _ => None,
            })
            .collect()
    }

    fn kinds(result: &ParserResult) -> Vec<&'static str> {
        result
            .module
            .iter()
            .map(|(stmt, _)| match stmt {
                Stmt::Protocol(_) => "protocol",
                Stmt::Class(_) => "class",
                Stmt::Expr(_) => "expr",
                _ => "other",
            })
            .collect()
    }

    fn names<'a>(source: &'a str, result: &ParserResult) -> Vec<&'a str> {
        protocols(result)
            .iter()
            .map(|decl| &source[decl.name.1.clone()])
            .collect()
    }

    #[test]
    fn test_a_module_reads_its_protocols_in_order() {
        for (source, expected) in [
            ("protocol A {}", vec!["A"]),
            ("protocol A {}\nprotocol B {}", vec!["A", "B"]),
            ("protocol A {}\n\n\nprotocol B {}\n", vec!["A", "B"]),
            ("class A {}\nprotocol B {}\nclass C {}", vec!["B"]),
        ] {
            let result = parser_tests::parse(source);
            parser_tests::assert_clean(&result);
            assert_eq!(names(source, &result), expected, "{source:?}");
        }
    }

    #[test]
    fn test_a_module_keeps_protocols_and_classes_apart() {
        let source = "class A {}\nprotocol B {}\nclass C {}";
        let result = parser_tests::parse(source);
        parser_tests::assert_clean(&result);
        assert_eq!(kinds(&result), ["class", "protocol", "class"]);
        let spans: Vec<_> = result.module.iter().map(|(_, span)| span.clone()).collect();
        assert_eq!(spans, vec![0..10, 11..24, 25..35]);
    }

    #[test]
    fn test_a_module_protocol_keeps_its_type_arguments() {
        let result = parser_tests::parse("protocol A<K, V> {}");
        parser_tests::assert_clean(&result);
        assert_eq!(arg_spans(protocols(&result)[0]), vec![11..12, 14..15]);
    }

    #[test]
    fn test_a_modifier_before_a_protocol_is_reported() {
        for (source, message, label) in [
            ("unsafe protocol A {}", "unexpected 'Unsafe'", 0..6),
            ("foreign protocol A {}", "unexpected 'Foreign'", 0..7),
            ("view protocol A {}", "unexpected 'View'", 0..4),
            ("volatile protocol A {}", "unexpected 'Volatile'", 0..8),
        ] {
            let result = parser_tests::parse(source);
            assert_eq!(parser_tests::messages(&result), [message], "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            assert_eq!(names(source, &result), ["A"], "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_error_does_not_swallow_the_next_class() {
        for (source, first, expected) in [
            (
                "protocol {}\nclass B {}",
                "expected protocol name",
                vec!["class"],
            ),
            (
                "protocol A\nclass B {}",
                "expected '{' after protocol name",
                vec!["protocol", "class"],
            ),
            (
                "protocol A {\nclass B {}",
                "expected '}'",
                vec!["protocol", "class"],
            ),
        ] {
            let result = parser_tests::parse(source);
            assert_eq!(parser_tests::messages(&result)[0], first, "{source:?}");
            assert_eq!(kinds(&result), expected, "{source:?}");
            assert_eq!(parser_tests::class_decls(&result).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn test_a_token_after_a_module_protocol_is_the_next_statement() {
        let source = "protocol A {} x";
        let result = parser_tests::parse(source);
        assert_eq!(
            parser_tests::messages(&result),
            ["expected newline after statement"]
        );
        assert_eq!(kinds(&result), ["protocol", "expr"]);
    }

    #[test]
    fn test_a_module_protocol_without_a_name_reads_nothing() {
        for source in ["protocol", "protocol {}"] {
            let result = parser_tests::parse(source);
            assert_eq!(
                parser_tests::messages(&result),
                ["expected protocol name"],
                "{source:?}"
            );
            assert!(protocols(&result).is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_every_cut_of_a_module_with_protocols_is_read_without_a_panic() {
        let source =
            "#a\nprotocol A<T: B with C> {}\nclass D {}\nunsafe protocol E {\nprotocol F {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parser_tests::parse(cut);
                parser_tests::module_texts(cut, &result);
            }
        }
    }
}
