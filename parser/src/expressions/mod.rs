use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{Parser, ast::Expr, lexer::Token};

impl Parser {
    fn parse_methodcall(&mut self, reciever: Spanned<Expr>, start: usize) -> Option<Spanned<Expr>> {
        if self.check(&Token::Ident) {
            self.advance();
            let identity = self.previous().text.clone();
            let span = self.previous().span.clone();
            let sym = self.interner.intern(&identity);

            self.skip_new_lines();
            let method_type_args = if self.check(&Token::Lt) {
                self.advance();
                self.expect(&Token::Ident, "expexted type parameter");
                let param_identity = self.previous().text.clone();
                let param_span = self.previous().span.clone();
                let param_sym = self.interner.intern(&param_identity);

                let mut params = vec![(param_sym, param_span)];
                while self.check(&Token::Comma) {
                    self.skip_new_lines();
                    self.expect(&Token::Ident, "expexted type parameter");
                    let param_identity = self.previous().text.clone();
                    let param_span = self.previous().span.clone();
                    let param_sym = self.interner.intern(&param_identity);
                    params.push((param_sym, param_span));
                }
                self.expect(&Token::Gt, "expected '>'");
                params
            } else {
                vec![]
            };

            self.skip_new_lines();
            let args = if self.check(&Token::LeftParen) {
                self.advance();
                self.skip_new_lines();
                let mut args = vec![];
                if let Some(exp) = self.parse_expression() {
                    args.push(exp);
                }
                while self.check(&Token::Comma) {
                    self.skip_new_lines();
                    if self.check(&Token::Comma) {
                        self.diagnostics.push(
                            Diagnostic::error("expected expression")
                                .with_label(self.cur_span(), "here"),
                        )
                    } else {
                        if let Some(exp) = self.parse_expression() {
                            args.push(exp);
                        }
                    }
                }
                self.skip_new_lines();
                self.expect(&Token::RightParen, "expected ')'");
                args
            } else {
                vec![]
            };
            let has_parens = args.is_empty();
            let end = self.prev_span().end;
            Some((
                Expr::Call {
                    receiver: Some(Box::new(reciever.clone())),
                    receiver_type_args: vec![],
                    method: (sym, span),
                    method_type_args,
                    args,
                    block_args: None, // Todo
                    has_parens,
                },
                start..end,
            ))
        } else {
            None
        }
    }
    pub(crate) fn call_expression(
        &mut self,
        reciever: Spanned<Expr>,
        start: usize,
    ) -> Spanned<Expr> {
        self.skip_new_lines();
        if self.check(&Token::Dot) {
            self.advance();
            self.skip_new_lines();

            if let Some(call_exp) = self.parse_methodcall(reciever.clone(), start) {
                self.skip_new_lines();
                if self.check(&Token::Dot) {
                    self.call_expression(call_exp, start)
                } else {
                    call_exp
                }
            } else {
                self.diagnostics.push(
                    Diagnostic::error("expected method call or field expression")
                        .with_label(self.cur_span(), "here"),
                );
                reciever
            }
        } else {
            if self.previous().token == Token::Newline {
                self.curr_pos -= 1; //step back from last consumed new line
            }

            reciever
        }
    }
    pub(crate) fn parse_expression(&mut self) -> Option<Spanned<Expr>> {
        self.skip_new_lines();
        match self.peek()? {
            Token::Ident => {
                self.match_token(&Token::Ident);
                let identity = self.previous().text.clone();
                let span = self.previous().span.clone();
                let sym = self.interner.intern(&identity);
                self.skip_new_lines();
                let start = span.start;
                let call = self.call_expression((Expr::Ident(sym), span), start);

                Some(call)
            }
            Token::StringLit => {
                self.match_token(&Token::StringLit);
                let string = self.previous().text.clone();
                let span = self.previous().span.clone();
                Some((Expr::Str(string), span))
            }
            Token::Number => {
                self.match_token(&Token::Number);
                let num_string = self.previous().text.clone();
                self.parse_num(&num_string)
            }
            // List literal: [a, b, c]
            Token::LeftBracket => {
                self.match_token(&Token::LeftBracket);
                let start = self.prev_span().start;
                let mut items = vec![];
                if let Some(exp) = self.parse_expression() {
                    items.push(exp);
                }

                while self.match_token(&Token::Comma) {
                    self.skip_new_lines();
                    if let Some(exp) = self.parse_expression() {
                        items.push(exp);
                    }
                }
                self.skip_new_lines();

                self.expect(&Token::RightBracket, "expected ']' to close List literal");

                let end = self.prev_span().end;

                Some((Expr::ListLiteral(items), start..end))
            }
            // Map literal: {x: a, y: b}
            Token::LeftBrace => {
                self.match_token(&Token::LeftBrace);
                let start = self.prev_span().start;
                let mut items = vec![];
                self.skip_new_lines();
                fn key_value(parser: &mut Parser) -> Option<(Spanned<Expr>, Spanned<Expr>)> {
                    let key_exp = parser.parse_expression();

                    if key_exp.is_none()
                        && !matches!(parser.peek(), Some(Token::Newline | Token::RightBrace))
                    {
                        parser.diagnostics.push(
                            Diagnostic::error("invalid key expression for Map literal")
                                .with_label(parser.prev_span(), "here"),
                        );
                        return None;
                    } else if key_exp.is_none() {
                        return None;
                    }

                    parser.skip_new_lines();
                    parser.expect(&Token::Colon, "expected ':' after key in Map literal");
                    let value_exp = parser.parse_expression();
                    if value_exp.is_none() {
                        parser.diagnostics.push(
                            Diagnostic::error("invalid value expression")
                                .with_label(parser.prev_span(), "here"),
                        );
                        None
                    } else {
                        Some((key_exp.unwrap(), value_exp.unwrap()))
                    }
                }

                if let Some(item) = key_value(self) {
                    items.push(item);
                }

                while self.match_token(&Token::Comma) {
                    self.skip_new_lines();
                    if let Some(item) = key_value(self) {
                        items.push(item);
                    }
                }

                self.skip_new_lines();
                self.expect(&Token::RightBrace, "expected '}'");
                let end = self.prev_span().end;
                Some((Expr::MapLiteral(items), start..end))
            }
            // Grouped expression: (a + b)
            Token::LeftParen => {
                self.match_token(&Token::LeftParen);
                let mark = self.prev_span();
                let exp = self.parse_expression().map(|e| Box::new(e));
                if exp.is_none() && !matches!(self.peek(), Some(Token::Newline | Token::RightParen))
                {
                    self.diagnostics
                        .push(Diagnostic::error("invalid expression").with_label(mark, "here"));
                    return None;
                }
                self.skip_new_lines();
                self.expect(&Token::RightParen, "expected ')'");
                let end = self.prev_span().end;
                if let Some(exp) = exp {
                    Some((Expr::Paren(exp), mark.start..end))
                } else {
                    Some((Expr::Null, mark.start..end))
                }
            }
            Token::Null => {
                self.match_token(&Token::Null);
                Some((Expr::Null, self.prev_span()))
            }
            _ => {
                if matches!(self.peek(), Some(Token::Newline)) {
                    self.skip_new_lines();
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod expression_test {
    use rook_common::Spanned;

    use crate::{Interner, Parser, ast::Expr, lexer::lex};

    const LIST_ERROR: &str = "expected ']' to close List literal";

    // ---- Helpers ----

    fn parser_for(source: &str) -> Parser {
        parser_with(Interner::new(), source)
    }

    /// Like `parser_for`, with an interner the caller supplies.
    fn parser_with(interner: Interner, source: &str) -> Parser {
        let (tokens, docs, errors) = lex(source);
        let mut parser = Parser::new(interner);
        parser.tokens = tokens;
        parser.docs = docs;
        parser.diagnostics = errors;
        parser
    }

    /// Runs `parse_expression` once and returns the parser with the result.
    fn run(source: &str) -> (Parser, Option<Spanned<Expr>>) {
        run_with(Interner::new(), source)
    }

    /// Like `run`, with an interner the caller supplies. The parser holds it
    /// afterwards.
    fn run_with(interner: Interner, source: &str) -> (Parser, Option<Spanned<Expr>>) {
        let mut parser = parser_with(interner, source);
        let expr = parser.parse_expression();
        (parser, expr)
    }

    /// The text of the first token the parser has not read.
    fn next_text(parser: &Parser) -> Option<&str> {
        parser
            .tokens
            .get(parser.curr_pos)
            .map(|lexeme| lexeme.text.as_str())
    }

    fn messages(parser: &Parser) -> Vec<&str> {
        parser
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect()
    }

    /// An expression as text, with every name shown as `ident` because the
    /// interner gives all names the same symbol.
    fn describe(expr: &Expr) -> String {
        match expr {
            Expr::Ident(_) => "ident".to_string(),
            Expr::Paren(inner) => format!("({})", describe(&inner.0)),
            Expr::MapLiteral(entries) => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|(key, value)| {
                        let key = match &key.0 {
                            Expr::Str(text) => format!("{text:?}"),
                            other => describe(other),
                        };
                        format!("{key}: {}", describe(&value.0))
                    })
                    .collect();
                format!("{{{}}}", entries.join(", "))
            }
            Expr::ListLiteral(items) => {
                let items: Vec<String> = items.iter().map(|(item, _)| describe(item)).collect();
                format!("[{}]", items.join(", "))
            }
            other => format!("{other:?}"),
        }
    }

    fn list_items(expr: &Expr) -> &[Spanned<Expr>] {
        match expr {
            Expr::ListLiteral(items) => items,
            other => panic!("expected a list, got {other:?}"),
        }
    }

    /// Reads expressions to the end of input, skipping one token after each
    /// `None`.
    fn read_through(interner: Interner, source: &str) -> (Vec<Spanned<Expr>>, Interner) {
        let mut parser = parser_with(interner, source);
        let mut found = Vec::new();
        while !parser.is_at_end() {
            match parser.parse_expression() {
                Some(expr) => found.push(expr),
                None if !parser.is_at_end() => {
                    parser.advance();
                }
                None => {}
            }
        }
        (found, parser.interner)
    }

    /// Every expression lies inside the source and starts after the one
    /// before it.
    fn assert_spans_in_order(source: &str, found: &[Spanned<Expr>]) {
        let mut previous_end = 0;
        for (_, span) in found {
            assert!(
                span.start <= span.end && span.end <= source.len(),
                "{source:?}: {span:?}"
            );
            assert!(span.start >= previous_end, "{source:?}: {span:?}");
            previous_end = span.end;
        }
    }

    // ---- Identifiers ----

    #[test]
    fn test_an_identifier_is_an_expression() {
        let mut interner = Interner::new();
        for name in [
            "x",
            "y",
            "X",
            "foo",
            "camelCase",
            "x1",
            "x_y",
            "format",
            "trueish",
            "classes",
        ] {
            let (parser, expr) = run_with(interner, name);
            let (expr, span) = expr.expect(name);
            assert!(matches!(expr, Expr::Ident(_)), "{name}: {expr:?}");
            assert_eq!(span, 0..name.len(), "{name}");
            assert_eq!(parser.curr_pos, 1, "{name}");
            assert!(parser.diagnostics.is_empty(), "{name}");
            interner = parser.interner;
        }
    }

    // ---- Strings ----

    #[test]
    fn test_a_string_is_an_expression() {
        let mut interner = Interner::new();
        for (source, value) in [
            ("\"text\"", "text"),
            ("\"\"", ""),
            ("\"a b\"", "a b"),
            ("\"héllo\"", "héllo"),
            ("\"x // y\"", "x // y"),
            ("\"1\"", "1"),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(
                expr,
                Some((Expr::Str(value.into()), 0..source.len())),
                "{source}"
            );
            assert_eq!(parser.curr_pos, 1, "{source}");
            assert!(parser.diagnostics.is_empty(), "{source}");
            interner = parser.interner;
        }
    }

    // ---- Numbers ----

    #[test]
    fn test_a_whole_number_is_an_integer() {
        let mut interner = Interner::new();
        for (source, value) in [
            ("0", 0),
            ("1", 1),
            ("7", 7),
            ("42", 42),
            ("1000000", 1_000_000),
            ("18446744073709551615", u64::MAX),
            ("0x1F", 31),
            ("0Xff", 255),
            ("0x0", 0),
            ("0xFFFFFFFFFFFFFFFF", u64::MAX),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(
                expr,
                Some((Expr::Integer(value), 0..source.len())),
                "{source}"
            );
            assert_eq!(parser.curr_pos, 1, "{source}");
            assert!(parser.diagnostics.is_empty(), "{source}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_number_with_a_fraction_or_an_exponent_is_a_float() {
        let mut interner = Interner::new();
        for (source, value) in [
            ("0.0", 0.0),
            ("1.0", 1.0),
            ("2.5", 2.5),
            ("0.25", 0.25),
            ("12.50", 12.5),
            ("1e3", 1000.0),
            ("1e+2", 100.0),
            ("2.5E-2", 0.025),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, Some((Expr::Num(value), 0..source.len())), "{source}");
            assert_eq!(parser.curr_pos, 1, "{source}");
            assert!(parser.diagnostics.is_empty(), "{source}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_number_too_large_for_64_bits_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "18446744073709551616",
            "99999999999999999999",
            "0x10000000000000000",
            "0xFFFFFFFFFFFFFFFFF",
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source}");
            assert_eq!(parser.diagnostics.len(), 1, "{source}");
            let diagnostic = &parser.diagnostics[0];
            assert!(
                diagnostic
                    .message
                    .starts_with(&format!("Cannot parse '{source}'")),
                "{source}: {}",
                diagnostic.message
            );
            assert_eq!(diagnostic.labels[0].span, 0..source.len(), "{source}");
            assert_eq!(parser.curr_pos, 1, "{source}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_reading_continues_after_a_number_that_is_too_large() {
        let source = "99999999999999999999 y";
        let mut parser = parser_for(source);
        assert_eq!(parser.parse_expression(), None);
        let (expr, span) = parser.parse_expression().expect("an identifier");
        assert!(matches!(expr, Expr::Ident(_)), "{expr:?}");
        assert_eq!(span, 21..22);
        assert_eq!(parser.diagnostics.len(), 1);
    }

    // ---- null ----

    #[test]
    fn test_null_is_an_expression() {
        let mut interner = Interner::new();
        for (source, span) in [("null", 0..4), ("\nnull", 1..5), ("null x", 0..4)] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, Some((Expr::Null, span)), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Lists ----

    #[test]
    fn test_a_list_holds_the_expressions_between_the_brackets() {
        let mut interner = Interner::new();
        for (source, shown) in [
            ("[]", "[]"),
            ("[ ]", "[]"),
            ("[1]", "[Integer(1)]"),
            ("[1, 2]", "[Integer(1), Integer(2)]"),
            ("[1, 2,]", "[Integer(1), Integer(2)]"),
            (
                "[x, \"s\", 2.5, null]",
                "[ident, Str(\"s\"), Num(2.5), Null]",
            ),
            ("[[1], [2, 3]]", "[[Integer(1)], [Integer(2), Integer(3)]]"),
            ("[\n1,\n2\n]", "[Integer(1), Integer(2)]"),
            ("[1,\n\n2]", "[Integer(1), Integer(2)]"),
            ("[1,\n]", "[Integer(1)]"),
            ("[null]", "[Null]"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, span) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert_eq!(span, 0..source.len(), "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_items_of_a_list_have_their_own_spans() {
        let (_, expr) = run("[1, 22, \"s\"]");
        let (expr, _) = expr.expect("a list");
        let spans: Vec<_> = list_items(&expr)
            .iter()
            .map(|(_, span)| span.clone())
            .collect();
        assert_eq!(spans, [1..2, 4..6, 8..11]);
    }

    #[test]
    fn test_a_nested_list_has_its_own_span() {
        let (_, expr) = run("[[1], [2, 3]]");
        let (expr, span) = expr.expect("a list");
        assert_eq!(span, 0..13);
        let spans: Vec<_> = list_items(&expr)
            .iter()
            .map(|(_, span)| span.clone())
            .collect();
        assert_eq!(spans, [1..4, 6..12]);
    }

    #[test]
    fn test_a_list_leaves_the_tokens_after_it_unread() {
        let (parser, expr) = run("[1, 2] x");
        assert_eq!(expr.map(|(_, span)| span), Some(0..6));
        assert_eq!(next_text(&parser), Some("x"));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn test_a_list_after_newlines() {
        let (_, expr) = run("\n[1]");
        assert_eq!(expr.map(|(_, span)| span), Some(1..4));
    }

    #[test]
    fn test_a_list_without_a_closing_bracket_is_reported() {
        let mut interner = Interner::new();
        for (source, shown, span, label) in [
            ("[", "[]", 0..1, ""),
            ("[1, 2", "[Integer(1), Integer(2)]", 0..5, ""),
            ("[1 2]", "[Integer(1)]", 0..2, "2"),
            ("[)]", "[]", 0..1, ")"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, found) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert_eq!(found, span, "{source:?}");
            assert_eq!(messages(&parser), [LIST_ERROR], "{source:?}");
            let label_span = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label_span], label, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_number_that_is_too_large_is_left_out_of_a_list() {
        let source = "[1, 99999999999999999999, 3]";
        let (parser, expr) = run(source);
        let (expr, span) = expr.expect("a list");
        assert_eq!(describe(&expr), "[Integer(1), Integer(3)]");
        assert_eq!(span, 0..source.len());
        assert_eq!(parser.diagnostics.len(), 1);
        assert!(parser.diagnostics[0].message.starts_with("Cannot parse"));
    }

    // ---- Parentheses ----

    #[test]
    fn test_parentheses_wrap_the_expression_inside() {
        let mut interner = Interner::new();
        for (source, shown) in [
            ("(x)", "(ident)"),
            ("( x )", "(ident)"),
            ("(1)", "(Integer(1))"),
            ("(2.5)", "(Num(2.5))"),
            ("(\"s\")", "(Str(\"s\"))"),
            ("(null)", "(Null)"),
            ("(\nx\n)", "(ident)"),
            ("((x))", "((ident))"),
            ("([1])", "([Integer(1)])"),
            ("[(1), (2)]", "[(Integer(1)), (Integer(2))]"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, span) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert_eq!(span, 0..source.len(), "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_inner_expression_of_parentheses_has_its_own_span() {
        let mut interner = Interner::new();
        let (parser, expr) = run_with(interner, "( x )");
        let (expr, span) = expr.expect("a group");
        assert_eq!(span, 0..5);
        let Expr::Paren(inner) = expr else {
            panic!("expected parentheses, got {expr:?}");
        };
        assert_eq!(inner.1, 2..3);
        interner = parser.interner;

        let (_, expr) = run_with(interner, "((x))");
        let (expr, span) = expr.expect("a group");
        assert_eq!(span, 0..5);
        let Expr::Paren(inner) = expr else {
            panic!("expected parentheses, got {expr:?}");
        };
        assert_eq!(inner.1, 1..4);
        let Expr::Paren(innermost) = inner.0 else {
            panic!("expected parentheses");
        };
        assert_eq!(innermost.1, 2..3);
    }

    #[test]
    fn test_parentheses_leave_the_tokens_after_them_unread() {
        let (parser, expr) = run("(x) y");
        assert_eq!(expr.map(|(_, span)| span), Some(0..3));
        assert_eq!(next_text(&parser), Some("y"));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn test_parentheses_after_newlines() {
        let (_, expr) = run("\n(x)");
        assert_eq!(expr.map(|(_, span)| span), Some(1..4));
    }

    #[test]
    fn test_parentheses_without_a_closing_one_are_reported() {
        let mut interner = Interner::new();
        for (source, span, label) in [("(x", 0..2, ""), ("(x y)", 0..2, "y")] {
            let (parser, expr) = run_with(interner, source);
            let (expr, found) = expr.expect(source);
            assert_eq!(describe(&expr), "(ident)", "{source:?}");
            assert_eq!(found, span, "{source:?}");
            assert_eq!(messages(&parser), ["expected ')'"], "{source:?}");
            let label_span = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label_span], label, "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Maps ----

    #[test]
    fn test_a_map_holds_the_entries_between_the_braces() {
        let mut interner = Interner::new();
        for (source, shown) in [
            ("{\"x\": 1}", "{\"x\": Integer(1)}"),
            (
                "{\"x\": 1, \"y\": 2}",
                "{\"x\": Integer(1), \"y\": Integer(2)}",
            ),
            (
                "{\n\"x\": 1,\n\"y\": 2\n}",
                "{\"x\": Integer(1), \"y\": Integer(2)}",
            ),
            ("{\"x\" : 1}", "{\"x\": Integer(1)}"),
            ("{\"x\"\n: 1}", "{\"x\": Integer(1)}"),
            ("{\"x\":\n1}", "{\"x\": Integer(1)}"),
            ("{\"a\": x}", "{\"a\": ident}"),
            ("{\"a\": \"s\"}", "{\"a\": Str(\"s\")}"),
            ("{\"a\": 2.5}", "{\"a\": Num(2.5)}"),
            ("{\"a\": null}", "{\"a\": Null}"),
            ("{\"a\": ()}", "{\"a\": Null}"),
            ("{\"a\": (1)}", "{\"a\": (Integer(1))}"),
            ("{\"a\": [1, 2]}", "{\"a\": [Integer(1), Integer(2)]}"),
            ("{\"a\": {\"b\": 1}}", "{\"a\": {\"b\": Integer(1)}}"),
            (
                "[{\"a\": 1}, {\"b\": 2}]",
                "[{\"a\": Integer(1)}, {\"b\": Integer(2)}]",
            ),
            ("({\"a\": 1})", "({\"a\": Integer(1)})"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, _) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    // `{}` is the empty map.
    #[test]
    fn test_an_empty_map_has_no_entries() {
        let mut interner = Interner::new();
        for source in ["{}", "{ }", "{\n}", "{\n\n}"] {
            let (parser, expr) = run_with(interner, source);
            let (expr, _) = expr.expect(source);
            assert_eq!(describe(&expr), "{}", "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_key_of_a_map_can_be_any_expression() {
        let mut interner = Interner::new();
        for (source, shown) in [
            ("{x: 1}", "{ident: Integer(1)}"),
            ("{1: \"a\"}", "{Integer(1): Str(\"a\")}"),
            ("{2.5: 1}", "{Num(2.5): Integer(1)}"),
            ("{null: 1}", "{Null: Integer(1)}"),
            ("{(): 1}", "{Null: Integer(1)}"),
            ("{(1): 2}", "{(Integer(1)): Integer(2)}"),
            ("{[1]: 2}", "{[Integer(1)]: Integer(2)}"),
            ("{{\"a\": 1}: 2}", "{{\"a\": Integer(1)}: Integer(2)}"),
            ("{x: y}", "{ident: ident}"),
            (
                "{1: 2, \"b\": 3, c: 4}",
                "{Integer(1): Integer(2), \"b\": Integer(3), ident: Integer(4)}",
            ),
            ("{x\n: 1}", "{ident: Integer(1)}"),
            (
                "{\n x: 1,\n y: 2\n}",
                "{ident: Integer(1), ident: Integer(2)}",
            ),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, _) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_keys_and_values_of_a_map_with_expression_keys_have_their_own_spans() {
        let (_, expr) = run("{x: 1, yy: 22}");
        let (expr, _) = expr.expect("a map");
        let Expr::MapLiteral(entries) = expr else {
            panic!("expected a map, got {expr:?}");
        };
        let keys: Vec<_> = entries.iter().map(|(key, _)| key.1.clone()).collect();
        let values: Vec<_> = entries.iter().map(|(_, value)| value.1.clone()).collect();
        assert_eq!(keys, [1..2, 7..9]);
        assert_eq!(values, [4..5, 11..13]);
    }

    // The first diagnostic covers the `{`, the last token read.
    #[test]
    fn test_a_map_entry_without_a_key_is_reported() {
        let mut interner = Interner::new();
        for source in ["{: 1}", "{=: 1}", "{,: 1}"] {
            let (parser, _) = run_with(interner, source);
            let found = messages(&parser);
            assert_eq!(
                found[0], "invalid key expression for Map literal",
                "{source:?}"
            );
            let label = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label], "{", "{source:?}");
            interner = parser.interner;
        }
    }

    // The span runs from the `{` to the `}`.
    #[test]
    fn test_the_span_of_a_brace_literal_covers_both_braces() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("{}", 0..2),
            ("{ }", 0..3),
            ("{\"x\": 1}", 0..8),
            ("{\n\"x\": 1,\n\"y\": 2\n}", 0..18),
            ("{\"a\": {\"b\": 1}}", 0..15),
            ("{\"a\": [1, 2]}", 0..13),
            ("\n{\"x\": 1}", 1..9),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr.map(|(_, found)| found), Some(span), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_keys_and_values_of_a_map_have_their_own_spans() {
        let (_, expr) = run("{\"x\": 1, \"yy\": 22}");
        let (expr, _) = expr.expect("a map");
        let Expr::MapLiteral(entries) = expr else {
            panic!("expected a map, got {expr:?}");
        };
        let keys: Vec<_> = entries.iter().map(|(key, _)| key.clone()).collect();
        let values: Vec<_> = entries.iter().map(|(_, value)| value.1.clone()).collect();
        assert_eq!(
            keys,
            [
                (Expr::Str("x".into()), 1..4),
                (Expr::Str("yy".into()), 9..13)
            ]
        );
        assert_eq!(values, [6..7, 15..17]);
    }

    #[test]
    fn test_a_map_leaves_the_tokens_after_it_unread() {
        let (parser, expr) = run("{\"x\": 1} y");
        assert!(expr.is_some());
        assert_eq!(next_text(&parser), Some("y"));
        assert!(parser.diagnostics.is_empty());
    }

    #[test]
    fn test_a_map_after_newlines() {
        let (_, expr) = run("\n{\"x\": 1}");
        assert_eq!(expr.map(|(_, span)| span.start), Some(1));
    }

    #[test]
    fn test_a_map_without_a_closing_brace_is_reported() {
        let mut interner = Interner::new();
        for (source, shown, span, label) in [
            ("{\"x\": 1", "{\"x\": Integer(1)}", 0..7, ""),
            ("{\"x\": 1 \"y\": 2}", "{\"x\": Integer(1)}", 0..7, "\"y\""),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, found) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert_eq!(found, span, "{source:?}");
            assert_eq!(messages(&parser), ["expected '}'"], "{source:?}");
            let label_span = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label_span], label, "{source:?}");
            interner = parser.interner;
        }
    }

    // The label covers the `:`. A later entry is left out of the map.
    #[test]
    fn test_a_map_entry_without_a_value_is_reported() {
        let mut interner = Interner::new();
        for source in ["{\"x\": }", "{\"x\":}", "{\"a\": 1, \"b\": }"] {
            let (parser, expr) = run_with(interner, source);
            assert!(expr.is_some(), "{source:?}");
            assert_eq!(
                messages(&parser),
                ["invalid value expression"],
                "{source:?}"
            );
            let label = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label], ":", "{source:?}");
            interner = parser.interner;
        }

        let (_, expr) = run_with(interner, "{\"a\": 1, \"b\": }");
        let (expr, _) = expr.expect("a map");
        assert_eq!(describe(&expr), "{\"a\": Integer(1)}");
    }

    #[test]
    fn test_a_number_that_is_too_large_as_a_map_value_leaves_the_entry_out() {
        let mut interner = Interner::new();
        for (source, shown) in [
            (
                "{\"a\": 1, \"b\": 99999999999999999999}",
                "{\"a\": Integer(1)}",
            ),
            (
                "{\"a\": 1, \"b\": 99999999999999999999, \"c\": 3}",
                "{\"a\": Integer(1), \"c\": Integer(3)}",
            ),
            ("{\"a\": 1, 99999999999999999999: 2}", "{\"a\": Integer(1)}"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, _) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            let found = messages(&parser);
            assert!(
                found[0].starts_with("Cannot parse"),
                "{source:?}: {found:?}"
            );
            interner = parser.interner;
        }

        // In the first entry the number is reported by the number parser.
        for source in ["{\"a\": 99999999999999999999}", "{99999999999999999999: 1}"] {
            let (parser, expr) = run_with(interner, source);
            assert!(expr.is_some(), "{source:?}");
            let found = messages(&parser);
            assert!(
                found[0].starts_with("Cannot parse"),
                "{source:?}: {found:?}"
            );
            interner = parser.interner;
        }
    }

    // ---- Empty parentheses ----

    // `()` is the same value as `null`, and it covers both parentheses.
    #[test]
    fn test_empty_parentheses_are_null() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("()", 0..2),
            ("( )", 0..3),
            ("(\n)", 0..3),
            ("(\n\n)", 0..4),
            ("(\r\n)", 0..4),
            ("\n()", 1..3),
            ("  ()", 2..4),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, Some((Expr::Null, span)), "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_empty_parentheses_leave_the_tokens_after_them_unread() {
        let mut interner = Interner::new();
        for (source, span, next) in [
            ("() x", 0..2, Some("x")),
            ("( ) x", 0..3, Some("x")),
            ("()\ny", 0..2, Some("\n")),
            ("()", 0..2, None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, Some((Expr::Null, span)), "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_empty_parentheses_inside_other_expressions() {
        let mut interner = Interner::new();
        for (source, shown, span) in [
            ("(())", "(Null)", 0..4),
            ("((()))", "((Null))", 0..6),
            ("[()]", "[Null]", 0..4),
            ("[(), 1]", "[Null, Integer(1)]", 0..7),
            ("[1, ()]", "[Integer(1), Null]", 0..7),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (expr, found) = expr.expect(source);
            assert_eq!(describe(&expr), shown, "{source:?}");
            assert_eq!(found, span, "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Invalid expressions in parentheses ----

    // Something that is not an expression, not a newline and not `)` follows
    // the `(`, so the group is an invalid expression. The label covers the `(`.
    #[test]
    fn test_parentheses_around_something_that_is_not_an_expression_are_invalid() {
        let mut interner = Interner::new();
        for (source, open) in [
            ("(", 0..1),
            ("(,)", 0..1),
            ("(=)", 0..1),
            ("(]", 0..1),
            ("\n(,)", 1..2),
            ("  (=)", 2..3),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source:?}");
            assert_eq!(messages(&parser), ["invalid expression"], "{source:?}");
            let label = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(label, open, "{source:?}");
            assert_eq!(&source[label], "(", "{source:?}");
            interner = parser.interner;
        }
    }

    // A newline after the `(` is read while looking for the expression, but
    // the label still covers the `(`.
    #[test]
    fn test_the_invalid_expression_label_is_the_open_parenthesis_not_a_newline() {
        let mut interner = Interner::new();
        for source in ["(\n,)", "(\n\n=)", "(\r\n])"] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source:?}");
            assert_eq!(messages(&parser), ["invalid expression"], "{source:?}");
            let label = parser.diagnostics[0].labels[0].span.clone();
            assert_eq!(&source[label], "(", "{source:?}");
            interner = parser.interner;
        }
    }

    // The `(` is read and the token that is not an expression is left.
    #[test]
    fn test_the_token_after_an_invalid_group_is_left_unread() {
        let mut interner = Interner::new();
        for (source, next) in [
            ("(,)", Some(",")),
            ("(, x)", Some(",")),
            ("(=)", Some("=")),
            ("(]", Some("]")),
            ("(", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    // The number is reported by the number parser.
    #[test]
    fn test_a_number_that_is_too_large_inside_parentheses_is_reported() {
        let (parser, _) = run("(99999999999999999999)");
        let found = messages(&parser);
        assert!(!found.is_empty());
        assert!(found[0].starts_with("Cannot parse '99999999999999999999'"));
    }

    // ---- Where reading starts and stops ----

    #[test]
    fn test_newlines_before_an_expression_are_skipped() {
        let mut interner = Interner::new();
        for (source, text) in [
            ("\nx", "x"),
            ("\n\n  x", "x"),
            ("\r\nx", "x"),
            ("\n42", "42"),
            ("\n\"s\"", "\"s\""),
            ("// c\nx", "x"),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (_, span) = expr.expect(source);
            assert_eq!(&source[span], text, "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_one_expression_is_read_and_the_rest_is_left() {
        let mut interner = Interner::new();
        for (source, text, next) in [
            ("x y", "x", Some("y")),
            ("x.y", "x.y", None),
            ("x.y z", "x.y", Some("z")),
            ("3.abs", "3", Some(".")),
            ("1 2", "1", Some("2")),
            ("\"a\" 1", "\"a\"", Some("1")),
            ("x = 1", "x", Some("=")),
            ("x\ny", "x", Some("\n")),
            ("x", "x", None),
            ("x // c", "x", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            let (_, span) = expr.expect(source);
            assert_eq!(&source[span], text, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_expressions_are_read_one_after_another() {
        let source = "x 42 \"s\" y 0x1F 2.5 null [1] (1)";
        let mut parser = parser_for(source);
        let mut found = Vec::new();
        while let Some(expr) = parser.parse_expression() {
            found.push(expr);
        }
        let texts: Vec<&str> = found
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect();
        assert_eq!(
            texts,
            ["x", "42", "\"s\"", "y", "0x1F", "2.5", "null", "[1]", "(1)"]
        );
        let shown: Vec<String> = found.iter().map(|(expr, _)| describe(expr)).collect();
        assert_eq!(
            shown,
            [
                "ident",
                "Integer(42)",
                "Str(\"s\")",
                "ident",
                "Integer(31)",
                "Num(2.5)",
                "Null",
                "[Integer(1)]",
                "(Integer(1))",
            ]
        );
        assert!(parser.is_at_end());
        assert!(parser.diagnostics.is_empty());
    }

    // ---- Input that is not an expression ----

    #[test]
    fn test_a_token_that_cannot_start_an_expression_gives_none_and_stays_unread() {
        let mut interner = Interner::new();
        for source in [
            ")", "}", "]", ",", "=", ".", ":", "class", "var", "import", "else",
        ] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source}");
            assert_eq!(parser.curr_pos, 0, "{source}");
            assert!(parser.diagnostics.is_empty(), "{source}");
            interner = parser.interner;
        }
    }

    // The newlines before a token that is not an expression are read, so a
    // caller that reads the previous token sees the newline.
    #[test]
    fn test_newlines_before_a_non_expression_are_read() {
        let mut interner = Interner::new();
        for (source, newlines) in [("\n)", 1), ("\n\n)", 2)] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source:?}");
            assert_eq!(parser.curr_pos, newlines, "{source:?}");
            assert_eq!(next_text(&parser), Some(")"), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_empty_input_and_blank_input_give_none() {
        let mut interner = Interner::new();
        for source in ["", " ", "\n", "\n\n  \n", "// c"] {
            let (parser, expr) = run_with(interner, source);
            assert_eq!(expr, None, "{source:?}");
            assert!(parser.is_at_end(), "{source:?}");
            assert!(parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Malformed input ----

    #[test]
    fn test_parse_expression_never_panics_on_token_soup() {
        const TOKENS: [&str; 16] = [
            "x",
            "42",
            "\"s\"",
            "2.5",
            "null",
            "[",
            "]",
            "{",
            "}",
            ":",
            "(",
            ",",
            "\n",
            ")",
            "=",
            "99999999999999999999",
        ];
        let mut interner = Interner::new();
        let mut count = 0;
        for a in TOKENS {
            for b in TOKENS {
                for c in TOKENS {
                    for d in TOKENS {
                        let source = format!("{a} {b} {c} {d}");
                        let (found, next) = read_through(interner, &source);
                        interner = next;
                        assert_spans_in_order(&source, &found);
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, TOKENS.len().pow(4));
    }

    #[test]
    fn test_parse_expression_never_panics_on_cut_sources() {
        const SOURCE: &str = "x 42 \"text\" 0x1F 2.5 null [1, [2], x] (x) {\"a\": [1], \"b\": {\"c\": null}} 99999999999999999999 y\n)";
        let mut interner = Interner::new();
        for index in 0..=SOURCE.len() {
            if !SOURCE.is_char_boundary(index) {
                continue;
            }
            for source in [&SOURCE[..index], &SOURCE[index..]] {
                let (found, next) = read_through(interner, source);
                interner = next;
                assert_spans_in_order(source, &found);
            }
        }
    }
}
