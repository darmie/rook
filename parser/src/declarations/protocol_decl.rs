use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{Attribute, ProtocolDecl, Stmt},
    lexer::Token,
};

impl Parser {
    pub(crate) fn protocol_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
    ) -> Option<Spanned<Stmt>> {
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
        let mut members = vec![];
        match self.peek() {
            Some(
                Token::Hash | Token::HashBang | Token::Class | Token::Function | Token::Protocol,
            ) => {
                self.skip_new_lines();
            }
            _ => {
                members = self.parse_members(false, true);
            }
        }

        let mut end = self.prev_span().end;
        if self.expect(&Token::RightBrace, "expected '}'") {
            end = self.prev_span().end;
        }
        // else {

        //     if !self.is_at_end() {
        //         end = self.prev_span().end;
        //     } else {
        //         println!("HERE");
        //         end = self.cur_span().end;
        //     }
        // }

        self.expect_statement_end();

        Some((
            Stmt::Protocol(ProtocolDecl {
                name: (proto_sym, proto_name_span),
                members,
                type_args,
                attributes,
            }),
            start..end,
        ))
    }
}

#[cfg(test)]
mod protocol_decl_test {
    use std::{sync::mpsc, thread, time::Duration};

    use rook_common::{Span, Spanned, interner::Interner};
    use rook_diagnostics::Diagnostic;

    use crate::{
        Parser, ParserResult,
        ast::{
            Attribute, AttributeBody, AttributeLiteral, Member, MethodSig, ProtocolDecl, Stmt, Type,
        },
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
        parser_for_with(Interner::new(), source)
    }

    /// Like `parser_for`, with an interner the caller supplies.
    fn parser_for_with(interner: Interner, source: &str) -> Parser {
        let (lexemes, _docs, errors) = lex(source);
        let mut parser = Parser::new(interner);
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
        run_with(Interner::new(), source).0
    }

    /// Like `run`, with an interner the caller supplies and gets back.
    fn run_with(interner: Interner, source: &str) -> (Outcome, Interner) {
        let mut parser = parser_for_with(interner, source);
        let stmt = read(&mut parser);
        let rest = rest_of(&parser, source);
        let outcome = Outcome {
            stmt,
            diagnostics: parser.diagnostics,
            rest,
        };
        (outcome, parser.interner)
    }

    fn protocol(stmt: &Stmt) -> &ProtocolDecl {
        match stmt {
            Stmt::Protocol(decl) => decl,
            other => panic!("expected a protocol, found {other:?}"),
        }
    }

    /// The statement of a source that reads without a diagnostic.
    fn clean(source: &str) -> Spanned<Stmt> {
        clean_with(Interner::new(), source).0
    }

