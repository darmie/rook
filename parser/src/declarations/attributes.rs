use crate::ast::{AttributeBody, AttributeLiteral, Expr};
use crate::{Parser, ast::Attribute, lexer::Token};
use rook_common::{Span, Spanned};
use rook_diagnostics::Diagnostic;

impl Parser {
    pub(crate) fn parse_attributes(&mut self) -> Vec<Spanned<Attribute>> {
        self.skip_new_lines();
        if !(self.check(&Token::Hash) || self.check(&Token::HashBang)) {
            return Vec::new();
        }
        let mut attributes = Vec::new();

        while self.match_token(&Token::HashBang) || self.match_token(&Token::Hash) {
            // Check if # is followed by a !, so `#!` marks a runtime attribute
            let is_runtime = self.previous().token == Token::HashBang;
            let start = self.previous().span.start;
            if let Some(attribute) = self.parse_single_attribute(start, is_runtime) {
                attributes.push(attribute);
                self.skip_new_lines();
            }
        }

        attributes
    }

    fn parse_attribute_literal(&mut self) -> Option<Spanned<AttributeLiteral>> {
        // extract value
        fn extract_value(parser: &mut Parser) -> Option<Spanned<AttributeLiteral>> {
            match parser.peek() {
                Some(Token::Ident) => {
                    parser.match_token(&Token::Ident);
                    let attr_value_name = parser.previous().text.clone();
                    let attr_value_sym = parser.interner.intern(&attr_value_name);

                    Some((
                        AttributeLiteral::Ident(attr_value_sym),
                        parser.previous().span.clone(),
                    ))
                }
                Some(Token::Number) => {
                    parser.match_token(&Token::Number);
                    let num = parser.previous().text.clone();
                    let num_value = parser.parse_num(&num);
                    if let Some(val) = num_value {
                        match val.0 {
                            Expr::Num(v) => {
                                Some((AttributeLiteral::Num(v), parser.previous().span.clone()))
                            }
                            Expr::Integer(v) => {
                                Some((AttributeLiteral::Integer(v), parser.previous().span.clone()))
                            }
                            _ => None,
                        }
                    } else {
                        let span = parser.prev_span();
                        parser.diagnostics.push(
                            Diagnostic::error("Invalid number value").with_label(span, "here"),
                        );
                        None
                    }
                }
                Some(Token::StringLit) => {
                    parser.match_token(&Token::StringLit);
                    let attr_value = parser.previous().text.clone();
                    Some((
                        AttributeLiteral::Str(attr_value),
                        parser.previous().span.clone(),
                    ))
                }
                Some(Token::True) | Some(Token::False) => {
                    if parser.match_token(&Token::True) {
                        Some((AttributeLiteral::Bool(true), parser.previous().span.clone()))
                    } else {
                        parser.match_token(&Token::False);
                        Some((
                            AttributeLiteral::Bool(false),
                            parser.previous().span.clone(),
                        ))
                    }
                }
                Some(Token::LeftBracket) => {
                    parser.match_token(&Token::LeftBracket);
                    let start = parser.previous().span.start;
                    parser.skip_new_lines();

                    let mut literals = vec![];

                    if let Some(first_item) = extract_value(parser) {
                        literals.push(first_item)
                    }

                    while parser.match_token(&Token::Comma) {
                        parser.skip_new_lines();
                        if let Some(item) = extract_value(parser) {
                            literals.push(item)
                        }
                    }

                    parser.expect(&Token::RightBracket, "Expected ']' to close list literal");
                    let end = parser.prev_span().end;
                    Some((AttributeLiteral::List(literals), start..end))
                }
                Some(_) => {
                    let span = parser.cur_span();
                    parser.diagnostics.push(
                            Diagnostic::error("Invalid value type for attribute")
                                .with_label(span, "here")
                                .with_note("Attribute values can only be one of: String, Num, Float, Bool, List or an identity"),
                        );
                    None
                }
                _ => {
                    let span = parser.cur_span();
                    parser.diagnostics.push(
                            Diagnostic::error("Expected value")
                                .with_label(span, "here")
                                .with_note("Attribute values can only be one of: String, Num, Float, Bool, List or an identity"),
                        );
                    None
                }
            }
        }

        // if we encounter `=`, then it's a `#key = value` kind of attribute.
        if self.match_token(&Token::Eq) {
            self.skip_new_lines();
            extract_value(self)
        } else {
            Some((AttributeLiteral::Null, self.cur_span()))
        }
    }

    fn parse_attribute_body(&mut self, span: Span) -> Spanned<AttributeBody> {
        if self.check(&Token::Eq)
            && let Some(value) = self.parse_attribute_literal()
        {
            (AttributeBody::Value(value.clone()), value.1)
        }
        // `#group(with, multiple = true, keys = "value")`
        else if self.match_token(&Token::LeftParen) {
            let mut group = vec![];
            let start = span.start;
            self.skip_new_lines();
            if self.check(&Token::Ident) {
                self.match_token(&Token::Ident);

                let attr_name = self.previous().text.clone();
                let attr_name_sym = self.interner.intern(&attr_name);
                let attr_key_span = self.previous().span.clone();

                if let Some(body) = self.parse_attribute_literal() {
                    group.push(((attr_name_sym, attr_key_span), body));
                }

                while self.match_token(&Token::Comma) {
                    self.skip_new_lines();
                    self.expect(&Token::Ident, "expected attribute name or key in group");

                    let attr_name = self.previous().text.clone();
                    let attr_name_sym = self.interner.intern(&attr_name);
                    let attr_key_span = self.previous().span.clone();

                    if let Some(body) = self.parse_attribute_literal() {
                        group.push(((attr_name_sym, attr_key_span), body));
                    }
                }
            }

            self.expect(&Token::RightParen, "Expected ')' to close attribute group");
            let end = self.prev_span().end;
            (AttributeBody::Group(group), start..end)
        } else {
            (AttributeBody::Flag, span)
        }
    }

    fn parse_single_attribute(
        &mut self,
        start: usize,
        is_runtime: bool,
    ) -> Option<Spanned<Attribute>> {
        self.skip_new_lines();

        if !self.check(&Token::Ident) {
            let span = self.cur_span();
            self.diagnostics.push(
                Diagnostic::error("expected attribute name or key after `#`")
                    .with_label(span, "here"),
            );
            return None;
        }
        self.advance();

        let attr_name = self.previous().text.clone();
        let attr_name_sym = self.interner.intern(&attr_name);
        let attr_key_span = self.previous().span.clone();

        self.skip_new_lines();

        let (attribute_body, span) = self.parse_attribute_body(attr_key_span.clone());

        Some((
            Attribute {
                name: (attr_name_sym, attr_key_span),
                body: attribute_body,
                is_runtime,
                span: start..span.end,
            },
            span,
        ))
    }
}

#[cfg(test)]
mod attributes_test {
    use crate::ast::{Attribute, AttributeBody, AttributeLiteral, Stmt};
    use crate::lexer::{Token, lex};
    use crate::{Parser, ParserResult};
    use rook_common::interner::Interner;
    use rook_common::{Span, Spanned, SymbolId};
    use rook_diagnostics::Diagnostic;

    // ---- Helpers ----

    struct Parsed {
        attributes: Vec<Spanned<Attribute>>,
        diagnostics: Vec<Diagnostic>,
        parser: Parser,
    }

