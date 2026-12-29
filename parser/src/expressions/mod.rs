use rook_common::{Span, Spanned, SymbolId};
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{Expr, Stmt},
    lexer::Token,
};

impl Parser {
    fn parse_block_args(&mut self) -> Option<Spanned<Expr>> {
        if self.check(&Token::LeftBrace) {
            self.advance();
            let start = self.prev_span().start;

            self.skip_new_lines();
            let params = if self.check(&Token::Pipe) {
                self.advance();
                self.skip_new_lines();
                if self.check(&Token::Ident) {
                    self.advance();
                    let param_identity = self.previous().text.clone();
                    let param_span = self.previous().span.clone();
                    let param_sym = self.interner.intern(&param_identity);

                    let mut args = vec![(param_sym, param_span)];
                    while self.check(&Token::Comma) {
                        self.advance();
                        self.skip_new_lines();
                        if !self.check(&Token::Ident) {
                            self.diagnostics.push(
                                Diagnostic::error("expected parameter")
                                    .with_label(self.cur_span(), "here"),
                            );
                            break;
                        }
                        self.advance();
                        let param_identity = self.previous().text.clone();
                        let param_span = self.previous().span.clone();
                        let param_sym = self.interner.intern(&param_identity);
                        args.push((param_sym, param_span));
                    }

                    self.skip_new_lines();
                    self.expect(&Token::Pipe, "expected '|'");
                    args
                } else {
                    vec![]
                }
            } else if self.check(&Token::PipePipe) {
                self.advance();
                vec![]
            } else {
                if self.previous().token == Token::Newline {
                    self.curr_pos -= 1; //step back from last consumed new line
                }
                return None;
            };
            self.skip_new_lines();
            let mut statements = vec![];
            while let Some(stmt) = self.declaration() {
                self.skip_new_lines();
                match &stmt.0 {
                    Stmt::Class(_) | Stmt::Break | Stmt::Continue => {
                        self.diagnostics.push(
                            Diagnostic::error(&format!("unexpected {}", stmt.0.to_string()))
                                .with_label(stmt.1.clone(), "here"),
                        );
                    }
                    _ => {}
                }
                statements.push(stmt);
            }

            self.skip_new_lines();
            self.expect(&Token::RightBrace, "expected '}'");
            let end = self.prev_span().end;

            let exp = Expr::Closure {
                params,
                body: statements,
            };

            Some((exp, start..end))
        } else {
            None
        }
    }
    fn parse_methodcall(
        &mut self,
        reciever: Spanned<Expr>,
        receiver_type_args: Vec<Spanned<SymbolId>>,
        start: usize,
    ) -> Option<Spanned<Expr>> {
        if self.check(&Token::Ident) {
            self.advance();
            let identity = self.previous().text.clone();
            let span = self.previous().span.clone();
            let sym = self.interner.intern(&identity);
            let mut end = span.end;
            self.skip_new_lines();
            let method_type_args = if self.check(&Token::Lt) {
                self.advance();
                self.expect(&Token::Ident, "expexted type parameter");
                let param_identity = self.previous().text.clone();
                let param_span = self.previous().span.clone();
                let param_sym = self.interner.intern(&param_identity);

                let mut params = vec![(param_sym, param_span)];
                while self.check(&Token::Comma) {
                    self.advance();
                    self.skip_new_lines();
                    if !self.check(&Token::Ident) {
                        self.diagnostics.push(
                            Diagnostic::error("expected type parameter")
                                .with_label(self.cur_span(), "here"),
                        );
                        break;
                    }
                    self.advance();
                    let param_identity = self.previous().text.clone();
                    let param_span = self.previous().span.clone();
                    let param_sym = self.interner.intern(&param_identity);
                    params.push((param_sym, param_span));
                }
                self.expect(&Token::Gt, "expected '>'");
                end = self.prev_span().end;
                params
            } else {
                if self.previous().token == Token::Newline {
                    self.curr_pos -= 1; //step back from last consumed new line
                }
                vec![]
            };

            self.skip_new_lines();

            let has_parens = self.check(&Token::LeftParen);
            let args = if self.check(&Token::LeftParen) {
                self.advance();
                self.skip_new_lines();
                let mut args = vec![];
                if let Some(exp) = self.parse_expression() {
                    args.push(exp);
                }
                while self.check(&Token::Comma) {
                    self.advance();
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
                end = self.prev_span().end;
                args
            } else {
                if self.previous().token == Token::Newline {
                    self.curr_pos -= 1; //step back from last consumed new line
                }
                vec![]
            };

            let block_args = self.parse_block_args().map(|b| Box::new(b));
            if block_args.is_some() {
                end = self.prev_span().end;
            }

            Some((
                Expr::Call {
                    receiver: Some(Box::new(reciever.clone())),
                    receiver_type_args,
                    method: (sym, span),
                    method_type_args,
                    args,
                    block_args,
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
        fn receiver_is_method(
            receiver: Spanned<Expr>,
            receiver_type_args: Vec<Spanned<SymbolId>>,
            args: Vec<Spanned<Expr>>,
            block_args: Option<Spanned<Expr>>,
            has_parens: bool,
            span: Span,
        ) -> Spanned<Expr> {
            let method = if let (Expr::Ident(sym), span) = receiver {
                (sym, span)
            } else {
                unreachable!()
            };

            (
                Expr::Call {
                    receiver: None,
                    receiver_type_args: vec![],
                    method,
                    method_type_args: receiver_type_args,
                    args,
                    block_args: block_args.map(|b| Box::new(b)),
                    has_parens,
                },
                span,
            )
        }

        self.skip_new_lines();
        let method_type_args = if self.check(&Token::Lt) {
            self.advance();
            self.expect(&Token::Ident, "expected type parameter");
            let param_identity = self.previous().text.clone();
            let param_span = self.previous().span.clone();
            let param_sym = self.interner.intern(&param_identity);

            let mut params = vec![(param_sym, param_span)];
            while self.check(&Token::Comma) {
                self.skip_new_lines();
                if !self.expect(&Token::Ident, "expected type parameter") {
                    break;
                }
                let param_identity = self.previous().text.clone();
                let param_span = self.previous().span.clone();
                let param_sym = self.interner.intern(&param_identity);
                params.push((param_sym, param_span));
            }
            self.expect(&Token::Gt, "expected '>'");
            params
        } else {
            if self.previous().token == Token::Newline {
                self.curr_pos -= 1; //step back from last consumed new line
            }

            vec![]
        };

        if let Some(closure) = self.parse_block_args() {
            self.skip_new_lines();
            if self.check(&Token::Dot) {
                return self.call_expression(
                    receiver_is_method(
                        reciever,
                        method_type_args,
                        vec![],
                        Some(closure.clone()),
                        false,
                        start..closure.1.end,
                    ),
                    start,
                );
            }
            return receiver_is_method(
                reciever,
                method_type_args,
                vec![],
                Some(closure.clone()),
                false,
                start..closure.1.end,
            );
        } else {
            if self.previous().token == Token::LeftBrace {
                self.curr_pos -= 1; //step back from last consumed '{'
            }
        }

        self.skip_new_lines();
        if self.check(&Token::Dot) {
            self.advance();
            self.skip_new_lines();

            if let Some(call_exp) = self.parse_methodcall(reciever.clone(), method_type_args, start)
            {
                self.skip_new_lines();
                if self.check(&Token::Dot) {
                    self.skip_new_lines();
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
        } else if self.check(&Token::LeftParen) {
            let has_parens = true;
            self.advance();
            self.skip_new_lines();
            let mut args = vec![];
            if let Some(exp) = self.parse_expression() {
                args.push(exp);
            }
            while self.check(&Token::Comma) {
                self.advance();
                self.skip_new_lines();
                if self.check(&Token::RightParen) {
                    break;
                }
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


            let block_args = self.parse_block_args();
            if block_args.is_none() && self.previous().token == Token::LeftBrace {
                self.curr_pos -= 1; //step back from last consumed '{'
            }
           let end = self.prev_span().end;

            self.skip_new_lines();
            if self.check(&Token::Dot) {
                self.skip_new_lines();

                self.call_expression(
                    receiver_is_method(
                        reciever.clone(),
                        method_type_args.clone(),
                        args.clone(),
                         block_args,
                        has_parens,
                        start..end,
                    ),
                    start,
                )
            } else {
                receiver_is_method(
                    reciever,
                    method_type_args,
                    args,
                    block_args,
                    has_parens,
                    start..end,
                )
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
                let closure = self.parse_block_args();
                if closure.is_some() {
                    return closure;
                }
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
    use rook_common::{Spanned, SymbolId};

    use crate::parser_tests::{assert_clean, parse_with, statement_kinds};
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

    // ---- Method calls and field access ----
    //
    // Only a name starts a call chain so far. The tests leave out generics
    // with more than one type argument, because the parser does not read them
    // yet.

    /// The parts of a method call or field access that has a receiver.
    struct CallParts<'a> {
        receiver: &'a Spanned<Expr>,
        method: &'a Spanned<SymbolId>,
        type_args: &'a [Spanned<SymbolId>],
        args: &'a [Spanned<Expr>],
        has_parens: bool,
    }

    fn call_of(expr: &Expr) -> CallParts<'_> {
        match expr {
            Expr::Call {
                receiver: Some(receiver),
                method,
                method_type_args,
                args,
                has_parens,
                ..
            } => CallParts {
                receiver,
                method,
                type_args: method_type_args,
                args,
                has_parens: *has_parens,
            },
            other => panic!("expected a call with a receiver, got {other:?}"),
        }
    }

    /// Reads `source` as one expression that must be a call with a receiver
    /// and report nothing. The parser holds the interner afterwards.
    fn read_call(interner: Interner, source: &str) -> (Parser, Spanned<Expr>) {
        let (parser, expr) = run_with(interner, source);
        assert!(
            parser.diagnostics.is_empty(),
            "{source:?}: {:?}",
            messages(&parser)
        );
        let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
        call_of(&expr.0);
        (parser, expr)
    }

    /// What a parse read and left, taken out of a worker thread.
    struct Bounded {
        expr: Option<Spanned<Expr>>,
        messages: Vec<String>,
        next: Option<String>,
        interner: Interner,
    }

    /// Like `run_with`, in a worker thread, so that a parser that panics or
    /// never returns fails the test with its own message.
    fn run_bounded(interner: Interner, source: &str) -> Bounded {
        let (sender, receiver) = std::sync::mpsc::channel();
        let owned = source.to_string();
        std::thread::spawn(move || {
            let outcome = std::panic::catch_unwind(move || {
                let (parser, expr) = run_with(interner, &owned);
                Bounded {
                    expr,
                    messages: messages(&parser).iter().map(|m| m.to_string()).collect(),
                    next: next_text(&parser).map(str::to_string),
                    interner: parser.interner,
                }
            });
            let _ = sender.send(outcome.map_err(|_| ()));
        });
        match receiver.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Ok(bounded)) => bounded,
            Ok(Err(())) => panic!("the parser panicked on {source:?}"),
            Err(_) => panic!("the parser did not finish on {source:?}"),
        }
    }

    #[test]
    fn test_a_field_access_reads_its_receiver_and_its_name() {
        let source = "x.y";
        let (mut parser, expr) = read_call(Interner::new(), source);
        let x = parser.interner.intern("x");
        let y = parser.interner.intern("y");
        let call = call_of(&expr.0);
        assert!(matches!(call.receiver.0, Expr::Ident(name) if name == x));
        assert_eq!(&source[call.receiver.1.clone()], "x");
        assert_eq!(call.method.0, y);
        assert_eq!(&source[call.method.1.clone()], "y");
        assert!(call.args.is_empty());
        assert!(call.type_args.is_empty());
        assert_eq!(&source[expr.1.clone()], "x.y");
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_field_access_has_no_parentheses() {
        let (_, expr) = read_call(Interner::new(), "x.y");
        assert!(!call_of(&expr.0).has_parens);
    }

    #[test]
    fn test_a_method_call_without_arguments_is_read() {
        let source = "x.y()";
        let (mut parser, expr) = read_call(Interner::new(), source);
        let y = parser.interner.intern("y");
        let call = call_of(&expr.0);
        assert_eq!(call.method.0, y);
        assert!(call.args.is_empty());
        assert!(call.has_parens);
        assert_eq!(&source[expr.1.clone()], "x.y()");
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_method_call_reads_one_argument() {
        let mut interner = Interner::new();
        for (source, argument) in [
            ("x.y(1)", "1"),
            ("x.y(\"s\")", "\"s\""),
            ("x.y([1, 2])", "[1, 2]"),
            ("x.y((1))", "(1)"),
            ("x.y(z)", "z"),
            ("x.y(\n1\n)", "1"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(call.args.len(), 1, "{source:?}");
            assert_eq!(&source[call.args[0].1.clone()], argument, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_method_call_with_an_argument_has_parentheses() {
        let (_, expr) = read_call(Interner::new(), "x.y(1)");
        assert!(call_of(&expr.0).has_parens);
    }

    #[test]
    fn test_an_argument_may_be_a_call_itself() {
        let mut interner = Interner::new();
        for (source, argument) in [("x.y(z.w)", "z.w"), ("x.y(z.w(1))", "z.w(1)")] {
            let (mut parser, expr) = read_call(interner, source);
            let z = parser.interner.intern("z");
            let call = call_of(&expr.0);
            assert_eq!(call.args.len(), 1, "{source:?}");
            assert_eq!(&source[call.args[0].1.clone()], argument, "{source:?}");
            let inner = call_of(&call.args[0].0);
            assert!(
                matches!(inner.receiver.0, Expr::Ident(name) if name == z),
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_chain_of_field_accesses_nests_to_the_left() {
        let source = "x.y.z";
        let (mut parser, expr) = read_call(Interner::new(), source);
        let x = parser.interner.intern("x");
        let y = parser.interner.intern("y");
        let z = parser.interner.intern("z");
        let outer = call_of(&expr.0);
        assert_eq!(outer.method.0, z);
        assert_eq!(&source[outer.receiver.1.clone()], "x.y");
        assert_eq!(&source[expr.1.clone()], "x.y.z");
        let inner = call_of(&outer.receiver.0);
        assert_eq!(inner.method.0, y);
        assert!(matches!(inner.receiver.0, Expr::Ident(name) if name == x));
        assert_eq!(&source[inner.receiver.1.clone()], "x");
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_chain_may_mix_calls_and_field_accesses() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x.y().z", "x.y()"),
            ("x.y(1).z(2)", "x.y(1)"),
            ("x.y.z()", "x.y"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            call_of(&outer.receiver.0);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_parts_of_a_call_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for source in ["x . y", "x.\ny", "x\n.y", "x.y\n.z", "x.y(\n1\n)"] {
            let (parser, expr) = read_call(interner, source);
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_call_reads_its_method_type_arguments() {
        let mut interner = Interner::new();
        for (source, argument_count) in [("x.y<T>()", 0), ("x.y<T>(1)", 1)] {
            let (parser, expr) = read_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(call.type_args.len(), 1, "{source:?}");
            assert_eq!(&source[call.type_args[0].1.clone()], "T", "{source:?}");
            assert_eq!(call.args.len(), argument_count, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_call_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x.y z", "x.y", Some("z")),
            ("x.y = 1", "x.y", Some("=")),
            ("x.y(1) z", "x.y(1)", Some("z")),
            ("x.y()()", "x.y()", Some("(")),
            ("x.y.z w", "x.y.z", Some("w")),
            ("x.y // c", "x.y", None),
        ] {
            let (parser, expr) = read_call(interner, source);
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    // The statement loop skips the newlines between expressions, so this
    // runs the module parser and not `parse_expression` alone.
    #[test]
    fn test_a_call_followed_by_a_newline_and_another_expression_is_two_statements() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            ("x.y\nz", vec!["expr", "expr"]),
            ("x.y(1)\nz", vec!["expr", "expr"]),
            ("x.y()\nz", vec!["expr", "expr"]),
            ("x.y\n\nz", vec!["expr", "expr"]),
            ("x.y.z\nw", vec!["expr", "expr"]),
            ("x.y\n.z\nw", vec!["expr", "expr"]),
            ("x.y\nz.w\nv", vec!["expr", "expr", "expr"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), kinds, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_missing_name_after_a_dot_is_reported_and_the_receiver_kept() {
        let mut interner = Interner::new();
        for (source, next) in [
            ("x.", None),
            ("x.1", Some("1")),
            ("x.(", Some("(")),
            ("x.class", Some("class")),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(
                result.messages,
                ["expected method call or field expression"],
                "{source:?}"
            );
            let (expr, span) = result.expr.expect(source);
            assert!(matches!(expr, Expr::Ident(_)), "{source:?}");
            assert_eq!(&source[span], "x", "{source:?}");
            assert_eq!(result.next.as_deref(), next, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_dot_with_no_name_after_a_chain_keeps_the_chain() {
        let source = "x.y.";
        let result = run_bounded(Interner::new(), source);
        assert_eq!(
            result.messages,
            ["expected method call or field expression"]
        );
        let (expr, span) = result.expr.expect(source);
        call_of(&expr);
        assert_eq!(&source[span], "x.y");
    }

    #[test]
    fn test_an_unclosed_argument_list_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for (source, argument_count) in [("x.y(", 0), ("x.y(1", 1)] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected ')'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(call_of(&expr).args.len(), argument_count, "{source:?}");
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_type_argument_list_is_reported_and_the_call_kept() {
        let source = "x.y<T";
        let result = run_bounded(Interner::new(), source);
        assert_eq!(result.messages, ["expected '>'"]);
        let (expr, span) = result.expr.expect(source);
        assert_eq!(call_of(&expr).type_args.len(), 1);
        assert_eq!(&source[span], source);
    }

    #[test]
    fn test_an_empty_type_argument_list_is_reported() {
        let result = run_bounded(Interner::new(), "x.y<>()");
        assert!(!result.messages.is_empty());
        assert!(result.expr.is_some());
    }

    #[test]
    fn test_every_cut_of_a_call_chain_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "x.y(1).z(2)\na.b.c<T>()\nd.e(f.g(h))\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = run_bounded(interner, cut);
                if let Some((_, span)) = &result.expr {
                    assert!(span.start <= span.end && span.end <= cut.len(), "{cut:?}");
                    let _ = &cut[span.clone()];
                }
                interner = result.interner;
            }
        }
    }

    // ---- Direct calls ----
    //
    // `x(args)` and `x<T>(args)` have no receiver. Like the method calls above,
    // these tests leave out more than one type argument, because the parser
    // does not read it yet.

    /// The parts of a call that has no receiver.
    struct DirectParts<'a> {
        method: &'a Spanned<SymbolId>,
        type_args: &'a [Spanned<SymbolId>],
        args: &'a [Spanned<Expr>],
        has_parens: bool,
    }

    fn direct_of(expr: &Expr) -> DirectParts<'_> {
        match expr {
            Expr::Call {
                receiver: None,
                method,
                method_type_args,
                args,
                has_parens,
                ..
            } => DirectParts {
                method,
                type_args: method_type_args,
                args,
                has_parens: *has_parens,
            },
            other => panic!("expected a call with no receiver, got {other:?}"),
        }
    }

    /// Reads `source` as one expression that must be a call with no receiver
    /// and report nothing. The parser holds the interner afterwards.
    fn read_direct(interner: Interner, source: &str) -> (Parser, Spanned<Expr>) {
        let (parser, expr) = run_with(interner, source);
        assert!(
            parser.diagnostics.is_empty(),
            "{source:?}: {:?}",
            messages(&parser)
        );
        let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
        direct_of(&expr.0);
        (parser, expr)
    }

    #[test]
    fn test_a_direct_call_without_arguments_is_read() {
        let source = "x()";
        let (mut parser, expr) = read_direct(Interner::new(), source);
        let x = parser.interner.intern("x");
        let call = direct_of(&expr.0);
        assert_eq!(call.method.0, x);
        assert_eq!(&source[call.method.1.clone()], "x");
        assert!(call.args.is_empty());
        assert!(call.type_args.is_empty());
        assert!(call.has_parens);
        assert_eq!(&source[expr.1.clone()], "x()");
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_direct_call_reads_one_argument() {
        let mut interner = Interner::new();
        for (source, argument) in [
            ("x(1)", "1"),
            ("x(\"s\")", "\"s\""),
            ("x([1, 2])", "[1, 2]"),
            ("x((1))", "(1)"),
            ("x(y)", "y"),
            ("x(\n1\n)", "1"),
        ] {
            let (parser, expr) = read_direct(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(call.args.len(), 1, "{source:?}");
            assert_eq!(&source[call.args[0].1.clone()], argument, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_direct_call_may_have_spaces_before_and_inside_its_parentheses() {
        let mut interner = Interner::new();
        for source in ["x ()", "x (1)", "x( 1 )", "x (\n1\n)"] {
            let (parser, expr) = read_direct(interner, source);
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_argument_of_a_direct_call_may_be_a_call_itself() {
        let mut interner = Interner::new();
        for (source, argument) in [
            ("x(y(1))", "y(1)"),
            ("x(y.z)", "y.z"),
            ("x(y.z(1))", "y.z(1)"),
            ("x(y<U32>(1))", "y<U32>(1)"),
        ] {
            let (parser, expr) = read_direct(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(call.args.len(), 1, "{source:?}");
            assert_eq!(&source[call.args[0].1.clone()], argument, "{source:?}");
            assert!(matches!(call.args[0].0, Expr::Call { .. }), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_direct_call_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x().y", "x()"),
            ("x(1).y(2)", "x(1)"),
            ("x().y().z", "x().y()"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_direct_call_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x() z", "x()", Some("z")),
            ("x(1) z", "x(1)", Some("z")),
            ("x() = 1", "x()", Some("=")),
            ("x<U32>() z", "x<U32>()", Some("z")),
            ("x(1) // c", "x(1)", None),
        ] {
            let (parser, expr) = read_direct(interner, source);
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    // The statement loop skips the newlines between expressions, so this
    // runs the module parser and not `parse_expression` alone.
    #[test]
    fn test_a_direct_call_followed_by_a_newline_and_another_expression_is_two_statements() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            ("x()\ny", vec!["expr", "expr"]),
            ("x(1)\ny", vec!["expr", "expr"]),
            ("x<U32>(1)\ny", vec!["expr", "expr"]),
            ("x()\n\ny", vec!["expr", "expr"]),
            ("x()\ny()\nz", vec!["expr", "expr", "expr"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), kinds, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_argument_list_of_a_direct_call_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for (source, argument_count) in [("x(", 0), ("x(1", 1)] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected ')'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(direct_of(&expr).args.len(), argument_count, "{source:?}");
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_generic_call_reads_its_type_argument() {
        let mut interner = Interner::new();
        for (source, argument_count) in [("x<U32>()", 0), ("x<U32>(1)", 1), ("x<U32>(y)", 1)] {
            let (parser, expr) = read_direct(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(call.type_args.len(), 1, "{source:?}");
            assert_eq!(&source[call.type_args[0].1.clone()], "U32", "{source:?}");
            assert_eq!(&source[call.method.1.clone()], "x", "{source:?}");
            assert_eq!(call.args.len(), argument_count, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_generic_call_may_have_spaces_around_its_type_arguments() {
        let mut interner = Interner::new();
        for source in ["x <U32> ()", "x< U32 >()", "x <U32> (1)", "x< U32 >(1)"] {
            let (parser, expr) = read_direct(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(call.type_args.len(), 1, "{source:?}");
            assert_eq!(&source[call.type_args[0].1.clone()], "U32", "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_generic_call_may_be_an_argument_of_a_generic_call() {
        let source = "x<U32>(y<U32>(1))";
        let (_, expr) = read_direct(Interner::new(), source);
        let outer = direct_of(&expr.0);
        assert_eq!(outer.type_args.len(), 1);
        assert_eq!(outer.args.len(), 1);
        assert_eq!(&source[outer.args[0].1.clone()], "y<U32>(1)");
        let inner = direct_of(&outer.args[0].0);
        assert_eq!(inner.type_args.len(), 1);
        assert_eq!(inner.args.len(), 1);
    }

    #[test]
    fn test_a_generic_call_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [("x<U32>().y", "x<U32>()"), ("x<U32>(1).y(2)", "x<U32>(1)")] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_unclosed_generic_call_is_reported() {
        let mut interner = Interner::new();
        for (source, message) in [
            ("x<U32", "expected '>'"),
            ("x<U32>(", "expected ')'"),
            ("x<U32>(1", "expected ')'"),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, [message], "{source:?}");
            assert!(result.expr.is_some(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_generic_call_keeps_its_type_argument_and_arguments() {
        let mut interner = Interner::new();
        for (source, argument_count) in [("x<U32>(", 0), ("x<U32>(1", 1)] {
            let result = run_bounded(interner, source);
            let (expr, span) = result.expr.expect(source);
            let call = direct_of(&expr);
            assert_eq!(call.type_args.len(), 1, "{source:?}");
            assert_eq!(call.args.len(), argument_count, "{source:?}");
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_empty_type_argument_list_of_a_direct_call_is_reported() {
        let result = run_bounded(Interner::new(), "x<>()");
        assert!(!result.messages.is_empty());
        assert!(result.expr.is_some());
    }

    #[test]
    fn test_every_cut_of_a_direct_call_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "x()\nx(1)\ny<U32>(z)\nw(x(1))\nv<U32>(u<U32>())\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = run_bounded(interner, cut);
                if let Some((_, span)) = &result.expr {
                    assert!(span.start <= span.end && span.end <= cut.len(), "{cut:?}");
                    let _ = &cut[span.clone()];
                }
                interner = result.interner;
            }
        }
    }

    // ---- Calls with several arguments ----

    /// The source text of each argument.
    fn argument_texts<'a>(source: &'a str, args: &[Spanned<Expr>]) -> Vec<&'a str> {
        args.iter().map(|arg| &source[arg.1.clone()]).collect()
    }

    fn args_of(expr: &Expr) -> &[Spanned<Expr>] {
        match expr {
            Expr::Call { args, .. } => args,
            other => panic!("expected a call, got {other:?}"),
        }
    }

    /// Reads `source` as one call that reports nothing, covers all of
    /// `source` and leaves nothing after it.
    fn read_whole_call(interner: Interner, source: &str) -> (Parser, Spanned<Expr>) {
        let (parser, expr) = run_with(interner, source);
        assert!(
            parser.diagnostics.is_empty(),
            "{source:?}: {:?}",
            messages(&parser)
        );
        let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
        assert!(
            matches!(expr.0, Expr::Call { .. }),
            "{source:?}: {:?}",
            expr.0
        );
        assert_eq!(&source[expr.1.clone()], source, "{source:?}");
        assert_eq!(next_text(&parser), None, "{source:?}");
        (parser, expr)
    }

    #[test]
    fn test_a_direct_call_reads_several_arguments() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(1, 2)", vec!["1", "2"]),
            ("x(1,2)", vec!["1", "2"]),
            ("x(1 , 2)", vec!["1", "2"]),
            ("x(a, b, c)", vec!["a", "b", "c"]),
            ("x(1, 2, 3, 4, 5)", vec!["1", "2", "3", "4", "5"]),
            (
                "x(\"s\", [1, 2], (3), y)",
                vec!["\"s\"", "[1, 2]", "(3)", "y"],
            ),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_method_call_reads_several_arguments() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x.y(1, 2)", vec!["1", "2"]),
            ("x.y(1,2)", vec!["1", "2"]),
            ("x.y(a, b, c)", vec!["a", "b", "c"]),
            (
                "x.y(\"s\", [1, 2], (3), z)",
                vec!["\"s\"", "[1, 2]", "(3)", "z"],
            ),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_generic_call_reads_several_arguments() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x<U32>(1, 2)", vec!["1", "2"]),
            ("x<U32>(a, b, c)", vec!["a", "b", "c"]),
            ("x.y<U32>(1, 2)", vec!["1", "2"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let Expr::Call {
                method_type_args,
                args,
                ..
            } = &expr.0
            else {
                unreachable!()
            };
            assert_eq!(method_type_args.len(), 1, "{source:?}");
            assert_eq!(argument_texts(source, args), arguments, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_arguments_of_a_call_keep_their_order() {
        for source in ["x(a, b, c)", "x.y(a, b, c)"] {
            let (mut parser, expr) = read_whole_call(Interner::new(), source);
            let names = ["a", "b", "c"].map(|name| parser.interner.intern(name));
            let args = args_of(&expr.0);
            assert_eq!(args.len(), 3, "{source:?}");
            for (arg, name) in args.iter().zip(names) {
                assert!(
                    matches!(arg.0, Expr::Ident(read) if read == name),
                    "{source:?}: {:?}",
                    arg.0
                );
            }
        }
    }

    #[test]
    fn test_the_arguments_of_a_call_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for source in [
            "x(1,\n2)",
            "x(\n1,\n2\n)",
            "x(1, 2\n)",
            "x.y(1,\n2)",
            "x.y(\n1,\n2\n)",
            "x.y(1, 2\n)",
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            assert_eq!(args_of(&expr.0).len(), 2, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_argument_that_is_a_call_does_not_take_the_arguments_after_it() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(y(1), z(2))", vec!["y(1)", "z(2)"]),
            ("x(y.z, w.v(1))", vec!["y.z", "w.v(1)"]),
            ("x(y<U32>(1), z)", vec!["y<U32>(1)", "z"]),
            ("x(y(1, 2), z(3, 4))", vec!["y(1, 2)", "z(3, 4)"]),
            ("x.y(a(1), b.c(2))", vec!["a(1)", "b.c(2)"]),
            ("x.y(a(1, 2), b(3, 4))", vec!["a(1, 2)", "b(3, 4)"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            assert_eq!(
                argument_texts(source, args_of(&expr.0)),
                arguments,
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_call_with_several_arguments_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x(1, 2) z", "x(1, 2)", Some("z")),
            ("x.y(1, 2) z", "x.y(1, 2)", Some("z")),
            ("x<U32>(1, 2) z", "x<U32>(1, 2)", Some("z")),
            ("x(1, 2) = 3", "x(1, 2)", Some("=")),
            ("x(1, 2) // c", "x(1, 2)", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_call_with_several_arguments_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x(1, 2).y", "x(1, 2)"),
            ("x(1, 2).y(3, 4)", "x(1, 2)"),
            ("x.y(1, 2).z", "x.y(1, 2)"),
            ("x(1, 2).y(3, 4).z", "x(1, 2).y(3, 4)"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // The statement loop skips the newlines between expressions, so this
    // runs the module parser and not `parse_expression` alone.
    #[test]
    fn test_a_call_with_several_arguments_followed_by_a_newline_is_two_statements() {
        let mut interner = Interner::new();
        for source in [
            "x(1, 2)\ny",
            "x.y(1, 2)\nz",
            "x<U32>(1, 2)\ny",
            "x(1,\n2)\ny",
            "x(1, 2)\ny(3, 4)\nz",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let kinds = statement_kinds(&result);
            assert!(
                kinds.len() >= 2 && kinds.iter().all(|k| *k == "expr"),
                "{source:?}: {kinds:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_argument_list_with_several_arguments_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(1,", vec!["1"]),
            ("x(1, 2", vec!["1", "2"]),
            ("x(1, 2,", vec!["1", "2"]),
            ("x.y(1,", vec!["1"]),
            ("x.y(1, 2", vec!["1", "2"]),
            ("x<U32>(1,", vec!["1"]),
            ("x<U32>(1, 2", vec!["1", "2"]),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected ')'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(
                argument_texts(source, args_of(&expr)),
                arguments,
                "{source:?}"
            );
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_two_arguments_with_no_comma_between_them_are_reported() {
        let mut interner = Interner::new();
        for (source, read) in [("x(1 2)", "x(1"), ("x.y(1 2)", "x.y(1")] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected ')'"], "{source:?}");
            assert_eq!(result.next.as_deref(), Some("2"), "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(argument_texts(source, args_of(&expr)), ["1"], "{source:?}");
            assert_eq!(&source[span], read, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_second_comma_in_a_row_is_reported_and_the_arguments_around_it_kept() {
        let mut interner = Interner::new();
        for source in ["x(1,,2)", "x.y(1,,2)"] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected expression"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(
                argument_texts(source, args_of(&expr)),
                ["1", "2"],
                "{source:?}"
            );
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    // One comma may follow the last argument. It adds no argument, and the
    // span of the call includes it.

    #[test]
    fn test_a_direct_call_accepts_a_trailing_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(1,)", vec!["1"]),
            ("x(1, )", vec!["1"]),
            ("x(1,\n)", vec!["1"]),
            ("x(1, \n )", vec!["1"]),
            ("x(1, 2,)", vec!["1", "2"]),
            ("x(a, b, c,)", vec!["a", "b", "c"]),
            ("x(1,\n2,\n)", vec!["1", "2"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_method_call_accepts_a_trailing_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x.y(1,)", vec!["1"]),
            ("x.y(1, )", vec!["1"]),
            ("x.y(1,\n)", vec!["1"]),
            ("x.y(1, 2,)", vec!["1", "2"]),
            ("x.y(a, b, c,)", vec!["a", "b", "c"]),
            ("x.y(1,\n2,\n)", vec!["1", "2"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_generic_call_accepts_a_trailing_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x<U32>(1,)", vec!["1"]),
            ("x<U32>(1, 2,)", vec!["1", "2"]),
            ("x.y<U32>(1,)", vec!["1"]),
            ("x.y<U32>(1, 2,)", vec!["1", "2"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let Expr::Call {
                method_type_args,
                args,
                ..
            } = &expr.0
            else {
                unreachable!()
            };
            assert_eq!(method_type_args.len(), 1, "{source:?}");
            assert_eq!(argument_texts(source, args), arguments, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_argument_that_is_a_call_or_a_list_may_have_its_own_trailing_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(y(1,), z(2,),)", vec!["y(1,)", "z(2,)"]),
            ("x.y(a(1,), b.c(2,),)", vec!["a(1,)", "b.c(2,)"]),
            ("x([1,],)", vec!["[1,]"]),
            ("x([1, 2],)", vec!["[1, 2]"]),
            ("x(\"s\",)", vec!["\"s\""]),
            ("x((1),)", vec!["(1)"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            assert_eq!(
                argument_texts(source, args_of(&expr.0)),
                arguments,
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_call_with_a_trailing_comma_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x(1,) z", "x(1,)", Some("z")),
            ("x.y(1,) z", "x.y(1,)", Some("z")),
            ("x<U32>(1,) z", "x<U32>(1,)", Some("z")),
            ("x(1,) // c", "x(1,)", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_call_with_a_trailing_comma_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x(1,).y", "x(1,)"),
            ("x(1, 2,).y(3,)", "x(1, 2,)"),
            ("x.y(1,).z", "x.y(1,)"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // Runs the module parser, as the newline tests above do.
    #[test]
    fn test_a_call_with_a_trailing_comma_followed_by_a_newline_is_two_statements() {
        let mut interner = Interner::new();
        for source in ["x(1,)\ny", "x.y(1, 2,)\nz", "x(1,\n)\ny", "x<U32>(1,)\ny"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "expr"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_second_trailing_comma_is_reported_and_the_arguments_before_it_kept() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(1,,)", vec!["1"]),
            ("x.y(1,,)", vec!["1"]),
            ("x(1, 2,,)", vec!["1", "2"]),
            ("x(1,,2,)", vec!["1", "2"]),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected expression"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(
                argument_texts(source, args_of(&expr)),
                arguments,
                "{source:?}"
            );
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    // One comma may come before the first argument. It adds no argument, and
    // a comma with nothing else in the parentheses is an empty argument list.

    #[test]
    fn test_a_direct_call_accepts_a_leading_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(,1)", vec!["1"]),
            ("x(, 1)", vec!["1"]),
            ("x( ,1)", vec!["1"]),
            ("x(\n,1)", vec!["1"]),
            ("x(,\n1)", vec!["1"]),
            ("x(,1, 2)", vec!["1", "2"]),
            ("x(,a, b, c)", vec!["a", "b", "c"]),
            ("x(,1,)", vec!["1"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_method_call_accepts_a_leading_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x.y(,1)", vec!["1"]),
            ("x.y(, 1)", vec!["1"]),
            ("x.y(\n,1)", vec!["1"]),
            ("x.y(,1, 2)", vec!["1", "2"]),
            ("x.y(,a, b, c)", vec!["a", "b", "c"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert!(call.has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_generic_call_accepts_a_leading_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x<U32>(,1)", vec!["1"]),
            ("x<U32>(,1, 2)", vec!["1", "2"]),
            ("x.y<U32>(,1)", vec!["1"]),
            ("x.y<U32>(,1, 2)", vec!["1", "2"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let Expr::Call {
                method_type_args,
                args,
                ..
            } = &expr.0
            else {
                unreachable!()
            };
            assert_eq!(method_type_args.len(), 1, "{source:?}");
            assert_eq!(argument_texts(source, args), arguments, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_lone_comma_in_the_parentheses_of_a_call_is_an_empty_argument_list() {
        let mut interner = Interner::new();
        for source in [
            "x(,)",
            "x(, )",
            "x(,\n)",
            "x.y(,)",
            "x.y(, )",
            "x<U32>(,)",
            "x.y<U32>(,)",
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let args = args_of(&expr.0);
            assert!(args.is_empty(), "{source:?}: {}", args.len());
            let Expr::Call { has_parens, .. } = &expr.0 else {
                unreachable!()
            };
            assert!(*has_parens, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_argument_that_is_a_call_may_have_its_own_leading_comma() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(y(,1), z(,2))", vec!["y(,1)", "z(,2)"]),
            ("x.y(a(,1), b.c(,2))", vec!["a(,1)", "b.c(,2)"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            assert_eq!(
                argument_texts(source, args_of(&expr.0)),
                arguments,
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_call_with_a_leading_comma_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x(,1) z", "x(,1)", Some("z")),
            ("x.y(,1) z", "x.y(,1)", Some("z")),
            ("x<U32>(,1) z", "x<U32>(,1)", Some("z")),
            ("x(,) z", "x(,)", Some("z")),
            ("x(,1) // c", "x(,1)", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_call_with_a_leading_comma_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x(,1).y", "x(,1)"),
            ("x(,1, 2).y(,3)", "x(,1, 2)"),
            ("x.y(,1).z", "x.y(,1)"),
            ("x(,).y", "x(,)"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // Runs the module parser, as the newline tests above do.
    #[test]
    fn test_a_call_with_a_leading_comma_followed_by_a_newline_is_two_statements() {
        let mut interner = Interner::new();
        for source in ["x(,1)\ny", "x.y(,1, 2)\nz", "x(,\n1)\ny", "x(,)\ny"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "expr"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_second_leading_comma_is_reported_and_the_arguments_after_it_kept() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(,,1)", vec!["1"]),
            ("x.y(,,1)", vec!["1"]),
            ("x<U32>(,,1)", vec!["1"]),
            ("x(,,1, 2)", vec!["1", "2"]),
            ("x(,,)", vec![]),
            ("x.y(,,)", vec![]),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected expression"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(
                argument_texts(source, args_of(&expr)),
                arguments,
                "{source:?}"
            );
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_argument_list_after_a_leading_comma_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(,", vec![]),
            ("x(,1", vec!["1"]),
            ("x(,1,", vec!["1"]),
            ("x.y(,", vec![]),
            ("x.y(,1", vec!["1"]),
            ("x<U32>(,1", vec!["1"]),
        ] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected ')'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            assert_eq!(
                argument_texts(source, args_of(&expr)),
                arguments,
                "{source:?}"
            );
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_call_with_several_arguments_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "x(1, 2)\nx.y(a, b, c)\nx<U32>(a, b)\nx(y(1, 2), z.w(3, 4))\nx(1,,2)\nx(1,)\nx.y(a, b,)\nx(,1)\nx.y(,a, b)\nx(,,1)\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = run_bounded(interner, cut);
                if let Some((_, span)) = &result.expr {
                    assert!(span.start <= span.end && span.end <= cut.len(), "{cut:?}");
                    let _ = &cut[span.clone()];
                }
                interner = result.interner;
            }
        }
    }

    // ---- Closures and blocks in calls ----
    //
    // A trailing block after a call with a receiver, and a closure as an
    // argument. A trailing block after a direct call, as in `x { }`, is not
    // covered here.

    /// The parameter names and the number of body statements of a closure.
    fn closure_shape<'a>(source: &'a str, closure: &Spanned<Expr>) -> (Vec<&'a str>, usize) {
        match &closure.0 {
            Expr::Closure { params, body } => (
                params
                    .iter()
                    .map(|param| &source[param.1.clone()])
                    .collect(),
                body.len(),
            ),
            other => panic!("expected a closure, got {other:?}"),
        }
    }

    /// The block that follows a call.
    fn block_of(expr: &Expr) -> &Spanned<Expr> {
        match expr {
            Expr::Call {
                block_args: Some(block),
                ..
            } => block,
            other => panic!("expected a call with a block, got {other:?}"),
        }
    }

    #[test]
    fn test_a_method_call_reads_a_trailing_block() {
        let mut interner = Interner::new();
        for (source, has_parens, arguments, type_args) in [
            ("x.y {|| }", false, vec![], 0),
            ("x.y {||}", false, vec![], 0),
            ("x.y{|| }", false, vec![], 0),
            ("x.y() {|| }", true, vec![], 0),
            ("x.y(1) {|| }", true, vec!["1"], 0),
            ("x.y(1, 2) {|| }", true, vec!["1", "2"], 0),
            ("x.y<U32> {|| }", false, vec![], 1),
            ("x.y<U32>(1) {|| }", true, vec!["1"], 1),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = call_of(&expr.0);
            assert_eq!(call.has_parens, has_parens, "{source:?}");
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert_eq!(call.type_args.len(), type_args, "{source:?}");
            let block = block_of(&expr.0);
            assert_eq!(closure_shape(source, block), (vec![], 0), "{source:?}");
            assert_eq!(
                &source[block.1.clone()],
                &source[source.find('{').unwrap()..],
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_body_of_a_trailing_block_is_read_statement_by_statement() {
        let mut interner = Interner::new();
        for (source, statements) in [
            ("x.y {|| 1 }", 1),
            ("x.y {||\n 1\n 2\n}", 2),
            ("x.y {|| let a = 1\n a }", 2),
            ("x.y {|| 1\n2 }", 2),
            ("x.y {||\n}", 0),
            ("x.y {|| x.z {|| } }", 1),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let (params, count) = closure_shape(source, block_of(&expr.0));
            assert!(params.is_empty(), "{source:?}");
            assert_eq!(count, statements, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_trailing_block_reads_its_parameters() {
        let mut interner = Interner::new();
        for (source, params, statements) in [
            ("x.y { |a| a }", vec!["a"], 1),
            ("x.y { |a, b| a }", vec!["a", "b"], 1),
            ("x.y { |a, b, c| a }", vec!["a", "b", "c"], 1),
            ("x.y(1) { |a| a }", vec!["a"], 1),
            ("x.y(1, 2) { |a, b| a }", vec!["a", "b"], 1),
            ("x.y<U32>(1) { |a| a }", vec!["a"], 1),
            ("x.y { |a|\n a\n}", vec!["a"], 1),
            ("x.y { |a, b|\n a\n b\n}", vec!["a", "b"], 2),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let shape = closure_shape(source, block_of(&expr.0));
            assert_eq!(shape, (params, statements), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_parameters_of_a_trailing_block_are_interned_in_order() {
        let source = "x.y { |a, b| a }";
        let (mut parser, expr) = read_whole_call(Interner::new(), source);
        let a = parser.interner.intern("a");
        let b = parser.interner.intern("b");
        match &block_of(&expr.0).0 {
            Expr::Closure { params, .. } => {
                let names: Vec<SymbolId> = params.iter().map(|param| param.0).collect();
                assert_eq!(names, [a, b]);
            }
            other => panic!("expected a closure, got {other:?}"),
        }
    }

    #[test]
    fn test_the_text_after_a_trailing_block_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x.y {|| } z", "x.y {|| }", Some("z")),
            ("x.y(1) {|| } z", "x.y(1) {|| }", Some("z")),
            ("x.y {|| } // c", "x.y {|| }", None),
            ("x.y { |a| a } z", "x.y { |a| a }", Some("z")),
            ("x.y(1) { |a| a } z", "x.y(1) { |a| a }", Some("z")),
            ("x.y { |a| a } // c", "x.y { |a| a }", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_span_of_a_call_with_a_trailing_block_ends_at_the_closing_brace() {
        let mut interner = Interner::new();
        for (source, read) in [
            ("x.y {|| }\nz", "x.y {|| }"),
            ("x.y(1) {|| }\nz", "x.y(1) {|| }"),
            ("x.y {||\n1\n}\nz", "x.y {||\n1\n}"),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), Some("z"), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_call_with_a_trailing_block_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x.y {|| }.z", "x.y {|| }"),
            ("x.y(1) {|| }.z(2)", "x.y(1) {|| }"),
            ("x.y {|| }.z {|| }", "x.y {|| }"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // Runs the module parser, as the newline tests above do.
    #[test]
    fn test_a_call_with_a_trailing_block_followed_by_a_newline_is_two_statements() {
        let mut interner = Interner::new();
        for source in [
            "x.y {|| }\nz",
            "x.y(1) {|| }\nz",
            "x.y {|| 1\n2 }\nz",
            "x.y {|| }\nx.z {|| }",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "expr"], "{source:?}");
            interner = result.interner;
        }
    }

    // A `{` that starts a statement is a block statement, so a block must
    // start on the line of the call to belong to it.
    #[test]
    fn test_a_brace_on_the_line_after_a_call_starts_a_block_statement() {
        let mut interner = Interner::new();
        for source in ["x.y\n{ }", "x.y(1)\n{ }", "x.y\n{ 1 }"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "block"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_closure_may_be_an_argument_of_a_call() {
        let mut interner = Interner::new();
        for (source, index, params, statements) in [
            ("x.y({ |a| a })", 0, vec!["a"], 1),
            ("x.y(1, { |a| a })", 1, vec!["a"], 1),
            ("x.y({ |a| a }, 1)", 0, vec!["a"], 1),
            ("x.y({ |a, b| a })", 0, vec!["a", "b"], 1),
            ("x({ |a| a })", 0, vec!["a"], 1),
            ("x.y({|| 1 })", 0, vec![], 1),
            ("x({|| 1 })", 0, vec![], 1),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            assert!(
                matches!(
                    expr.0,
                    Expr::Call {
                        block_args: None,
                        ..
                    }
                ),
                "{source:?}"
            );
            let args = args_of(&expr.0);
            let shape = closure_shape(source, &args[index]);
            assert_eq!(shape, (params, statements), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_unclosed_trailing_block_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for source in ["x.y {||", "x.y {|| 1", "x.y(1) {||"] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected '}'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            block_of(&expr);
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_call_with_a_block_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "x.y {|| }\nx.y(1) { |a| a }\nx.y { |a, b|\n a\n b\n}\nx.y({ |a| a })\nx.y {|| x.z {|| } }\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = run_bounded(interner, cut);
                if let Some((_, span)) = &result.expr {
                    assert!(span.start <= span.end && span.end <= cut.len(), "{cut:?}");
                    let _ = &cut[span.clone()];
                }
                interner = result.interner;
            }
        }
    }

    // ---- Trailing blocks after a direct call ----
    //
    // `x {|| }`, `x(1) { |a| a }` and `x<U32>(1) {|| }` have no receiver. A
    // block starts with a pipe, so `{||` is a block with no parameters.

    #[test]
    fn test_a_direct_call_reads_a_trailing_block() {
        let mut interner = Interner::new();
        for (source, has_parens, arguments, type_args) in [
            ("x {|| }", false, vec![], 0),
            ("x {||}", false, vec![], 0),
            ("x{|| }", false, vec![], 0),
            ("x() {|| }", true, vec![], 0),
            ("x(1) {|| }", true, vec!["1"], 0),
            ("x(1, 2) {|| }", true, vec!["1", "2"], 0),
            ("x<U32> {|| }", false, vec![], 1),
            ("x<U32>(1) {|| }", true, vec!["1"], 1),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let call = direct_of(&expr.0);
            assert_eq!(&source[call.method.1.clone()], "x", "{source:?}");
            assert_eq!(call.has_parens, has_parens, "{source:?}");
            assert_eq!(argument_texts(source, call.args), arguments, "{source:?}");
            assert_eq!(call.type_args.len(), type_args, "{source:?}");
            let block = block_of(&expr.0);
            assert_eq!(closure_shape(source, block), (vec![], 0), "{source:?}");
            assert_eq!(
                &source[block.1.clone()],
                &source[source.find('{').unwrap()..],
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_body_of_a_direct_calls_trailing_block_is_read_statement_by_statement() {
        let mut interner = Interner::new();
        for (source, statements) in [
            ("x {|| 1 }", 1),
            ("x {||\n 1\n 2\n}", 2),
            ("x {|| let a = 1\n a }", 2),
            ("x {|| 1\n2 }", 2),
            ("x {||\n}", 0),
            ("x {|| x {|| } }", 1),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            direct_of(&expr.0);
            let (params, count) = closure_shape(source, block_of(&expr.0));
            assert!(params.is_empty(), "{source:?}");
            assert_eq!(count, statements, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_direct_calls_trailing_block_reads_its_parameters() {
        let mut interner = Interner::new();
        for (source, params, statements) in [
            ("x { |a| a }", vec!["a"], 1),
            ("x { |a, b| a }", vec!["a", "b"], 1),
            ("x { |a, b, c| a }", vec!["a", "b", "c"], 1),
            ("x(1) { |a| a }", vec!["a"], 1),
            ("x(1, 2) { |a, b| a }", vec!["a", "b"], 1),
            ("x<U32> { |a| a }", vec!["a"], 1),
            ("x<U32>(1) { |a| a }", vec!["a"], 1),
            ("x { |a|\n a\n}", vec!["a"], 1),
            ("x { |a, b|\n a\n b\n}", vec!["a", "b"], 2),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            direct_of(&expr.0);
            let shape = closure_shape(source, block_of(&expr.0));
            assert_eq!(shape, (params, statements), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_text_after_a_direct_calls_trailing_block_is_left_unread() {
        let mut interner = Interner::new();
        for (source, read, next) in [
            ("x {|| } z", "x {|| }", Some("z")),
            ("x(1) {|| } z", "x(1) {|| }", Some("z")),
            ("x<U32> {|| } z", "x<U32> {|| }", Some("z")),
            ("x { |a| a } z", "x { |a| a }", Some("z")),
            ("x {|| } // c", "x {|| }", None),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), next, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_span_of_a_direct_call_with_a_trailing_block_ends_at_the_closing_brace() {
        let mut interner = Interner::new();
        for (source, read) in [
            ("x {|| }\nz", "x {|| }"),
            ("x(1) {|| }\nz", "x(1) {|| }"),
            ("x {||\n1\n}\nz", "x {||\n1\n}"),
        ] {
            let (parser, expr) = run_with(interner, source);
            assert!(
                parser.diagnostics.is_empty(),
                "{source:?}: {:?}",
                messages(&parser)
            );
            let expr = expr.unwrap_or_else(|| panic!("{source:?}: no expression"));
            assert_eq!(&source[expr.1.clone()], read, "{source:?}");
            assert_eq!(next_text(&parser), Some("z"), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_direct_call_with_a_trailing_block_may_start_a_chain() {
        let mut interner = Interner::new();
        for (source, receiver) in [
            ("x {|| }.z", "x {|| }"),
            ("x(1) {|| }.z(2)", "x(1) {|| }"),
            ("x {|| }.z {|| }", "x {|| }"),
        ] {
            let (parser, expr) = read_call(interner, source);
            let outer = call_of(&expr.0);
            assert_eq!(&source[outer.receiver.1.clone()], receiver, "{source:?}");
            assert_eq!(&source[expr.1.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // Runs the module parser, as the newline tests above do.
    #[test]
    fn test_a_direct_call_with_a_trailing_block_followed_by_a_newline_is_two_statements() {
        let mut interner = Interner::new();
        for source in [
            "x {|| }\nz",
            "x(1) {|| }\nz",
            "x {|| 1\n2 }\nz",
            "x {|| }\ny {|| }",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "expr"], "{source:?}");
            interner = result.interner;
        }
    }

    // A `{` that starts a statement is a block statement, so a block must
    // start on the line of the call to belong to it.
    #[test]
    fn test_a_brace_on_the_line_after_a_direct_call_starts_a_block_statement() {
        let mut interner = Interner::new();
        for source in ["x\n{ }", "x(1)\n{ }", "x()\n{ 1 }"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "block"], "{source:?}");
            interner = result.interner;
        }
    }

    // Without a pipe, a `{` is not a block argument.
    #[test]
    fn test_a_brace_without_a_pipe_after_a_direct_call_is_a_block_statement() {
        let mut interner = Interner::new();
        for source in ["x { }", "x() { }", "x(1) { }", "x { 1 }", "x(1) { 1 }"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), ["expr", "block"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_argument_may_be_a_direct_call_with_a_trailing_block() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("x(y {|| })", vec!["y {|| }"]),
            ("x(y { |a| a }, 1)", vec!["y { |a| a }", "1"]),
            ("x(1, y {|| })", vec!["1", "y {|| }"]),
            ("x.y(a {|| }, b)", vec!["a {|| }", "b"]),
        ] {
            let (parser, expr) = read_whole_call(interner, source);
            let args = args_of(&expr.0);
            assert_eq!(argument_texts(source, args), arguments, "{source:?}");
            assert!(
                matches!(
                    args[arguments.iter().position(|a| a.contains('{')).unwrap()].0,
                    Expr::Call {
                        block_args: Some(_),
                        ..
                    }
                ),
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_unclosed_trailing_block_of_a_direct_call_is_reported_and_the_call_kept() {
        let mut interner = Interner::new();
        for source in ["x {||", "x {|| 1", "x(1) {||", "x<U32> {||"] {
            let result = run_bounded(interner, source);
            assert_eq!(result.messages, ["expected '}'"], "{source:?}");
            let (expr, span) = result.expr.expect(source);
            direct_of(&expr);
            block_of(&expr);
            assert_eq!(&source[span], source, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_direct_call_with_a_block_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "x {|| }\nx(1) { |a| a }\nx<U32>(1) {|| }\nx { |a, b|\n a\n b\n}\ny(z {|| })\nx {|| x {|| } }\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = run_bounded(interner, cut);
                if let Some((_, span)) = &result.expr {
                    assert!(span.start <= span.end && span.end <= cut.len(), "{cut:?}");
                    let _ = &cut[span.clone()];
                }
                interner = result.interner;
            }
        }
    }
}