    /// Like `clean`, with an interner the caller supplies and gets back.
    fn clean_with(interner: Interner, source: &str) -> (Spanned<Stmt>, Interner) {
        let (outcome, interner) = run_with(interner, source);
        assert!(
            outcome.diagnostics.is_empty(),
            "{source:?}: {:?}",
            outcome.diagnostics
        );
        let stmt = outcome
            .stmt
            .unwrap_or_else(|| panic!("{source:?}: no protocol was read"));
        (stmt, interner)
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
    fn check_source(interner: Interner, source: &str) -> Interner {
        let mut parser = parser_for_with(interner, source);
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
        parser.interner
    }

    // ---- Names ----

    #[test]
    fn test_a_protocol_has_a_name_and_an_empty_body() {
        let mut interner = Interner::new();
        for (source, name) in [
            ("protocol Comparable {}", "Comparable"),
            ("protocol Comparable{}", "Comparable"),
            ("protocol  A  {  }", "A"),
            ("protocol A {\n}", "A"),
            ("protocol A {\n\n}", "A"),
            ("protocol A\n{}", "A"),
            ("protocol\nComparable\n{\n}", "Comparable"),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.rest, "", "{source:?}");
            let (stmt, span) = outcome.stmt.expect(source);
            let decl = protocol(&stmt);
            assert_eq!(&source[decl.name.1.clone()], name, "{source:?}");
            assert_eq!(span, 0..source.len(), "{source:?}");
            assert!(decl.members.is_empty(), "{source:?}");
            assert!(decl.type_args.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_starts_at_its_keyword() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("// c\nprotocol A {}", 5..18),
            ("\n\nprotocol A {}", 2..15),
            ("protocol A {} // c", 0..13),
        ] {
            let ((_, found), next) = clean_with(interner, source);
            interner = next;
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
        let mut interner = Interner::new();
        for (source, spans) in [
            ("protocol A<T> {}", vec![11..12]),
            ("protocol A<K, V> {}", vec![11..12, 14..15]),
            ("protocol A<T,> {}", vec![11..12]),
            ("protocol A<\nT\n> {}", vec![12..13]),
            ("protocol A<T: Comparable> {}", vec![11..24]),
            ("protocol A<T: B with C> {}", vec![11..22]),
        ] {
            let ((stmt, span), next) = clean_with(interner, source);
            interner = next;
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
        let mut interner = Interner::new();
        for (source, label, rest) in [
            ("protocol {}", 9..10, "{}"),
            ("protocol 42 {}", 9..11, "42 {}"),
            ("protocol class {}", 9..14, "class {}"),
            ("protocol", 8..8, ""),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.stmt.is_none(), "{source:?}");
            assert_eq!(messages(&outcome), ["expected protocol name"], "{source:?}");
            assert_eq!(first_label(&outcome), label, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }

    #[test]
    fn test_a_protocol_without_a_brace_is_still_read() {
        let mut interner = Interner::new();
        for (source, end) in [("protocol A", 10), ("protocol A<T>", 13)] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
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
        let mut interner = Interner::new();
        for (source, end) in [("protocol A {", 12), ("protocol A {\n", 13)] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome), ["expected '}'"], "{source:?}");
            let (_, span) = outcome.stmt.expect(source);
            assert_eq!(span, 0..end, "{source:?}");
        }
    }

    #[test]
    fn test_a_token_after_a_protocol_on_its_line_is_reported() {
        let mut interner = Interner::new();
        for (source, label, rest) in [
            ("protocol A {} x", 14..15, "x"),
            ("protocol A {} protocol B {}", 14..22, "protocol B {}"),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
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
        let mut interner = Interner::new();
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
            interner = check_source(interner, source);
        }
    }

    #[test]
    fn test_every_cut_of_protocols_is_read_without_a_panic() {
        let mut interner = Interner::new();
        let source = "protocol Comparable<T: A with B> {\n  <(other: Self): Bool\n}\nprotocol P with C {}\nprotocol Q is R {}\nprotocol S<K, V> {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                interner = check_source(interner, cut);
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
        let mut interner = Interner::new();
        for (source, expected) in [
            ("protocol A {}", vec!["A"]),
            ("protocol A {}\nprotocol B {}", vec!["A", "B"]),
            ("protocol A {}\n\n\nprotocol B {}\n", vec!["A", "B"]),
            ("class A {}\nprotocol B {}\nclass C {}", vec!["B"]),
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            assert_eq!(names(source, &result), expected, "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for (source, message, label) in [
            ("unsafe protocol A {}", "unexpected 'Unsafe'", 0..6),
            ("foreign protocol A {}", "unexpected 'Foreign'", 0..7),
            ("view protocol A {}", "unexpected 'View'", 0..4),
            ("volatile protocol A {}", "unexpected 'Volatile'", 0..8),
        ] {
            let result = parser_tests::parse_with(interner, source);
            assert_eq!(parser_tests::messages(&result), [message], "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            assert_eq!(names(source, &result), ["A"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_protocol_error_does_not_swallow_the_next_class() {
        let mut interner = Interner::new();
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
            let result = parser_tests::parse_with(interner, source);
            assert_eq!(parser_tests::messages(&result)[0], first, "{source:?}");
            assert_eq!(kinds(&result), expected, "{source:?}");
            assert_eq!(parser_tests::class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for source in ["protocol", "protocol {}"] {
            let result = parser_tests::parse_with(interner, source);
            assert_eq!(
                parser_tests::messages(&result),
                ["expected protocol name"],
                "{source:?}"
            );
            assert!(protocols(&result).is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_module_with_protocols_is_read_without_a_panic() {
        let mut interner = Interner::new();
        let source =
            "#a\nprotocol A<T: B with C> {}\nclass D {}\nunsafe protocol E {\nprotocol F {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parser_tests::parse_with(interner, cut);
                parser_tests::module_texts(cut, &result);
                interner = result.interner;
            }
        }
    }
    // ---- Attributes ----

    fn attribute_names<'a>(source: &'a str, decl: &ProtocolDecl) -> Vec<&'a str> {
        decl.attributes
            .iter()
            .map(|(attribute, _)| &source[attribute.name.1.clone()])
            .collect()
    }

    fn attribute_spans(decl: &ProtocolDecl) -> Vec<Span> {
        decl.attributes
            .iter()
            .map(|(attribute, _)| attribute.span.clone())
            .collect()
    }

    /// The number of attributes of each protocol and class in the module.
    fn attribute_counts(result: &ParserResult) -> Vec<usize> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Protocol(decl) => Some(decl.attributes.len()),
                Stmt::Class(decl) => Some(decl.attributes.len()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_a_protocol_keeps_its_attributes() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("#a\nprotocol A {}", vec!["a"]),
            ("#a\n#b\nprotocol A {}", vec!["a", "b"]),
            ("#a\n#b = 1\nprotocol A {}", vec!["a", "b"]),
            ("#g(a, b = 1)\nprotocol A {}", vec!["g"]),
            (
                "#link = \"c\"\n#align = 64\nprotocol A {}",
                vec!["link", "align"],
            ),
            ("#a\n#a\nprotocol A {}", vec!["a", "a"]),
            ("#a\n\nprotocol A {}", vec!["a"]),
            ("#a protocol A {}", vec!["a"]),
            ("#a\nprotocol A<T> {}", vec!["a"]),
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            let found = protocols(&result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, found[0]), expected, "{source:?}");
            assert_eq!(names(source, &result), ["A"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_protocol_without_attributes_has_none() {
        let result = parser_tests::parse("protocol A {}");
        parser_tests::assert_clean(&result);
        assert!(protocols(&result)[0].attributes.is_empty());
    }

    #[test]
    fn test_protocol_attribute_spans_start_at_their_hash() {
        let mut interner = Interner::new();
        for (source, spans) in [
            ("#a\nprotocol A {}", vec![0..2]),
            ("#a\n#b = 1\nprotocol A {}", vec![0..2, 3..9]),
            ("#g(a, b = 1)\nprotocol A {}", vec![0..12]),
            ("// c\n#a\nprotocol A {}", vec![5..7]),
            ("#!rt\nprotocol A {}", vec![0..4]),
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            assert_eq!(attribute_spans(protocols(&result)[0]), spans, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_protocol_attribute_knows_whether_it_is_runtime() {
        let mut interner = Interner::new();
        for (source, is_runtime) in [("#a\nprotocol A {}", false), ("#!a\nprotocol A {}", true)] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            let decl = protocols(&result)[0];
            assert_eq!(decl.attributes[0].0.is_runtime, is_runtime, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_protocol_attribute_keeps_its_body() {
        let source = "#a\n#b = 1\n#g(x, y = true)\nprotocol A {}";
        let result = parser_tests::parse(source);
        parser_tests::assert_clean(&result);
        let decl = protocols(&result)[0];
        assert!(matches!(decl.attributes[0].0.body, AttributeBody::Flag));
        assert!(matches!(
            &decl.attributes[1].0.body,
            AttributeBody::Value((AttributeLiteral::Integer(1), _))
        ));
        let AttributeBody::Group(entries) = &decl.attributes[2].0.body else {
            panic!("expected a group, found {:?}", decl.attributes[2].0.body);
        };
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn test_an_attributed_protocol_starts_at_its_first_attribute() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("#a\nprotocol A {}", 0..16),
            ("#a\n#b\nprotocol A {}", 0..19),
            ("// c\n#a\nprotocol A {}", 5..21),
            ("#a protocol A {}", 0..16),
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            assert_eq!(result.module[0].1, span, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_attribute_spans_of_a_protocol_lie_inside_it_in_order() {
        let mut interner = Interner::new();
        for source in [
            "#a\n#b = 1\nprotocol A {}",
            "#g(a, b = 1)\nprotocol A<T> {}",
            "// c\n#!rt\n#a\nprotocol A {}",
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            let (stmt, span) = &result.module[0];
            let Stmt::Protocol(decl) = stmt else {
                panic!("{source:?}: expected a protocol");
            };
            let mut at = span.start;
            for attribute_span in attribute_spans(decl) {
                assert!(
                    attribute_span.start >= at && attribute_span.start < attribute_span.end,
                    "{source:?}: bad attribute {attribute_span:?}"
                );
                at = attribute_span.end;
            }
            assert!(at <= decl.name.1.start, "{source:?}");
            assert!(decl.name.1.end <= span.end, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_belong_to_the_next_declaration_only() {
        let mut interner = Interner::new();
        for (source, counts) in [
            ("#a\nprotocol A {}\nprotocol B {}", vec![1, 0]),
            ("protocol A {}\n#b\nprotocol B {}", vec![0, 1]),
            ("#a\nprotocol A {}\n#b\n#c\nprotocol B {}", vec![1, 2]),
            ("#a\nclass C {}\nprotocol B {}", vec![1, 0]),
            ("#a\nprotocol A {}\nclass C {}", vec![1, 0]),
        ] {
            let result = parser_tests::parse_with(interner, source);
            parser_tests::assert_clean(&result);
            assert_eq!(attribute_counts(&result), counts, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_modifier_does_not_take_the_attributes_of_a_protocol() {
        let source = "#a\nunsafe protocol A {}";
        let result = parser_tests::parse(source);
        assert_eq!(parser_tests::messages(&result), ["unexpected 'Unsafe'"]);
        assert_eq!(attribute_names(source, protocols(&result)[0]), ["a"]);
    }

    #[test]
    fn test_a_protocol_error_does_not_leak_attributes_to_the_next_protocol() {
        let mut interner = Interner::new();
        for (source, first, counts) in [
            (
                "#a\nprotocol {}\nprotocol B {}",
                "expected protocol name",
                vec![0],
            ),
            (
                "#a\nprotocol A\nprotocol B {}",
                "expected '{' after protocol name",
                vec![1, 0],
            ),
            (
                "#a\nprotocol A {\nprotocol B {}",
                "expected '}'",
                vec![1, 0],
            ),
        ] {
            let result = parser_tests::parse_with(interner, source);
            assert_eq!(parser_tests::messages(&result)[0], first, "{source:?}");
            assert_eq!(attribute_counts(&result), counts, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_protocol_without_a_name_after_attributes_is_reported() {
        let result = parser_tests::parse("#a\nprotocol");
        assert_eq!(parser_tests::messages(&result), ["expected protocol name"]);
        assert!(protocols(&result).is_empty());
    }

    #[test]
    fn test_protocol_decl_keeps_the_start_and_the_attributes_the_caller_gives() {
        let source = "protocol A {}";
        let mut parser = parser_for(source);
        let name = parser.interner.intern("a");
        let attribute = Attribute {
            name: (name, 1..2),
            body: AttributeBody::Flag,
            is_runtime: false,
            span: 0..2,
        };
        let given = vec![(attribute, 1..2)];
        let (stmt, span) = parser.protocol_decl(0, given.clone()).expect("a protocol");
        assert_eq!(span, 0..13);
        assert_eq!(protocol(&stmt).attributes, given);
    }

    // ---- Members ----
    //
    // A protocol has no fields. A field is rejected with a diagnostic that
    // points into it, and the protocol keeps no member for it. Methods are not
    // supported yet.

    /// Whether some diagnostic has a label that starts inside the first
    /// `needle` of `source`.
    fn reported_at(source: &str, diagnostics: &[Diagnostic], needle: &str) -> bool {
        let start = source
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} is not in {source:?}"));
        let end = start + needle.len();
        diagnostics.iter().any(|diagnostic| {
            diagnostic
                .labels
                .iter()
                .any(|label| label.span.start >= start && label.span.start < end)
        })
    }

    /// A protocol with fields reads as a protocol with no members, and each
    /// field has a diagnostic that points into it.
    fn assert_fields_rejected(interner: Interner, source: &str, fields: &[&str]) -> Interner {
        let (outcome, interner) = run_with(interner, source);
        let (stmt, span) = outcome
            .stmt
            .as_ref()
            .unwrap_or_else(|| panic!("{source:?}: no protocol was read"));
        assert!(
            protocol(stmt).members.is_empty(),
            "{source:?}: a field was kept"
        );
        assert_eq!(*span, 0..source.len(), "{source:?}");
        assert_eq!(outcome.rest, "", "{source:?}");
        for field in fields {
            assert!(
                reported_at(source, &outcome.diagnostics, field),
                "{source:?}: nothing reports {field:?}: {:?}",
                outcome.diagnostics
            );
        }
        interner
    }

    /// Like `run`, but fails the test when the parser does not return. A
    /// thread that never returns keeps running until the test process exits.
    fn run_bounded(source: &str) -> Outcome {
        run_bounded_with(Interner::new(), source).0
    }

    /// Like `run_bounded`, with an interner the caller supplies and gets back.
    fn run_bounded_with(interner: Interner, source: &str) -> (Outcome, Interner) {
        let (sender, receiver) = mpsc::channel();
        let owned = source.to_string();
        thread::spawn(move || {
            let _ = sender.send(run_with(interner, &owned));
        });
        receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{source:?}: the parser did not finish"))
    }

    /// Parses a module in a worker thread, with the same limit.
    fn parse_bounded(source: &str) -> ParserResult {
        parse_bounded_with(Interner::new(), source)
    }

    /// Like `parse_bounded`, with an interner the caller supplies.
    fn parse_bounded_with(interner: Interner, source: &str) -> ParserResult {
        let (sender, receiver) = mpsc::channel();
        let owned = source.to_string();
        thread::spawn(move || {
            let _ = sender.send(parser_tests::parse_with(interner, &owned));
        });
        receiver
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{source:?}: the parser did not finish"))
    }

    #[test]
    fn test_a_protocol_rejects_a_field() {
        let mut interner = Interner::new();
        for (source, field) in [
            ("protocol A {\n  var _x: Num\n}", "var _x: Num"),
            ("protocol A {\n  let _id: U32\n}", "let _id: U32"),
            ("protocol A {\n  var _x: Num = 4.5\n}", "var _x: Num = 4.5"),
            (
                "protocol A {\n  let _x: List<Num> = other\n}",
                "let _x: List<Num> = other",
            ),
            ("protocol A {\n  var _x\n}", "var _x"),
            ("protocol A {\n  var _y = 1\n}", "var _y = 1"),
            ("protocol A {\n  var data: Num\n}", "var data: Num"),
            ("protocol A { var _x: Num }", "var _x: Num"),
            ("protocol A {\n  // c\n  var _x: Num // d\n}", "var _x: Num"),
            ("protocol A<T> {\n  var _x: T\n}", "var _x: T"),
            ("protocol A<T: Comparable> {\n  var _x: T\n}", "var _x: T"),
        ] {
            interner = assert_fields_rejected(interner, source, &[field]);
        }
    }

    #[test]
    fn test_a_protocol_rejects_a_field_with_modifiers() {
        let mut interner = Interner::new();
        for (source, field) in [
            (
                "protocol A {\n  static var _x: Num\n}",
                "static var _x: Num",
            ),
            (
                "protocol A {\n  static let _x: Num\n}",
                "static let _x: Num",
            ),
            (
                "protocol A {\n  volatile var _x: Num\n}",
                "volatile var _x: Num",
            ),
            (
                "protocol A {\n  static volatile var __x: Num\n}",
                "static volatile var __x: Num",
            ),
            (
                "protocol A {\n  static static var _x: Num\n}",
                "static static var _x: Num",
            ),
            (
                "protocol A {\n  volatile volatile var _x: Num\n}",
                "volatile volatile var _x: Num",
            ),
        ] {
            interner = assert_fields_rejected(interner, source, &[field]);
        }
    }

    #[test]
    fn test_a_protocol_rejects_every_one_of_its_fields() {
        let mut interner = Interner::new();
        for (source, fields) in [
            (
                "protocol A {\n  var _x: Num\n  let _y: Num\n}",
                vec!["var _x: Num", "let _y: Num"],
            ),
            (
                "protocol A {\n  var _x: Num  var _y: Num\n}",
                vec!["var _x: Num", "var _y: Num"],
            ),
            (
                "protocol A {\n  var _x: Num; var _y: Num\n}",
                vec!["var _x: Num", "var _y: Num"],
            ),
            (
                "protocol A {\n  var _a: Num\n  let _b: Str\n  var _c: Bool = 1\n}",
                vec!["var _a: Num", "let _b: Str", "var _c: Bool = 1"],
            ),
            (
                "protocol A<K, V> {\n  var _k: K\n  var _v: V\n}",
                vec!["var _k: K", "var _v: V"],
            ),
        ] {
            interner = assert_fields_rejected(interner, source, &fields);
        }
    }

    #[test]
    fn test_a_protocol_rejects_a_field_that_is_not_complete() {
        let mut interner = Interner::new();
        for (source, field) in [
            ("protocol A {\n  var\n}", "var"),
            ("protocol A {\n  let\n}", "let"),
            ("protocol A {\n  var 1: Num\n}", "var 1: Num"),
            ("protocol A {\n  var _x: Num =\n}", "var _x: Num ="),
            ("protocol A {\n  var _x:\n}", "var _x:"),
        ] {
            interner = assert_fields_rejected(interner, source, &[field]);
        }
    }

    #[test]
    fn test_a_protocol_keeps_its_type_arguments_when_it_rejects_its_fields() {
        let source = "protocol A<K, V> {\n  var _k: K\n  var _v: V\n}";
        let outcome = run(source);
        let (stmt, _) = outcome.stmt.as_ref().expect("a protocol");
        assert_eq!(arg_spans(protocol(stmt)), vec![11..12, 14..15]);
        assert!(protocol(stmt).members.is_empty());
    }

    #[test]
    fn test_a_token_after_the_brace_of_a_protocol_with_fields_is_left_unread() {
        let source = "protocol A {\n  var _x: Num\n} x";
        let outcome = run(source);
        assert!(messages(&outcome).contains(&"expected newline after statement"));
        assert!(reported_at(source, &outcome.diagnostics, "var _x: Num"));
        assert_eq!(outcome.rest, "x");
        let (stmt, _) = outcome.stmt.as_ref().expect("a protocol");
        assert!(protocol(stmt).members.is_empty());
    }

    #[test]
    fn test_an_unclosed_protocol_rejects_its_fields_and_reports_the_missing_brace() {
        let source = "protocol A {\n  var _x: Num\n  var _y: Num\n";
        let outcome = run(source);
        assert!(messages(&outcome).contains(&"expected '}'"));
        assert!(reported_at(source, &outcome.diagnostics, "var _x: Num"));
        assert!(reported_at(source, &outcome.diagnostics, "var _y: Num"));
        let (stmt, _) = outcome.stmt.as_ref().expect("a protocol");
        assert!(protocol(stmt).members.is_empty());
    }

    #[test]
    fn test_an_attribute_on_a_rejected_field_does_not_stay_on_the_protocol() {
        let source = "#a\nprotocol A {\n  var _x: Num\n  #b\n  var _y: Num\n}";
        let result = parser_tests::parse(source);
        let decls = protocols(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(attribute_names(source, decls[0]), ["a"]);
        assert!(decls[0].members.is_empty());
        assert!(reported_at(source, &result.diagnostics, "var _x: Num"));
        assert!(reported_at(source, &result.diagnostics, "var _y: Num"));
    }

    #[test]
    fn test_each_protocol_rejects_its_own_fields() {
        let source =
            "protocol A {\n  var _a: Num\n}\nprotocol B {\n  let _b: Str\n  var _c: Num\n}";
        let result = parser_tests::parse(source);
        assert_eq!(kinds(&result), ["protocol", "protocol"]);
        assert!(
            protocols(&result)
                .iter()
                .all(|decl| decl.members.is_empty())
        );
        for field in ["var _a: Num", "let _b: Str", "var _c: Num"] {
            assert!(
                reported_at(source, &result.diagnostics, field),
                "nothing reports {field:?}"
            );
        }
    }

    #[test]
    fn test_a_class_keeps_its_fields_next_to_a_protocol_that_rejects_them() {
        let mut interner = Interner::new();
        let counts = |result: &ParserResult| -> Vec<usize> {
            result
                .module
                .iter()
                .map(|(stmt, _)| match stmt {
                    Stmt::Class(decl) => decl.members.len(),
                    Stmt::Protocol(decl) => decl.members.len(),
                    _ => 0,
                })
                .collect()
        };

        let source = "protocol A {\n  var _a: Num\n}\nclass B {\n  var _b: Num\n}";
        let result = parser_tests::parse_with(interner, source);
        assert_eq!(kinds(&result), ["protocol", "class"]);
        assert_eq!(counts(&result), vec![0, 1]);
        let class_at = source.find("class").unwrap();
        assert!(
            result
                .diagnostics
                .iter()
                .flat_map(|diagnostic| &diagnostic.labels)
                .all(|label| label.span.start < class_at),
            "{:?}",
            result.diagnostics
        );
        interner = result.interner;

        let source = "class A {\n  var _a: Num\n}\nprotocol B {\n  var _b: Num\n}";
        let result = parser_tests::parse_with(interner, source);
        assert_eq!(kinds(&result), ["class", "protocol"]);
        assert_eq!(counts(&result), vec![1, 0]);
        let protocol_at = source.find("protocol").unwrap();
        assert!(
            result
                .diagnostics
                .iter()
                .flat_map(|diagnostic| &diagnostic.labels)
                .all(|label| label.span.start >= protocol_at),
            "{:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_a_token_that_is_not_a_field_in_a_protocol_body_does_not_hang_the_parser() {
        let mut interner = Interner::new();
        for source in [
            "protocol A {\n  foo(): Num\n}",
            "protocol A {\n  <(other: Self): Bool\n}",
            "protocol A {\n  x\n}",
            "protocol A {\n  1\n}",
            "protocol A {\n  static x\n}",
            "protocol A {\n  volatile\n}",
            "protocol A {\n  static\n}",
        ] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            let stmt = outcome.stmt.as_ref().expect(source);
            check_stmt(source, stmt);
            assert!(!outcome.diagnostics.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_a_field_after_a_token_that_is_not_a_field_is_rejected_too() {
        let source = "protocol A {\n  var _a: Num\n  stray\n  var _b: Num\n}";
        let outcome = run_bounded(source);
        let (stmt, _) = outcome.stmt.as_ref().expect("a protocol");
        assert!(protocol(stmt).members.is_empty());
        for part in ["var _a: Num", "stray", "var _b: Num"] {
            assert!(
                reported_at(source, &outcome.diagnostics, part),
                "nothing reports {part:?}: {:?}",
                outcome.diagnostics
            );
        }
        assert_eq!(outcome.rest, "");
    }

    #[test]
    fn test_every_cut_of_a_protocol_with_fields_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "#a\nprotocol A<T> {\n  #b\n  static var __n: Num = 1\n  volatile let _x: ?Num\n  var _y: List<T>  var _z\n  var\n}\nprotocol B {\n  let _w: Num = 2;\n}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_bounded_with(interner, cut);
                parser_tests::module_texts(cut, &result);
                for (stmt, span) in &result.module {
                    if let Stmt::Protocol(decl) = stmt {
                        for (_, member) in &decl.members {
                            assert!(
                                member.start >= span.start && member.end <= span.end,
                                "{cut:?}: member {member:?} is outside {span:?}"
                            );
                        }
                    }
                }
                interner = result.interner;
            }
        }
    }

    // ---- Methods ----

    /// What each member of a protocol is: a field or the shape of its method.
    fn member_shapes(decl: &ProtocolDecl) -> Vec<&'static str> {
        decl.members
            .iter()
            .map(|(member, _)| match member {
                Member::Field { .. } => "field",
                Member::Method(method) => match method.signature.0 {
                    MethodSig::Named { .. } => "named",
                    MethodSig::Getter(_) => "getter",
                    MethodSig::Setter { .. } => "setter",
                    MethodSig::Construct { .. } => "construct",
                    MethodSig::Subscript(_) => "subscript",
                    MethodSig::SubscriptSetter { .. } => "subscript setter",
                    MethodSig::Operator { .. } => "operator",
                    _ => "other",
                },
            })
            .collect()
    }

    #[test]
    fn test_a_protocol_reads_its_methods() {
        let source = "protocol A {\n  f() {}\n  g { 1 }\n  h=(v: Num) {}\n  k<T>(a: T) {}\n}";
        let (stmt, span) = clean(source);
        assert_eq!(span, 0..source.len());
        let decl = protocol(&stmt);
        assert_eq!(member_shapes(decl), ["named", "getter", "setter", "named"]);
        let texts: Vec<_> = decl
            .members
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect();
        assert_eq!(
            texts,
            ["f() {}", "g { 1 }", "h=(v: Num) {}", "k<T>(a: T) {}"]
        );
    }

    #[test]
    fn test_a_protocol_method_keeps_its_modifiers() {
        let source = "protocol A {\n  mut f() {}\n  take g { 1 }\n  h() {}\n}";
        let (stmt, _) = clean(source);
        let flags: Vec<_> = protocol(&stmt)
            .members
            .iter()
            .map(|(member, _)| match member {
                Member::Method(method) => (method.mutable, method.take, method.is_foreign),
                Member::Field { .. } => panic!("expected a method"),
            })
            .collect();
        assert_eq!(
            flags,
            [
                (true, false, false),
                (false, true, false),
                (false, false, false)
            ]
        );
    }

    #[test]
    fn test_a_protocol_and_a_class_keep_their_own_methods() {
        let source = "protocol A {\n  f() {}\n}\nclass B {\n  g() {}\n  h { 1 }\n}";
        let result = parse_bounded(source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let counts: Vec<_> = result
            .module
            .iter()
            .map(|(stmt, _)| match stmt {
                Stmt::Protocol(decl) => decl.members.len(),
                Stmt::Class(decl) => decl.members.len(),
                _ => 0,
            })
            .collect();
        assert_eq!(counts, [1, 2]);
    }

    // ---- mut and take on getters and setters ----

    /// Reads `member` as the only member of a protocol. The protocol must read
    /// without a diagnostic, and the member must have the given shape and
    /// flags and span all of `member`.
    fn read_accessor(
        interner: Interner,
        member: &str,
        shape: &str,
        mutable: bool,
        take: bool,
    ) -> Interner {
        let source = format!("protocol A {{\n  {member}\n}}");
        let ((stmt, _), interner) = clean_with(interner, &source);
        let decl = protocol(&stmt);
        assert_eq!(member_shapes(decl), [shape], "{member:?}");
        let (node, span) = &decl.members[0];
        let Member::Method(method) = node else {
            panic!("{member:?}: expected a method");
        };
        assert_eq!(method.mutable, mutable, "{member:?}");
        assert_eq!(method.take, take, "{member:?}");
        assert!(!method.is_static && !method.is_foreign, "{member:?}");
        assert_eq!(&source[span.clone()], member);
        interner
    }

    /// Reads a protocol holding `member`, which carries two modifiers that
    /// conflict or repeat. The parser must report them once, with a label over
    /// both, and keep the method.
    fn read_conflicting_modifiers(
        interner: Interner,
        member: &str,
        shape: &str,
        message: &str,
        label: &str,
    ) -> Interner {
        let source = format!("protocol A {{\n  {member}\n}}");
        let result = parse_bounded_with(interner, &source);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, [message], "{member:?}");
        assert_eq!(
            &source[result.diagnostics[0].labels[0].span.clone()],
            label,
            "{member:?}"
        );
        let decls: Vec<_> = result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Protocol(decl) => Some(decl),
                _ => None,
            })
            .collect();
        assert_eq!(decls.len(), 1, "{member:?}");
        assert_eq!(member_shapes(decls[0]), [shape], "{member:?}");
        result.interner
    }

    #[test]
    fn test_a_protocol_reads_a_mut_getter() {
        let mut interner = Interner::new();
        interner = read_accessor(interner, "mut name { 1 }", "getter", true, false);
        read_accessor(interner, "mut name {\n    1\n  }", "getter", true, false);
    }

    #[test]
    fn test_a_protocol_reads_a_take_getter() {
        let mut interner = Interner::new();
        interner = read_accessor(interner, "take name { 1 }", "getter", false, true);
        read_accessor(interner, "take name {\n    1\n  }", "getter", false, true);
    }

    #[test]
    fn test_a_protocol_reads_a_mut_setter() {
        let mut interner = Interner::new();
        interner = read_accessor(interner, "mut name=(v: Num) {}", "setter", true, false);
        interner = read_accessor(interner, "mut name = (v: Num) {}", "setter", true, false);
        read_accessor(
            interner,
            "mut name=(v: Num) {\n    v\n  }",
            "setter",
            true,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_take_setter() {
        let mut interner = Interner::new();
        interner = read_accessor(interner, "take name=(v: Num) {}", "setter", false, true);
        interner = read_accessor(interner, "take name = (v: Num) {}", "setter", false, true);
        read_accessor(
            interner,
            "take name=(v: Num) {\n    v\n  }",
            "setter",
            false,
            true,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_modifier_on_the_line_before_an_accessor() {
        let mut interner = Interner::new();
        interner = read_accessor(interner, "mut\n  name { 1 }", "getter", true, false);
        interner = read_accessor(interner, "take\n  name { 1 }", "getter", false, true);
        interner = read_accessor(interner, "mut\n  name=(v: Num) {}", "setter", true, false);
        read_accessor(interner, "take\n  name=(v: Num) {}", "setter", false, true);
    }

    #[test]
    fn test_a_protocol_getter_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        interner = read_conflicting_modifiers(
            interner,
            "mut take name { 1 }",
            "getter",
            "unexpected 'mut'",
            "mut take",
        );
        read_conflicting_modifiers(
            interner,
            "take mut name { 1 }",
            "getter",
            "unexpected 'take'",
            "take mut",
        );
    }

    #[test]
    fn test_a_protocol_setter_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        interner = read_conflicting_modifiers(
            interner,
            "mut take name=(v: Num) {}",
            "setter",
            "unexpected 'mut'",
            "mut take",
        );
        read_conflicting_modifiers(
            interner,
            "take mut name=(v: Num) {}",
            "setter",
            "unexpected 'take'",
            "take mut",
        );
    }

    #[test]
    fn test_a_repeated_modifier_on_a_protocol_getter_is_reported_once() {
        let mut interner = Interner::new();
        interner = read_conflicting_modifiers(
            interner,
            "mut mut name { 1 }",
            "getter",
            "unexpected 'mut'",
            "mut mut",
        );
        read_conflicting_modifiers(
            interner,
            "take take name { 1 }",
            "getter",
            "unexpected 'take'",
            "take take",
        );
    }

    #[test]
    fn test_a_repeated_modifier_on_a_protocol_setter_is_reported_once() {
        let mut interner = Interner::new();
        interner = read_conflicting_modifiers(
            interner,
            "mut mut name=(v: Num) {}",
            "setter",
            "unexpected 'mut'",
            "mut mut",
        );
        read_conflicting_modifiers(
            interner,
            "take take name=(v: Num) {}",
            "setter",
            "unexpected 'take'",
            "take take",
        );
    }

    #[test]
    fn test_a_protocol_getter_and_setter_with_the_same_name_keep_their_own_modifiers() {
        let source = "protocol A {\n  mut name { 1 }\n  take name=(v: Num) {}\n}";
        let (stmt, _) = clean(source);
        let decl = protocol(&stmt);
        assert_eq!(member_shapes(decl), ["getter", "setter"]);
        let flags: Vec<_> = decl
            .members
            .iter()
            .map(|(member, _)| match member {
                Member::Method(method) => (method.mutable, method.take),
                Member::Field { .. } => panic!("expected a method"),
            })
            .collect();
        assert_eq!(flags, [(true, false), (false, true)]);
    }

    // ---- Subscripts ----

    #[test]
    fn test_a_protocol_reads_a_subscript_with_a_default_body() {
        read_accessor(
            Interner::new(),
            "[i: Num]: T { 1 }",
            "subscript",
            false,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_subscript_setter_with_a_default_body() {
        read_accessor(
            Interner::new(),
            "[i: Num]=(v: T) {}",
            "subscript setter",
            false,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_mut_subscript_setter() {
        read_accessor(
            Interner::new(),
            "mut [i: Num]=(v: T) {}",
            "subscript setter",
            true,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_take_subscript() {
        read_accessor(
            Interner::new(),
            "take [i: Num]: T { 1 }",
            "subscript",
            false,
            true,
        );
    }

    #[test]
    fn test_a_protocol_keeps_its_subscripts_next_to_its_other_members() {
        let source =
            "protocol A {\n  f() {}\n  [i: Num]: T { 1 }\n  [i: Num]=(v: T) {}\n  g { 2 }\n}";
        let ((stmt, _), _) = clean_with(Interner::new(), source);
        let decl = protocol(&stmt);
        assert_eq!(
            member_shapes(decl),
            ["named", "subscript", "subscript setter", "getter"]
        );
        let texts: Vec<_> = decl
            .members
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect();
        assert_eq!(
            texts,
            [
                "f() {}",
                "[i: Num]: T { 1 }",
                "[i: Num]=(v: T) {}",
                "g { 2 }"
            ]
        );
    }

    // ---- Operators ----

    #[test]
    fn test_a_protocol_reads_a_binary_operator_with_a_default_body() {
        read_accessor(
            Interner::new(),
            "+(o: Num): Num { 1 }",
            "operator",
            false,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_unary_operator_with_a_default_body() {
        read_accessor(Interner::new(), "-: T { 1 }", "operator", false, false);
    }

    #[test]
    fn test_a_protocol_reads_a_mut_operator() {
        read_accessor(
            Interner::new(),
            "mut +(o: Num) { 1 }",
            "operator",
            true,
            false,
        );
    }

    #[test]
    fn test_a_protocol_reads_a_take_unary_operator() {
        read_accessor(Interner::new(), "take !{ 1 }", "operator", false, true);
    }

    #[test]
    fn test_a_protocol_keeps_its_operators_next_to_its_other_members() {
        let source = "protocol A {\n  f() {}\n  +(o: Num) { 1 }\n  -{ 2 }\n  g { 3 }\n}";
        let ((stmt, _), _) = clean_with(Interner::new(), source);
        let decl = protocol(&stmt);
        assert_eq!(
            member_shapes(decl),
            ["named", "operator", "operator", "getter"]
        );
        let texts: Vec<_> = decl
            .members
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect();
        assert_eq!(texts, ["f() {}", "+(o: Num) { 1 }", "-{ 2 }", "g { 3 }"]);
    }

    // ---- deinit ----

    #[test]
    fn test_a_protocol_rejects_a_deinit() {
        let mut interner = Interner::new();
        for source in [
            "protocol A {\n  deinit {}\n}",
            "protocol A {\n  deinit { 1 }\n}",
        ] {
            let result = parse_bounded_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert!(
                result
                    .module
                    .iter()
                    .any(|(stmt, _)| matches!(stmt, Stmt::Protocol(_))),
                "{source:?}"
            );
            interner = result.interner;
        }
    }
}