    /// Runs `parse_attributes` on the tokens of `source` and keeps the parser,
    /// so a test can see where the cursor stopped.
    fn parse_attrs(source: &str) -> Parsed {
        parse_attrs_with(Interner::new(), source)
    }

    /// Like `parse_attrs`, with an interner the caller supplies.
    fn parse_attrs_with(interner: Interner, source: &str) -> Parsed {
        let mut parser = Parser::new(interner);
        let (tokens, docs, diagnostics) = lex(source);
        parser.tokens = tokens;
        parser.docs = docs;
        parser.diagnostics = diagnostics;
        let attributes = parser.parse_attributes();
        let diagnostics = std::mem::take(&mut parser.diagnostics);
        Parsed {
            attributes,
            diagnostics,
            parser,
        }
    }

    fn parse_all(source: &str) -> ParserResult {
        parse_all_with(Interner::new(), source)
    }

    /// Like `parse_all`, with an interner the caller supplies.
    fn parse_all_with(interner: Interner, source: &str) -> ParserResult {
        Parser::new(interner).parse(source)
    }

    /// Parses `source` and expects no diagnostics and exactly one attribute.
    fn single(source: &str) -> Attribute {
        single_with(Interner::new(), source).0
    }

    /// Like `single`, with an interner the caller supplies and gets back.
    fn single_with(interner: Interner, source: &str) -> (Attribute, Interner) {
        let parsed = parse_attrs_with(interner, source);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors for {source:?}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(
            parsed.attributes.len(),
            1,
            "attributes for {source:?}: {:?}",
            parsed.attributes
        );
        let (attribute, _) = parsed.attributes.into_iter().next().unwrap();
        (attribute, parsed.parser.interner)
    }

    fn text<'a>(source: &'a str, span: &Span) -> &'a str {
        &source[span.clone()]
    }

    fn name_of<'a>(source: &'a str, attribute: &Attribute) -> &'a str {
        text(source, &attribute.name.1)
    }

    fn value_of(attribute: &Attribute) -> &Spanned<AttributeLiteral> {
        match &attribute.body {
            AttributeBody::Value(value) => value,
            other => panic!("expected a value attribute, found {other:?}"),
        }
    }

    fn group_of(attribute: &Attribute) -> &[(Spanned<SymbolId>, Spanned<AttributeLiteral>)] {
        match &attribute.body {
            AttributeBody::Group(entries) => entries,
            other => panic!("expected a group attribute, found {other:?}"),
        }
    }

    fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
        diagnostics.iter().map(|d| d.message.as_str()).collect()
    }

    fn next_token(parsed: &Parsed) -> Option<&Token> {
        parsed.parser.peek()
    }

    fn class_attributes(result: &ParserResult) -> Vec<&Vec<Spanned<Attribute>>> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Class(decl) => Some(&decl.attributes),
                _ => None,
            })
            .collect()
    }

    fn class_count(result: &ParserResult) -> usize {
        class_attributes(result).len()
    }

    const NAME_ERROR: &str = "expected attribute name or key after `#`";
    const BAD_VALUE: &str = "Invalid value type for attribute";
    const NO_VALUE: &str = "Expected value";

    // ---- Flag attributes: `#name` ----

    #[test]
    fn test_flag_attribute() {
        let source = "#entry";
        let parsed = parse_attrs(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.attributes.len(), 1);
        let (attribute, _) = &parsed.attributes[0];
        assert_eq!(attribute.body, AttributeBody::Flag);
        assert_eq!(name_of(source, attribute), "entry");
        assert_eq!(attribute.name.1, 1..6);
        assert_eq!(attribute.span, 0..6);
        assert!(parsed.parser.is_at_end());
    }

    #[test]
    fn test_flag_names_from_the_language_reference() {
        let mut interner = Interner::new();
        for name in [
            "link",
            "export",
            "packed",
            "align",
            "global_allocator",
            "panic_handler",
            "entry",
            "no_runtime",
            "abort_on_panic",
            "unsafe_sendable",
        ] {
            let source = format!("#{name}");
            let (attribute, next) = single_with(interner, &source);
            interner = next;
            assert_eq!(attribute.body, AttributeBody::Flag, "{name}");
            assert_eq!(name_of(&source, &attribute), name);
        }
    }

    #[test]
    fn test_flag_name_shapes() {
        let mut interner = Interner::new();
        for name in ["a", "A", "a1", "a_b", "snake_case_2", "CamelCase", "x__y"] {
            let source = format!("#{name}");
            let (attribute, next) = single_with(interner, &source);
            interner = next;
            assert_eq!(attribute.body, AttributeBody::Flag, "{name}");
            assert_eq!(name_of(&source, &attribute), name);
        }
    }

    #[test]
    fn test_flag_name_that_starts_with_a_keyword_is_an_identifier() {
        let mut interner = Interner::new();
        for name in [
            "classy",
            "isolated",
            "trueblue",
            "nullable",
            "format",
            "important",
            "variable",
            "assert",
            "Class",
            "True",
        ] {
            let source = format!("#{name}");
            let (attribute, next) = single_with(interner, &source);
            interner = next;
            assert_eq!(attribute.body, AttributeBody::Flag, "{name}");
            assert_eq!(name_of(&source, &attribute), name);
        }
    }

    #[test]
    fn test_flag_followed_by_a_declaration_on_the_next_line() {
        let mut interner = Interner::new();
        for gap in [
            "\n",
            "\n\n\n",
            " \n",
            "   // note\n",
            " /* note */\n",
            "\n\n // note\n\n",
        ] {
            let source = format!("#flag{gap}class A {{}}");
            let parsed = parse_attrs_with(interner, &source);
            assert!(parsed.diagnostics.is_empty(), "{source:?}");
            assert_eq!(parsed.attributes.len(), 1, "{source:?}");
            // the span ends with the name, never with the newline
            assert_eq!(parsed.attributes[0].0.span, 0..5, "{source:?}");
            assert_eq!(next_token(&parsed), Some(&Token::Class), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_flag_followed_by_a_declaration_on_the_same_line() {
        let mut interner = Interner::new();
        for gap in [" ", "   ", " /* note */ "] {
            let source = format!("#flag{gap}class A {{}}");
            let parsed = parse_attrs_with(interner, &source);
            assert!(parsed.diagnostics.is_empty(), "{source:?}");
            assert_eq!(parsed.attributes.len(), 1, "{source:?}");
            assert_eq!(parsed.attributes[0].0.span, 0..5, "{source:?}");
            assert_eq!(next_token(&parsed), Some(&Token::Class), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_flag_followed_by_a_line_comment_at_end_of_input() {
        let parsed = parse_attrs("#flag // note");
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 0..5);
        assert!(parsed.parser.is_at_end());
    }

    #[test]
    fn test_whitespace_between_the_hash_and_the_name() {
        let source = "#   flag";
        let attribute = single(source);
        assert_eq!(attribute.body, AttributeBody::Flag);
        assert_eq!(name_of(source, &attribute), "flag");
        assert_eq!(attribute.span, 0..8);
    }

    #[test]
    fn test_two_flags_on_separate_lines() {
        let source = "#a\n#b\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2);
        assert_eq!(name_of(source, &parsed.attributes[0].0), "a");
        assert_eq!(name_of(source, &parsed.attributes[1].0), "b");
        assert_eq!(parsed.attributes[0].0.span, 0..2);
        assert_eq!(parsed.attributes[1].0.span, 3..5);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_two_flags_on_one_line() {
        let source = "#a #b class A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2);
        assert_eq!(parsed.attributes[0].0.span, 0..2);
        assert_eq!(parsed.attributes[1].0.span, 3..5);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_flags_with_blank_lines_between_them() {
        let source = "#a\n\n\n#b\n\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    // ---- Value attributes: `#key = value` ----

    #[test]
    fn test_value_identifier() {
        let source = "#platform = macOS";
        let attribute = single(source);
        assert_eq!(name_of(source, &attribute), "platform");
        let (literal, span) = value_of(&attribute);
        assert!(matches!(literal, AttributeLiteral::Ident(_)), "{literal:?}");
        assert_eq!(text(source, span), "macOS");
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_value_string() {
        let source = "#link = \"c\"";
        let attribute = single(source);
        let (literal, span) = value_of(&attribute);
        assert_eq!(*literal, AttributeLiteral::Str("c".to_string()));
        assert_eq!(text(source, span), "\"c\"");
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_value_empty_string() {
        let attribute = single("#k = \"\"");
        assert_eq!(value_of(&attribute).0, AttributeLiteral::Str(String::new()));
    }

    #[test]
    fn test_value_string_with_an_escape() {
        let attribute = single(r#"#k = "a\nb""#);
        assert_eq!(
            value_of(&attribute).0,
            AttributeLiteral::Str("a\nb".to_string())
        );
    }

    #[test]
    fn test_value_string_holding_attribute_punctuation_stays_one_value() {
        let source = "#k = \"#x = (1), y\"\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(
            value_of(&parsed.attributes[0].0).0,
            AttributeLiteral::Str("#x = (1), y".to_string())
        );
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_value_bool() {
        let mut interner = Interner::new();
        let source = "#hidden = true";
        let (attribute, next) = single_with(interner, source);
        interner = next;
        let (literal, span) = value_of(&attribute);
        assert_eq!(*literal, AttributeLiteral::Bool(true));
        assert_eq!(text(source, span), "true");

        let (attribute, _) = single_with(interner, "#hidden = false");
        assert_eq!(value_of(&attribute).0, AttributeLiteral::Bool(false));
    }

    #[test]
    fn test_value_number_forms_are_numbers() {
        let mut interner = Interner::new();
        for (number, is_integer) in [
            ("0", true),
            ("7", true),
            ("42", true),
            ("1.5", false),
            ("0.25", false),
            ("1e3", false),
            ("2.5E-2", false),
            ("0x1F", true),
            ("0Xff", true),
        ] {
            let source = format!("#align = {number}");
            let (attribute, next) = single_with(interner, &source);
            interner = next;
            let (literal, span) = value_of(&attribute);
            if is_integer {
                assert!(matches!(literal, AttributeLiteral::Integer(_)), "{number}");
            } else {
                assert!(matches!(literal, AttributeLiteral::Num(_)), "{number}");
            }
            assert_eq!(text(&source, span), number);
            assert_eq!(attribute.span, 0..source.len());
        }
    }

    #[test]
    fn test_value_number_is_converted() {
        let mut interner = Interner::new();
        for (number, expected) in [
            ("64", AttributeLiteral::Integer(64)),
            ("1.5", AttributeLiteral::Num(1.5)),
            ("0x1F", AttributeLiteral::Integer(31)),
            ("1e3", AttributeLiteral::Num(1000.0)),
        ] {
            let (attribute, next) = single_with(interner, &format!("#align = {number}"));
            interner = next;
            assert_eq!(value_of(&attribute).0, expected, "{number}");
        }
    }

    #[test]
    fn test_value_identifier_that_starts_like_a_keyword() {
        let mut interner = Interner::new();
        for name in ["trueish", "falsey", "nullable", "True", "False", "Class"] {
            let source = format!("#k = {name}");
            let (attribute, next) = single_with(interner, &source);
            interner = next;
            let (literal, span) = value_of(&attribute);
            assert!(matches!(literal, AttributeLiteral::Ident(_)), "{name}");
            assert_eq!(text(&source, span), name);
        }
    }

    #[test]
    fn test_value_without_spaces_around_the_equals_sign() {
        let source = "#k=1";
        let attribute = single(source);
        assert_eq!(attribute.name.1, 1..2);
        assert_eq!(value_of(&attribute).1, 3..4);
        assert_eq!(attribute.span, 0..4);
    }

    #[test]
    fn test_value_on_the_next_line_after_the_equals_sign() {
        let source = "#k =\n\n  5\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        let (attribute, _) = &parsed.attributes[0];
        assert_eq!(text(source, &value_of(attribute).1), "5");
        assert_eq!(attribute.span, 0..source.find('5').unwrap() + 1);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_value_followed_by_a_declaration() {
        let mut interner = Interner::new();
        for gap in ["\n", "\n\n", " ", " // note\n"] {
            let source = format!("#k = 1{gap}class A {{}}");
            let parsed = parse_attrs_with(interner, &source);
            assert!(parsed.diagnostics.is_empty(), "{source:?}");
            assert_eq!(parsed.attributes.len(), 1, "{source:?}");
            assert_eq!(parsed.attributes[0].0.span, 0..6, "{source:?}");
            assert_eq!(next_token(&parsed), Some(&Token::Class), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_value_leaves_a_second_value_alone() {
        let parsed = parse_attrs("#k = 1 2");
        assert_eq!(parsed.attributes.len(), 1);
        assert!(matches!(
            value_of(&parsed.attributes[0].0).0,
            AttributeLiteral::Integer(_)
        ));
        assert_eq!(parsed.attributes[0].0.span, 0..6);
        assert_eq!(next_token(&parsed), Some(&Token::Number));
    }

    #[test]
    fn test_value_with_non_ascii_text() {
        let source = "#k = \"héllo\"";
        let attribute = single(source);
        assert_eq!(
            value_of(&attribute).0,
            AttributeLiteral::Str("héllo".to_string())
        );
        assert_eq!(text(source, &value_of(&attribute).1), "\"héllo\"");
        assert_eq!(attribute.span, 0..source.len());
    }

    // ---- List values: `#key = [a, "b", 1]` ----

    const UNCLOSED_LIST: &str = "Expected ']' to close list literal";

    fn list_of(literal: &AttributeLiteral) -> &[Spanned<AttributeLiteral>] {
        match literal {
            AttributeLiteral::List(items) => items,
            other => panic!("expected a list, found {other:?}"),
        }
    }

    fn texts<'a>(source: &'a str, items: &[Spanned<AttributeLiteral>]) -> Vec<&'a str> {
        items.iter().map(|(_, span)| text(source, span)).collect()
    }

    #[test]
    fn test_list_of_identifiers() {
        let source = "#key = [a, b, c]";
        let attribute = single(source);
        assert_eq!(name_of(source, &attribute), "key");
        let (literal, span) = value_of(&attribute);
        let items = list_of(literal);
        assert_eq!(items.len(), 3);
        assert!(
            items
                .iter()
                .all(|(item, _)| matches!(item, AttributeLiteral::Ident(_)))
        );
        assert_eq!(texts(source, items), ["a", "b", "c"]);
        assert_eq!(text(source, span), "[a, b, c]");
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_list_of_strings() {
        let source = "#k = [\"a\", \"b\"]";
        let attribute = single(source);
        let items = list_of(&value_of(&attribute).0);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, AttributeLiteral::Str("a".to_string()));
        assert_eq!(items[1].0, AttributeLiteral::Str("b".to_string()));
        assert_eq!(texts(source, items), ["\"a\"", "\"b\""]);
    }

    #[test]
    fn test_list_of_numbers() {
        let attribute = single("#k = [1, 2.5, 0x10]");
        let items = list_of(&value_of(&attribute).0);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].0, AttributeLiteral::Integer(1));
        assert_eq!(items[1].0, AttributeLiteral::Num(2.5));
        assert_eq!(items[2].0, AttributeLiteral::Integer(16));
    }

    #[test]
    fn test_list_of_bools() {
        let attribute = single("#k = [true, false, true]");
        let items = list_of(&value_of(&attribute).0);
        let bools: Vec<&AttributeLiteral> = items.iter().map(|(item, _)| item).collect();
        assert_eq!(
            bools,
            [
                &AttributeLiteral::Bool(true),
                &AttributeLiteral::Bool(false),
                &AttributeLiteral::Bool(true)
            ]
        );
    }

    #[test]
    fn test_list_with_mixed_kinds() {
        let source = "#arr = [a, \"b\", 1]";
        let attribute = single(source);
        let items = list_of(&value_of(&attribute).0);
        assert_eq!(items.len(), 3);
        assert!(matches!(items[0].0, AttributeLiteral::Ident(_)));
        assert_eq!(items[1].0, AttributeLiteral::Str("b".to_string()));
        assert_eq!(items[2].0, AttributeLiteral::Integer(1));
        assert_eq!(texts(source, items), ["a", "\"b\"", "1"]);
    }

    #[test]
    fn test_list_with_one_element() {
        let source = "#k = [a]";
        let attribute = single(source);
        let (literal, span) = value_of(&attribute);
        assert_eq!(list_of(literal).len(), 1);
        assert_eq!(text(source, span), "[a]");
    }

    #[test]
    fn test_list_without_spaces() {
        let source = "#k=[1,2]";
        let attribute = single(source);
        assert_eq!(attribute.name.1, 1..2);
        let (literal, span) = value_of(&attribute);
        assert_eq!(*span, 3..8);
        let items = list_of(literal);
        assert_eq!(items[0].1, 4..5);
        assert_eq!(items[1].1, 6..7);
        assert_eq!(attribute.span, 0..8);
    }

    #[test]
    fn test_list_with_newlines_after_the_bracket_and_commas() {
        let source = "#k = [\n  a,\n  b,\n  c]\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.attributes.len(), 1);
        let items = list_of(&value_of(&parsed.attributes[0].0).0);
        assert_eq!(texts(source, items), ["a", "b", "c"]);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_list_with_comments_between_elements() {
        let mut interner = Interner::new();
        for source in ["#k = [a, /* note */ b]", "#k = [a, // note\n b]"] {
            let (attribute, next) = single_with(interner, source);
            interner = next;
            assert_eq!(list_of(&value_of(&attribute).0).len(), 2, "{source:?}");
        }
    }

    #[test]
    fn test_list_nested() {
        let source = "#k = [[1, 2], [3]]";
        let attribute = single(source);
        let (literal, span) = value_of(&attribute);
        let outer = list_of(literal);
        assert_eq!(outer.len(), 2);
        assert_eq!(texts(source, outer), ["[1, 2]", "[3]"]);
        assert_eq!(text(source, span), "[[1, 2], [3]]");
        assert_eq!(texts(source, list_of(&outer[0].0)), ["1", "2"]);
        assert_eq!(texts(source, list_of(&outer[1].0)), ["3"]);
    }

    #[test]
    fn test_list_nested_deeply() {
        let source = format!("#k = {}a{}", "[".repeat(200), "]".repeat(200));
        let attribute = single(&source);
        let mut literal = &value_of(&attribute).0;
        for depth in 0..200 {
            let items = list_of(literal);
            assert_eq!(items.len(), 1, "depth {depth}");
            literal = &items[0].0;
        }
        assert!(matches!(literal, AttributeLiteral::Ident(_)));
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_list_of_strings_holding_brackets_and_commas() {
        let attribute = single("#k = [\"]\", \",\", \"[\"]");
        let items = list_of(&value_of(&attribute).0);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].0, AttributeLiteral::Str("]".to_string()));
        assert_eq!(items[1].0, AttributeLiteral::Str(",".to_string()));
        assert_eq!(items[2].0, AttributeLiteral::Str("[".to_string()));
    }

    #[test]
    fn test_list_followed_by_a_declaration() {
        let source = "#k = [a, b]\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 0..11);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_list_followed_by_another_attribute() {
        let source = "#a = [1]\n#b = [2]\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2);
        for (attribute, _) in &parsed.attributes {
            assert_eq!(list_of(&value_of(attribute).0).len(), 1);
        }
        assert_eq!(parsed.attributes[1].0.span, 9..17);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_list_on_the_same_line_as_its_declaration() {
        let parsed = parse_attrs("#a = [1] class A {}");
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_list_leaves_a_second_value_alone() {
        let parsed = parse_attrs("#k = [a] 2");
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 0..8);
        assert_eq!(next_token(&parsed), Some(&Token::Number));
    }

    #[test]
    fn test_list_in_group_entries() {
        let source = "#g(tags = [a, b], n = 1)";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 2);
        assert_eq!(text(source, &entries[0].0.1), "tags");
        assert_eq!(texts(source, list_of(&entries[0].1.0)), ["a", "b"]);
        assert_eq!(text(source, &entries[0].1.1), "[a, b]");
        assert_eq!(text(source, &entries[1].0.1), "n");
        assert!(matches!(entries[1].1.0, AttributeLiteral::Integer(_)));
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_list_nested_in_a_group_entry() {
        let source = "#g(m = [[1], [2, 3]], flag)";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 2);
        let outer = list_of(&entries[0].1.0);
        assert_eq!(texts(source, outer), ["[1]", "[2, 3]"]);
        assert_eq!(text(source, &entries[1].0.1), "flag");
        assert_eq!(entries[1].1.0, AttributeLiteral::Null);
    }

    #[test]
    fn test_list_in_a_runtime_attribute() {
        let source = "#!k = [a, b]";
        let attribute = single(source);
        assert!(attribute.is_runtime);
        assert_eq!(list_of(&value_of(&attribute).0).len(), 2);
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_list_needs_an_equals_sign() {
        let parsed = parse_attrs("#k [a]");
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.body, AttributeBody::Flag);
        assert_eq!(next_token(&parsed), Some(&Token::LeftBracket));
    }

    #[test]
    fn test_list_without_a_closing_bracket_at_end_of_input() {
        let parsed = parse_attrs("#k = [a, b");
        assert_eq!(messages(&parsed.diagnostics)[0], UNCLOSED_LIST);
        assert_eq!(parsed.diagnostics[0].labels[0].span, 10..10);
    }

    #[test]
    fn test_list_without_a_closing_bracket() {
        let mut interner = Interner::new();
        for source in [
            "#k = [",
            "#k = [a",
            "#k = [a,",
            "#k = [\n",
            "#k = [[a]",
            "#k = [a, b\nclass A {}",
        ] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_list_elements_need_commas() {
        let mut interner = Interner::new();
        for source in [
            "#k = [a b]",
            "#k = [1 2]",
            "#k = [\"a\" \"b\"]",
            "#k = [[1] [2]]",
        ] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_list_elements_cannot_be_missing() {
        let mut interner = Interner::new();
        for source in ["#k = [, a]", "#k = [a,, b]", "#k = [,]"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_list_with_invalid_elements() {
        let mut interner = Interner::new();
        for value in ["(", ")", "{", "class", "#", "+", "=", "\"a%(b)c\""] {
            for source in [format!("#k = [{value}]"), format!("#k = [a, {value}]")] {
                let parsed = parse_attrs_with(interner, &source);
                assert_eq!(messages(&parsed.diagnostics)[0], BAD_VALUE, "{source:?}");
                interner = parsed.parser.interner;
            }
        }
    }

    #[test]
    fn test_list_declaration_after_a_broken_list_is_still_parsed() {
        let mut interner = Interner::new();
        for source in [
            "#k = [a, b\nclass A {}",
            "#k = [\nclass A {}",
            "#k = [a b]\nclass A {}",
            "#k = [a,\nclass A {}",
        ] {
            let result = parse_all_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_count(&result), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_list_empty_and_trailing_comma_never_panic() {
        let mut interner = Interner::new();
        for source in ["#k = []", "#k = [a,]", "#k = [[]]", "#k = [[], []]"] {
            interner = check_source(interner, source);
        }
    }

    #[test]
    fn test_list_parsing_never_panics_on_token_soup() {
        check_all_sources(
            &[
                "#", "k", "=", "[", "]", ",", "a", "1", "\"s\"", "\n", "(", ")", "class",
            ],
            5,
        );
    }

    const RICH_LIST_SOURCE: &str =
        "#k = [a, \"b]\", 1, [2, [true]]]\n#!m(tags = [x, y], n = 0x1F)\nclass A {}\n";

    #[test]
    fn test_list_every_prefix_of_a_source_parses_without_panic() {
        let mut interner = Interner::new();
        for end in 0..=RICH_LIST_SOURCE.len() {
            if let Some(prefix) = RICH_LIST_SOURCE.get(..end) {
                interner = check_source(interner, prefix);
            }
        }
    }

    #[test]
    fn test_list_every_suffix_of_a_source_parses_without_panic() {
        let mut interner = Interner::new();
        for start in 0..=RICH_LIST_SOURCE.len() {
            if let Some(suffix) = RICH_LIST_SOURCE.get(start..) {
                interner = check_source(interner, suffix);
            }
        }
    }

    #[test]
    fn test_list_rich_source_parses_cleanly() {
        let parsed = parse_attrs(RICH_LIST_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.attributes.len(), 2);

        let items = list_of(&value_of(&parsed.attributes[0].0).0);
        assert_eq!(items.len(), 4);
        assert_eq!(items[1].0, AttributeLiteral::Str("b]".to_string()));
        let nested = list_of(&items[3].0);
        assert_eq!(nested.len(), 2);
        assert_eq!(list_of(&nested[1].0).len(), 1);

        assert!(parsed.attributes[1].0.is_runtime);
        assert_eq!(group_of(&parsed.attributes[1].0).len(), 2);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    // ---- Group attributes: `#name(key = value, flag)` ----

    #[test]
    fn test_group_with_key_value_pairs() {
        let source = "#doc(brief = \"sum\", example = 1)";
        let attribute = single(source);
        assert_eq!(name_of(source, &attribute), "doc");
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 2);

        assert_eq!(text(source, &entries[0].0.1), "brief");
        assert_eq!(entries[0].1.0, AttributeLiteral::Str("sum".to_string()));
        assert_eq!(text(source, &entries[0].1.1), "\"sum\"");

        assert_eq!(text(source, &entries[1].0.1), "example");
        assert!(matches!(entries[1].1.0, AttributeLiteral::Integer(_)));
        assert_eq!(text(source, &entries[1].1.1), "1");
    }

    #[test]
    fn test_group_span_includes_the_closing_parenthesis() {
        let source = "#doc(a = 1)";
        let attribute = single(source);
        assert_eq!(attribute.span, 0..source.len());
        assert_eq!(attribute.name.1, 1..4);

        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 1);
        assert_eq!(text(source, &entries[0].0.1), "a");
        assert!(matches!(entries[0].1.0, AttributeLiteral::Integer(_)));
        assert_eq!(text(source, &entries[0].1.1), "1");
    }

    #[test]
    fn test_group_value_kinds() {
        let source = "#g(s = \"x\", n = 1, t = true, f = false, i = id)";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].1.0, AttributeLiteral::Str("x".to_string()));
        assert!(matches!(entries[1].1.0, AttributeLiteral::Integer(_)));
        assert_eq!(entries[2].1.0, AttributeLiteral::Bool(true));
        assert_eq!(entries[3].1.0, AttributeLiteral::Bool(false));
        assert!(matches!(entries[4].1.0, AttributeLiteral::Ident(_)));
        let keys: Vec<&str> = entries.iter().map(|e| text(source, &e.0.1)).collect();
        assert_eq!(keys, ["s", "n", "t", "f", "i"]);
    }

    #[test]
    fn test_group_bare_keys_have_a_null_value() {
        let source = "#group(flag, multiple = true, keys = \"value\")";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 3);
        assert_eq!(text(source, &entries[0].0.1), "flag");
        assert_eq!(entries[0].1.0, AttributeLiteral::Null);
        assert_eq!(entries[1].1.0, AttributeLiteral::Bool(true));
        assert_eq!(entries[2].1.0, AttributeLiteral::Str("value".to_string()));
    }

    #[test]
    fn test_group_of_only_bare_keys() {
        let source = "#g(a, b, c)";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.1.0 == AttributeLiteral::Null));
        let keys: Vec<&str> = entries.iter().map(|e| text(source, &e.0.1)).collect();
        assert_eq!(keys, ["a", "b", "c"]);
    }

    #[test]
    fn test_group_with_one_entry() {
        let mut interner = Interner::new();
        let (attribute, next) = single_with(interner, "#g(a = 1)");
        interner = next;
        assert_eq!(group_of(&attribute).len(), 1);
        let (attribute, _) = single_with(interner, "#g(a)");
        assert_eq!(group_of(&attribute).len(), 1);
    }

    #[test]
    fn test_empty_group() {
        let mut interner = Interner::new();
        for source in ["#g()", "#g( )", "#g(\n)"] {
            let (attribute, next) = single_with(interner, source);
            interner = next;
            assert!(group_of(&attribute).is_empty(), "{source:?}");
            assert_eq!(attribute.span, 0..source.len(), "{source:?}");
        }
    }

    #[test]
    fn test_group_with_a_newline_after_the_open_parenthesis_and_commas() {
        let source = "#g(\n  a = 1,\n  b = 2,\n  c)\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(group_of(&parsed.attributes[0].0).len(), 3);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_group_value_on_the_next_line_after_the_equals_sign() {
        let attribute = single("#g(a =\n 1, b = 2)");
        assert_eq!(group_of(&attribute).len(), 2);
    }

    #[test]
    fn test_group_strings_holding_punctuation_stay_values() {
        let source = "#g(a = \")\", b = \",\", c = \"(\")";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].1.0, AttributeLiteral::Str(")".to_string()));
        assert_eq!(entries[1].1.0, AttributeLiteral::Str(",".to_string()));
        assert_eq!(entries[2].1.0, AttributeLiteral::Str("(".to_string()));
    }

    #[test]
    fn test_group_keeps_duplicate_keys_in_order() {
        let source = "#g(a = 1, a = 2)";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0.1, 3..4);
        assert_eq!(entries[1].0.1, 10..11);
    }

    #[test]
    fn test_group_followed_by_a_declaration() {
        let source = "#g(a)\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 0..5);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_group_followed_by_another_attribute() {
        let source = "#g(a = 1)\n#b\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2);
        assert!(matches!(
            parsed.attributes[0].0.body,
            AttributeBody::Group(_)
        ));
        assert_eq!(parsed.attributes[1].0.body, AttributeBody::Flag);
        assert_eq!(parsed.attributes[1].0.span, 10..12);
    }

    #[test]
    fn test_group_with_a_non_ascii_string() {
        let source = "#g(a = \"é\", b = \"日本\")";
        let attribute = single(source);
        let entries = group_of(&attribute);
        assert_eq!(entries[0].1.0, AttributeLiteral::Str("é".to_string()));
        assert_eq!(entries[1].1.0, AttributeLiteral::Str("日本".to_string()));
        assert_eq!(attribute.span, 0..source.len());
    }

    // ---- Runtime attributes: `#!name` ----

    #[test]
    fn test_runtime_flag() {
        let source = "#!entry";
        let attribute = single(source);
        assert_eq!(attribute.body, AttributeBody::Flag);
        assert!(attribute.is_runtime);
        assert_eq!(name_of(source, &attribute), "entry");
        assert_eq!(attribute.name.1, 2..7);
        // the full span starts at the `#!`
        assert_eq!(attribute.span, 0..7);
    }

    #[test]
    fn test_runtime_attribute_is_not_a_plain_one() {
        let (attribute, interner) = single_with(Interner::new(), "#entry");
        assert!(!attribute.is_runtime);
        let (attribute, interner) = single_with(interner, "#!entry");
        assert!(attribute.is_runtime);
        let (attribute, _) = single_with(interner, "#!  entry");
        assert!(attribute.is_runtime);
    }

    #[test]
    fn test_runtime_value_and_group() {
        let mut interner = Interner::new();
        let source = "#!threads = 4";
        let (attribute, next) = single_with(interner, source);
        interner = next;
        assert!(attribute.is_runtime);
        assert!(matches!(
            value_of(&attribute).0,
            AttributeLiteral::Integer(_)
        ));
        assert_eq!(attribute.span, 0..source.len());

        let source = "#!limits(depth = 8, strict)";
        let (attribute, _) = single_with(interner, source);
        assert!(attribute.is_runtime);
        assert_eq!(group_of(&attribute).len(), 2);
        assert_eq!(attribute.span, 0..source.len());
    }

    #[test]
    fn test_runtime_and_plain_attributes_can_be_mixed() {
        let source = "#a\n#!b = 1\n#c(x)\n#!d\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        let runtime: Vec<bool> = parsed.attributes.iter().map(|a| a.0.is_runtime).collect();
        assert_eq!(runtime, [false, true, false, true]);
        let names: Vec<&str> = parsed
            .attributes
            .iter()
            .map(|a| name_of(source, &a.0))
            .collect();
        assert_eq!(names, ["a", "b", "c", "d"]);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_runtime_flag_followed_by_a_declaration() {
        let source = "#!flag\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 0..6);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_space_between_the_hash_and_the_bang_is_not_a_runtime_attribute() {
        let parsed = parse_attrs("# !flag");
        assert_eq!(messages(&parsed.diagnostics)[0], NAME_ERROR);
        assert_eq!(parsed.diagnostics[0].labels[0].span, 2..3);
        assert_eq!(next_token(&parsed), Some(&Token::Bang));
    }

    #[test]
    fn test_runtime_hash_without_a_name() {
        let mut interner = Interner::new();
        let parsed = parse_attrs_with(interner, "#!");
        assert!(!parsed.diagnostics.is_empty());
        assert_eq!(parsed.diagnostics[0].labels[0].span, 2..2);
        assert!(parsed.parser.is_at_end());
        interner = parsed.parser.interner;

        for source in ["#!1", "#!\"s\"", "#!(", "#!=", "#!!x"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_runtime_hash_followed_by_a_keyword_keeps_the_keyword() {
        let parsed = parse_attrs("#!class A {}");
        assert!(!parsed.diagnostics.is_empty());
        assert_eq!(parsed.diagnostics[0].labels[0].span, 2..7);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    // ---- Name errors ----

    #[test]
    fn test_hash_at_end_of_input() {
        let parsed = parse_attrs("#");
        assert_eq!(messages(&parsed.diagnostics), [NAME_ERROR]);
        assert_eq!(parsed.diagnostics[0].labels[0].span, 1..1);
        assert!(parsed.parser.is_at_end());
    }

    #[test]
    fn test_hash_followed_by_a_non_identifier() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("#1", 1..2),
            ("#\"s\"", 1..4),
            ("#(", 1..2),
            ("#=", 1..2),
            ("#,", 1..2),
            ("#{", 1..2),
            ("#_field", 1..7),
            ("#__static", 1..9),
        ] {
            let parsed = parse_attrs_with(interner, source);
            assert_eq!(messages(&parsed.diagnostics)[0], NAME_ERROR, "{source:?}");
            assert_eq!(parsed.diagnostics[0].labels[0].span, label, "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_hash_followed_by_a_keyword_keeps_the_keyword() {
        let mut interner = Interner::new();
        for keyword in [
            "class", "is", "true", "false", "null", "func", "foreign", "var",
        ] {
            let source = format!("#{keyword}");
            let parsed = parse_attrs_with(interner, &source);
            assert_eq!(messages(&parsed.diagnostics)[0], NAME_ERROR, "{keyword}");
            assert_eq!(
                parsed.diagnostics[0].labels[0].span,
                1..source.len(),
                "{keyword}"
            );
            assert!(!parsed.parser.is_at_end(), "{keyword} was consumed");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_hash_followed_by_a_declaration_keeps_the_declaration() {
        let parsed = parse_attrs("# class A {}");
        assert_eq!(messages(&parsed.diagnostics)[0], NAME_ERROR);
        assert_eq!(next_token(&parsed), Some(&Token::Class));

        let result = parse_all_with(parsed.parser.interner, "# class A {}");
        assert_eq!(class_count(&result), 1);
    }

    // ---- Value errors ----

    #[test]
    fn test_missing_value_at_end_of_input() {
        let mut interner = Interner::new();
        for source in ["#key =", "#key = ", "#key =\n", "#key =\n\n  \n"] {
            let parsed = parse_attrs_with(interner, source);
            assert_eq!(messages(&parsed.diagnostics)[0], NO_VALUE, "{source:?}");
            assert!(parsed.parser.is_at_end(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_invalid_value_types() {
        let mut interner = Interner::new();
        for value in [
            "(",
            ")",
            "{",
            "}",
            "class",
            "super",
            "this",
            "func",
            "+",
            ",",
            "#",
            "#!",
            "=",
            "!",
            "\"a%(b)c\"",
        ] {
            let source = format!("#k = {value}");
            let parsed = parse_attrs_with(interner, &source);
            assert_eq!(messages(&parsed.diagnostics)[0], BAD_VALUE, "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_invalid_value_on_the_next_line() {
        let parsed = parse_attrs("#k =\nclass A {}");
        assert_eq!(messages(&parsed.diagnostics)[0], BAD_VALUE);
    }

    #[test]
    fn test_declaration_after_an_attribute_with_a_bad_value_is_still_parsed() {
        let mut interner = Interner::new();
        for source in ["#k =\nclass A {}", "#k = class A {}", "#k = ( class A {}"] {
            let result = parse_all_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_count(&result), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_missing_value_in_a_group() {
        let mut interner = Interner::new();
        let parsed = parse_attrs_with(interner, "#g(a =");
        assert_eq!(messages(&parsed.diagnostics)[0], NO_VALUE);
        interner = parsed.parser.interner;

        for source in ["#g(a =)", "#g(a = ,)", "#g(a = ,b)", "#g(a = =)"] {
            let parsed = parse_attrs_with(interner, source);
            assert_eq!(messages(&parsed.diagnostics)[0], BAD_VALUE, "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_invalid_value_types_in_a_group() {
        let mut interner = Interner::new();
        for value in ["(", "{", "class", "#", "\"a%(b)c\""] {
            let source = format!("#g(a = {value})");
            let parsed = parse_attrs_with(interner, &source);
            assert_eq!(messages(&parsed.diagnostics)[0], BAD_VALUE, "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    // ---- Group errors ----

    #[test]
    fn test_group_without_a_closing_parenthesis() {
        let mut interner = Interner::new();
        for source in [
            "#g(",
            "#g(a",
            "#g(a = 1",
            "#g(a = 1,",
            "#g(a, b",
            "#g(\n",
            "#g(a = 1\nclass A {}",
        ] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_group_entries_need_a_comma_between_them() {
        let mut interner = Interner::new();
        for source in ["#g(a b)", "#g(a = 1 b = 2)", "#g(a = 1 b)", "#g(a b = 1)"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_group_entry_without_a_key() {
        let mut interner = Interner::new();
        for source in ["#g(= 1)", "#g(, a)", "#g(,)", "#g(a,, b)", "#g(a = 1, = 2)"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_group_key_must_be_an_identifier() {
        let mut interner = Interner::new();
        for source in ["#g(1 = 2)", "#g(\"a\" = 2)", "#g(class = 2)", "#g(true)"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(!parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_group_close_parenthesis_without_an_open_one() {
        let parsed = parse_attrs("#g)");
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(next_token(&parsed), Some(&Token::RightParen));
    }

    #[test]
    fn test_declaration_after_a_broken_group_is_still_parsed() {
        let mut interner = Interner::new();
        for source in [
            "#g(a b)\nclass A {}",
            "#g(= 1)\nclass A {}",
            "#g(a = 1\nclass A {}",
        ] {
            let result = parse_all_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_count(&result), 1, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Attributes on declarations ----

    #[test]
    fn test_no_attributes() {
        let mut interner = Interner::new();
        let parsed = parse_attrs_with(interner, "class A {}");
        assert!(parsed.attributes.is_empty());
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.parser.curr_pos, 0);
        interner = parsed.parser.interner;

        for source in ["", "   ", "// note", "var x"] {
            let parsed = parse_attrs_with(interner, source);
            assert!(parsed.attributes.is_empty(), "{source:?}");
            assert!(parsed.diagnostics.is_empty(), "{source:?}");
            interner = parsed.parser.interner;
        }
    }

    #[test]
    fn test_leading_newlines_are_skipped_without_attributes() {
        let parsed = parse_attrs("\n\n\nclass A {}");
        assert!(parsed.attributes.is_empty());
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_leading_newlines_before_an_attribute() {
        let parsed = parse_attrs("\n\n#a\nclass A {}");
        assert_eq!(parsed.attributes.len(), 1);
        assert_eq!(parsed.attributes[0].0.span, 2..4);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_attributes_stop_at_the_first_other_token() {
        let parsed = parse_attrs("#a\n#b = 1\nvar x");
        assert_eq!(parsed.attributes.len(), 2);
        assert_eq!(next_token(&parsed), Some(&Token::Var));
    }

    #[test]
    fn test_attributes_keep_source_order_across_kinds() {
        let source = "#flag\n#key = \"v\"\n#group(a, b = 1)\n#!rt\n#last = true\nclass A {}";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());
        let names: Vec<&str> = parsed
            .attributes
            .iter()
            .map(|a| name_of(source, &a.0))
            .collect();
        assert_eq!(names, ["flag", "key", "group", "rt", "last"]);
        assert_eq!(parsed.attributes[0].0.body, AttributeBody::Flag);
        assert!(matches!(
            parsed.attributes[1].0.body,
            AttributeBody::Value(_)
        ));
        assert!(matches!(
            parsed.attributes[2].0.body,
            AttributeBody::Group(_)
        ));
        let starts: Vec<usize> = parsed.attributes.iter().map(|a| a.0.span.start).collect();
        assert!(starts.windows(2).all(|w| w[0] < w[1]), "{starts:?}");
    }

    #[test]
    fn test_attributes_attach_to_the_following_class() {
        let source = "#a\n#b = 1\nclass A {}";
        let result = parse_all(source);
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        let attributes = class_attributes(&result);
        assert_eq!(attributes.len(), 1);
        assert_eq!(attributes[0].len(), 2);
        assert_eq!(name_of(source, &attributes[0][0].0), "a");
        assert_eq!(name_of(source, &attributes[0][1].0), "b");
    }

    #[test]
    fn test_attribute_and_class_on_the_same_line() {
        let source = "#a class A {}";
        let result = parse_all(source);
        assert!(result.diagnostics.is_empty());
        assert_eq!(class_attributes(&result)[0].len(), 1);
    }

    #[test]
    fn test_attributes_on_a_foreign_class() {
        let result = parse_all("#packed\n#align = 64\nforeign class A {}");
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        let Stmt::Class(decl) = &result.module[0].0 else {
            panic!("expected a class");
        };
        assert!(decl.is_foreign);
        assert_eq!(decl.attributes.len(), 2);
    }

    #[test]
    fn test_class_without_attributes_has_none() {
        let result = parse_all("class A {}");
        assert!(class_attributes(&result)[0].is_empty());
    }

    #[test]
    fn test_each_class_gets_only_its_own_attributes() {
        let source = "#a\nclass A {}\n#b\n#c\nclass B {}\nclass C {}";
        let result = parse_all(source);
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        let attributes = class_attributes(&result);
        assert_eq!(attributes.len(), 3);
        assert_eq!(attributes[0].len(), 1);
        assert_eq!(attributes[1].len(), 2);
        assert_eq!(attributes[2].len(), 0);
        assert_eq!(name_of(source, &attributes[1][0].0), "b");
        assert_eq!(name_of(source, &attributes[1][1].0), "c");
    }

    #[test]
    fn test_class_span_covers_its_attributes() {
        let source = "#a\nclass A {}";
        let result = parse_all(source);
        assert_eq!(result.module[0].1, 0..source.len());
    }

    #[test]
    fn test_class_attribute_spans_are_inside_the_class_span() {
        let source = "\n#a = 1\n#!b\n#c(x)\nclass A {}";
        let result = parse_all(source);
        assert!(result.diagnostics.is_empty());
        let class_span = &result.module[0].1;
        for (attribute, _) in class_attributes(&result)[0] {
            assert!(class_span.start <= attribute.span.start);
            assert!(attribute.span.end <= class_span.end);
        }
    }

    #[test]
    fn test_attributes_without_a_declaration_do_not_panic() {
        let mut interner = Interner::new();
        for (source, limit) in [
            ("#a", 1),
            ("#a\n", 1),
            ("#a = 1\n\n", 1),
            ("#g(a)\n#!b", 1),
            ("#a\n5\nclass A {}", 2),
        ] {
            let result = parse_all_with(interner, source);
            assert!(
                result.module.len() <= limit,
                "{source:?}: {} statements",
                result.module.len()
            );
            interner = result.interner;
        }
    }

    // ---- Robustness ----

    #[test]
    fn test_many_attributes() {
        let source = format!("{}class A {{}}", "#a\n".repeat(2000));
        let parsed = parse_attrs(&source);
        assert!(parsed.diagnostics.is_empty());
        assert_eq!(parsed.attributes.len(), 2000);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    #[test]
    fn test_group_with_many_entries() {
        let entries: Vec<String> = (0..2000).map(|i| format!("k{i} = {i}")).collect();
        let source = format!("#g({})\nclass A {{}}", entries.join(", "));
        let (attribute, interner) =
            single_with(Interner::new(), &source[..source.find('\n').unwrap()]);
        assert_eq!(group_of(&attribute).len(), 2000);

        let parsed = parse_attrs_with(interner, &source);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    fn assert_parse_invariants(source: &str, parsed: &Parsed) {
        assert!(
            parsed.parser.curr_pos <= parsed.parser.tokens.len(),
            "cursor past the end for {source:?}"
        );
        for diagnostic in &parsed.diagnostics {
            for label in &diagnostic.labels {
                assert!(
                    label.span.start <= label.span.end && label.span.end <= source.len(),
                    "label {:?} outside {source:?}",
                    label.span
                );
            }
        }
        for (attribute, _) in &parsed.attributes {
            assert!(
                source.get(attribute.span.clone()).is_some(),
                "span {:?} is not a slice of {source:?}",
                attribute.span
            );
            assert!(
                source.get(attribute.name.1.clone()).is_some(),
                "name span {:?} is not a slice of {source:?}",
                attribute.name.1
            );
        }
    }

    fn assert_clean_parse_invariants(source: &str, parsed: &Parsed) {
        let mut previous_end = 0;
        for (attribute, _) in &parsed.attributes {
            let full = &attribute.span;
            assert!(
                source[full.start..].starts_with('#'),
                "{source:?}: attribute span {full:?} does not start at a `#`"
            );
            assert!(
                full.start <= attribute.name.1.start && attribute.name.1.end <= full.end,
                "{source:?}: name {:?} outside {full:?}",
                attribute.name.1
            );
            assert!(previous_end <= full.start, "{source:?}: overlapping spans");
            previous_end = full.end;
        }
    }

    /// Checks the invariants of one source, read with an interner the caller
    /// supplies and gets back, so a test that checks many sources builds it once.
    fn check_source(interner: Interner, source: &str) -> Interner {
        let parsed = parse_attrs_with(interner, source);
        assert_parse_invariants(source, &parsed);
        if parsed.diagnostics.is_empty() {
            assert_clean_parse_invariants(source, &parsed);
        }

        let result = parse_all_with(parsed.parser.interner, source);
        for diagnostic in &result.diagnostics {
            for label in &diagnostic.labels {
                assert!(
                    label.span.end <= source.len(),
                    "label {:?} outside {source:?}",
                    label.span
                );
            }
        }
        for (_, span) in &result.module {
            assert!(
                source.get(span.clone()).is_some(),
                "statement span {span:?} outside {source:?}"
            );
        }
        result.interner
    }

    /// Runs `check_source` on every concatenation of up to `depth` pieces.
    fn check_all_sources(pieces: &[&str], depth: usize) {
        fn walk(
            pieces: &[&str],
            source: &mut String,
            depth: usize,
            interner: Interner,
        ) -> Interner {
            let mut interner = check_source(interner, source);
            if depth == 0 {
                return interner;
            }
            for piece in pieces {
                let length = source.len();
                source.push_str(piece);
                interner = walk(pieces, source, depth - 1, interner);
                source.truncate(length);
            }
            interner
        }

        walk(pieces, &mut String::new(), depth, Interner::new());
    }

    #[test]
    fn test_parsing_never_panics_on_attribute_token_soup() {
        check_all_sources(
            &[
                "#", "#!", "a", "=", "1", "\"s\"", "true", "(", ")", ",", "\n", "class", "é",
            ],
            5,
        );
    }

    const RICH_SOURCE: &str = "#doc(brief = \"sum é\", example = 1, flag, ok = true, id = x)\n\
        #!rt = 0x1F\n#plain\n#key = \"日本\"\n#k = macOS // note\nclass A {}\n";

    #[test]
    fn test_every_prefix_of_an_attribute_source_parses_without_panic() {
        let mut interner = Interner::new();
        for end in 0..=RICH_SOURCE.len() {
            if let Some(prefix) = RICH_SOURCE.get(..end) {
                interner = check_source(interner, prefix);
            }
        }
    }

    #[test]
    fn test_every_suffix_of_an_attribute_source_parses_without_panic() {
        let mut interner = Interner::new();
        for start in 0..=RICH_SOURCE.len() {
            if let Some(suffix) = RICH_SOURCE.get(start..) {
                interner = check_source(interner, suffix);
            }
        }
    }

    #[test]
    fn test_the_rich_source_parses_cleanly() {
        let parsed = parse_attrs(RICH_SOURCE);
        assert!(
            parsed.diagnostics.is_empty(),
            "errors: {:?}",
            parsed.diagnostics
        );
        assert_eq!(parsed.attributes.len(), 5);
        assert_eq!(next_token(&parsed), Some(&Token::Class));
    }

    // ---- Coverage guard ----

    fn body_index(body: &AttributeBody) -> usize {
        match body {
            AttributeBody::Flag => 0,
            AttributeBody::Value(_) => 1,
            AttributeBody::Group(_) => 2,
        }
    }

    fn literal_index(literal: &AttributeLiteral) -> usize {
        match literal {
            AttributeLiteral::Num(_) => 0,
            AttributeLiteral::Integer(_) => 1,
            AttributeLiteral::Str(_) => 2,
            AttributeLiteral::Bool(_) => 3,
            AttributeLiteral::List(_) => 4,
            AttributeLiteral::Null => 5,
            AttributeLiteral::Ident(_) => 6,
        }
    }

    #[test]
    fn test_parser_produces_every_attribute_body_and_literal_kind() {
        let source = "#f\n#n = 1\n#d = 2.5\n#s = \"x\"\n#b = true\n#i = id\n#arr = [a, \"b\", 1]\n#g(k, a = 1, b = \"x\", c = false, d = id, arr = [a, \"b\", 1])\n";
        let parsed = parse_attrs(source);
        assert!(parsed.diagnostics.is_empty());

        let mut bodies = [false; 3];
        let mut literals = [false; 7];
        for (attribute, _) in &parsed.attributes {
            bodies[body_index(&attribute.body)] = true;
            match &attribute.body {
                AttributeBody::Flag => {}
                AttributeBody::Value((literal, _)) => literals[literal_index(literal)] = true,
                AttributeBody::Group(entries) => {
                    for (_, (literal, _)) in entries {
                        literals[literal_index(literal)] = true;
                    }
                }
            }
        }
        assert_eq!(bodies, [true; 3]);
        assert_eq!(literals, [true; 7]);
    }
}
