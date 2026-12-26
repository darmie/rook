use rook_common::{Spanned, SymbolId};
use rook_diagnostics::Diagnostic;

use crate::{
    Parser, SpecialModifiers,
    ast::{Attribute, Function, Module, Parameter, Stmt, Type},
    lexer::Token,
};

impl Parser {
    pub(crate) fn parse_params(&mut self) -> Vec<Spanned<Parameter>> {
        self.skip_new_lines();

        let mut params = vec![];

        fn param_item(parser: &mut Parser) -> Option<Spanned<Parameter>> {
            if matches!(parser.peek(), Some(Token::Ident | Token::Field)) {
                parser.advance();
                let start = parser.prev_span().start;
                let name = parser.previous().text.clone();
                let var_name_span = parser.previous().span.clone();
                let var_sym = parser.interner.intern(&name);

                let mut end = var_name_span.end;

                parser.skip_new_lines();
                let type_hint = if parser.match_token(&Token::Colon) {
                    parser.type_expression(false, false)
                } else {
                    parser.diagnostics.push(
                        Diagnostic::warning("parameter does not define a type")
                            .with_label(start..end, "here")
                            .with_note("A parameter without a type is assumed to be 'Any' type"),
                    );
                    None
                };

                if type_hint.is_some() {
                    end = type_hint.clone().unwrap().1.end;
                }

                Some((
                    Parameter {
                        name: (var_sym, var_name_span),
                        param_type: type_hint,
                    },
                    start..end,
                ))
            } else {
                None
            }
        }

        self.skip_new_lines();

        if let Some(param) = param_item(self) {
            params.push(param);

            while self.match_token(&Token::Comma) {
                self.skip_new_lines();

                if let Some(param) = param_item(self) {
                    params.push(param);
                }
            }
        }

        params
    }

    pub (crate) fn parse_return(
        &mut self,
        start: usize,
        incomplete_from_parse: &mut bool,
        params: &mut Vec<Spanned<Parameter>>,
        pinned_borrows: &mut Vec<Spanned<SymbolId>>,
    ) -> Option<Spanned<Type>> {
        self.skip_new_lines();
        if self.match_token(&Token::Colon) {
            let type_exp = self.type_expression(false, false);
            if type_exp.is_none() {
                self.diagnostics.push(Diagnostic::error("expected type")
                            .with_label(start..self.cur_span().end, "here")
                            .with_note("Did you intend to write a type expression? e.g 'Type', '?Type', '&mut Type', '&Type'"));
                None
            } else {
                self.skip_new_lines();
                if self.match_token(&Token::From) {
                    self.skip_new_lines();
                    if self.expect(&Token::LeftParen, "expected '('") {
                        fn pinned_param(parser: &mut Parser) -> Option<Spanned<SymbolId>> {
                            parser.skip_new_lines();
                            if parser.match_token(&Token::Ident)
                                || parser.match_token(&Token::Field)
                            {
                                let name = parser.previous().text.clone();
                                let name_sym = parser.interner.intern(&name);
                                let name_span = parser.previous().span.clone();

                                Some((name_sym, name_span))
                            } else {
                                parser.diagnostics.push(
                                    Diagnostic::error("expected parameter")
                                        .with_label(parser.prev_span(), "here"),
                                );
                                None
                            }
                        }

                        if let Some(param) = pinned_param(self) {
                            if params.iter().find(|p| p.0.name.0 == param.0).is_some() {
                                pinned_borrows.push(param);
                            } else {
                                self.diagnostics.push(Diagnostic::error("unknown parameter")
                                    .with_label(self.prev_span(), "here")
                                    .with_note("A 'from' pinned-borrow parameter must match one of the function's parameter"));
                            }

                            while self.match_token(&Token::Comma) {
                                self.skip_new_lines();

                                if self.check(&Token::Comma) {
                                    let span = self.cur_span();
                                    self.diagnostics.push(
                                        Diagnostic::warning("expected parameter")
                                            .with_label(span, "here"),
                                    );
                                }

                                if let Some(param) = pinned_param(self) {
                                    if params.iter().find(|p| p.0.name.0 == param.0).is_none() {
                                        self.diagnostics.push(Diagnostic::error("unknown parameter")
                                    .with_label(self.prev_span(), "here")
                                    .with_note("A 'from' pinned-borrow parameter must match one of the function's parameter"));
                                    } else {
                                        pinned_borrows.push(param);
                                    }
                                }
                            }
                        }

                        self.skip_new_lines();
                        self.expect(&Token::RightParen, "expected ')'");
                    } else {
                        *incomplete_from_parse = true;
                    }
                }
                type_exp
            }
        } else {
            None
        }
    }
    pub(crate) fn parse_functions(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
        modifiers: Vec<SpecialModifiers>,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        let is_foreign = modifiers.contains(&SpecialModifiers::Foreign);
        let is_volatile = modifiers.contains(&SpecialModifiers::Volatile);
        let is_unsafe = modifiers.contains(&SpecialModifiers::Unsafe);

        match self.peek()? {
            Token::Function => {
                self.match_token(&Token::Function);
                self.skip_new_lines();

                if !matches!(self.peek(), Some(Token::Ident | Token::Field)) {
                    let span = self.cur_span();
                    self.diagnostics
                        .push(Diagnostic::error("expected function name").with_label(span, "here"));
                    return None;
                }
                self.advance();

                let fn_name = self.previous().text.clone();
                let is_public = !fn_name.starts_with("_");
                let fn_name_span = self.previous().span.clone();
                let fn_sym = self.interner.intern(&fn_name);

                self.skip_new_lines();

                let type_args = if self.check(&Token::Lt) {
                    self.parse_type_args()
                } else {
                    Vec::new()
                };

                self.skip_new_lines();
                let mut params = if self.check(&Token::LeftParen) {
                    self.match_token(&Token::LeftParen);
                    let params = self.parse_params();
                    self.skip_new_lines();
                    self.expect(&Token::RightParen, "expected ')'");
                    params
                } else {
                    vec![]
                };

                let mut incomplete_from_parse = false;
                let mut pinned_borrows: Vec<Spanned<SymbolId>> = vec![];

                let return_type = self.parse_return(
                    start,
                    &mut incomplete_from_parse,
                    &mut params,
                    &mut pinned_borrows,
                );

                let mut end = self.prev_span().end;

                let mut statements = Module::new();

                self.skip_new_lines();
                if self.check(&Token::From) && return_type.is_none() {
                    self.diagnostics.push(
                        Diagnostic::error("unexpected 'from' without a return type")
                            .with_label(self.prev_span(), "here")
                            .with_note("Provide a return type here"),
                    );
                }

                if !is_foreign && !incomplete_from_parse {
                    self.skip_new_lines();
                    self.expect(
                        &Token::LeftBrace,
                        &format!("expected '{}' for func '{}'", "{", fn_name),
                    );
                    // self.skip_new_lines();
                    while let Some(stmt) = self.declaration() {
                        self.skip_new_lines();
                        match &stmt.0 {
                            Stmt::Class(_) | Stmt::Break | Stmt::Continue => {
                                self.diagnostics.push(
                                    Diagnostic::error(&format!(
                                        "{} is not allowed in bare func body",
                                        stmt.0.to_string()
                                    ))
                                    .with_label(stmt.1.clone(), "here"),
                                );
                            }
                            _ => {}
                        }
                        statements.push(stmt);
                    }

                    self.expect(
                        &Token::RightBrace,
                        &format!("expected '{}' to close the body of func '{}'", "}", fn_name),
                    );
                    end = self.prev_span().end;
                    self.expect_statement_end();
                } else if is_foreign {
                    if self.previous().token != Token::Newline && self.check(&Token::LeftBrace) {
                        self.diagnostics.push(
                                    Diagnostic::warning("'foreign func' can not have body")
                                    .with_label(start..self.prev_span().end, "here").with_note("A block statement after a foreign func will be treated as a standalone block"),
                                );
                    }
                }

                let function = Function {
                    name: (fn_sym, fn_name_span),
                    is_public,
                    type_args,
                    attributes,
                    params,
                    return_type,
                    pinned_borrows,
                    body: statements,
                    is_unsafe,
                    is_volatile,
                    is_foreign,
                };

                Some((Stmt::Function(function), start..end))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod function_test {
    use rook_common::{Span, Spanned};

    use crate::{
        Interner, Parser,
        ast::{Function, Stmt, Type},
        lexer::lex,
        parser_tests::parse_with,
    };
    use rook_diagnostics::Severity;

    const NAME_ERROR: &str = "expected function name";
    const NEWLINE_ERROR: &str = "expected newline after statement";
    const CLASS_IN_BODY_ERROR: &str = "Class is not allowed in bare func body";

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

    /// Reads one statement the way a module does: attributes and modifiers
    /// first, then the declaration they belong to.
    fn run(source: &str) -> (Parser, Option<Spanned<Stmt>>) {
        run_with(Interner::new(), source)
    }

    /// Like `run`, with an interner the caller supplies. The parser holds it
    /// afterwards.
    fn run_with(interner: Interner, source: &str) -> (Parser, Option<Spanned<Stmt>>) {
        let mut parser = parser_with(interner, source);
        let result = parser.declaration();
        (parser, result)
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

    /// The source text each diagnostic points at.
    fn label_texts<'a>(source: &'a str, parser: &Parser) -> Vec<&'a str> {
        parser
            .diagnostics
            .iter()
            .map(|diagnostic| &source[diagnostic.labels[0].span.clone()])
            .collect()
    }

    fn assert_clean(source: &str, parser: &Parser) {
        assert!(
            parser.diagnostics.is_empty(),
            "{source:?}: errors: {:?}",
            parser.diagnostics
        );
    }

    fn function_of<'a>(
        source: &str,
        result: &'a Option<Spanned<Stmt>>,
    ) -> (&'a Function, &'a Span) {
        match result {
            Some((Stmt::Function(function), span)) => (function, span),
            other => panic!("{source:?}: expected a function, got {other:?}"),
        }
    }

    fn name_text<'a>(source: &'a str, function: &Function) -> &'a str {
        &source[function.name.1.clone()]
    }

    fn attribute_names<'a>(source: &'a str, function: &Function) -> Vec<&'a str> {
        function
            .attributes
            .iter()
            .map(|(attribute, _)| &source[attribute.name.1.clone()])
            .collect()
    }

    /// Reads statements the way a module does, and skips one token when a
    /// statement does not parse.
    fn read_all(parser: &mut Parser) -> Vec<Spanned<Stmt>> {
        let mut statements = vec![];
        let mut steps = 0;
        while !parser.is_at_end() {
            steps += 1;
            assert!(steps <= parser.tokens.len(), "the parser made no progress");
            match parser.declaration() {
                Some(statement) => statements.push(statement),
                None => {
                    parser.advance();
                }
            }
            parser.skip_new_lines();
        }
        statements
    }

    /// Holds for any source: every span is a slice of the source, statements
    /// do not overlap, and a function holds its name.
    fn assert_invariants(source: &str, parser: &Parser, statements: &[Spanned<Stmt>]) {
        for diagnostic in &parser.diagnostics {
            for label in &diagnostic.labels {
                assert!(
                    label.span.start <= label.span.end && label.span.end <= source.len(),
                    "{source:?}: label {:?} is outside the source",
                    label.span
                );
            }
        }
        let mut previous_end = 0;
        for (statement, span) in statements {
            assert!(
                span.start <= span.end && span.end <= source.len(),
                "{source:?}: statement span {span:?} is outside the source"
            );
            assert!(
                previous_end <= span.start,
                "{source:?}: statement spans overlap"
            );
            previous_end = span.end;
            if let Stmt::Function(function) = statement {
                assert!(
                    span.start <= function.name.1.start && function.name.1.end <= span.end,
                    "{source:?}: name {:?} is outside {span:?}",
                    function.name.1
                );
            }
        }
    }

    fn check_all_sources(pieces: &[&str], depth: usize) {
        fn walk(
            pieces: &[&str],
            source: &mut String,
            depth: usize,
            interner: Interner,
        ) -> Interner {
            let mut parser = parser_with(interner, source);
            let statements = read_all(&mut parser);
            assert_invariants(source, &parser, &statements);
            let mut interner = parser.interner;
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

    // ---- What is not a function ----

    #[test]
    fn test_parse_functions_leaves_a_token_that_is_not_func_alone() {
        let mut interner = Interner::new();
        for source in [
            "",
            "x",
            "5",
            "class A {}",
            "var a = 1",
            "{}",
            "}",
            "#a",
            "unsafe func f {}",
        ] {
            let mut parser = parser_with(interner, source);
            assert!(
                parser.parse_functions(0, vec![], vec![]).is_none(),
                "{source:?}"
            );
            assert_clean(source, &parser);
            assert_eq!(parser.curr_pos, 0, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_source_that_is_not_a_function_is_not_read_as_one() {
        let mut interner = Interner::new();
        for source in [
            "x",
            "5",
            "class A {}",
            "var a = 1",
            "{}",
            "#a\n{}",
            "foreign class A {}",
        ] {
            let result = parse_with(interner, source);
            assert!(
                !result
                    .module
                    .iter()
                    .any(|(stmt, _)| matches!(stmt, Stmt::Function(_))),
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    // ---- A plain function ----

    #[test]
    fn test_a_function_is_read_with_its_name() {
        let mut interner = Interner::new();
        for (source, name) in [
            ("func f {}", "f"),
            ("func f { }", "f"),
            ("func area {}", "area"),
            ("func f1 {}", "f1"),
            ("func f\n{\n}", "f"),
            ("func\nf\n{\n}", "f"),
            ("\n\nfunc f {}", "f"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), name, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_span_of_a_function_runs_from_func_to_its_closing_brace() {
        let mut interner = Interner::new();
        for (source, text) in [
            ("func f {}", "func f {}"),
            ("func f { x\ny }", "func f { x\ny }"),
            ("func\nf\n{\n}", "func\nf\n{\n}"),
            ("\n\nfunc f {}", "func f {}"),
            ("func f {}}", "func f {}"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (_, span) = function_of(source, &result);
            assert_eq!(&source[span.clone()], text, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_function_leaves_the_next_line_unread() {
        let source = "func f {}\nx";
        let (parser, result) = run(source);
        function_of(source, &result);
        assert_clean(source, &parser);
        assert_eq!(next_text(&parser), Some("x"));
    }

    #[test]
    fn test_a_function_name_may_start_with_an_underscore() {
        let mut interner = Interner::new();
        for (source, name) in [
            ("func _f {}", "_f"),
            ("func _ {}", "_"),
            ("func _f1 {}", "_f1"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), name, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // ---- Modifiers ----

    #[test]
    fn test_unsafe_before_func_is_read_as_part_of_the_function() {
        let mut interner = Interner::new();
        for source in [
            "unsafe func f {}",
            "unsafe\nfunc f {}",
            "unsafe\n\nfunc f {}",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // A foreign function has no body, so its signature ends the statement.
    #[test]
    fn test_foreign_and_volatile_before_func_are_read_as_part_of_the_function() {
        let mut interner = Interner::new();
        for (source, is_volatile, text) in [
            ("foreign func f()", false, "foreign func f()"),
            (
                "volatile foreign func f()",
                true,
                "volatile foreign func f()",
            ),
            (
                "volatile\nforeign\nfunc f()",
                true,
                "volatile\nforeign\nfunc f()",
            ),
            (
                "volatile foreign func f(a: Num): Num",
                true,
                "volatile foreign func f(a: Num): Num",
            ),
        ] {
            let result = parse_with(interner, source);
            assert!(
                result.diagnostics.is_empty(),
                "{source:?}: {:?}",
                result.diagnostics
            );
            assert_eq!(result.module.len(), 1, "{source:?}");
            let (Stmt::Function(function), span) = &result.module[0] else {
                panic!("{source:?}: the statement is not a function");
            };
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert!(function.is_foreign, "{source:?}");
            assert_eq!(function.is_volatile, is_volatile, "{source:?}");
            assert_eq!(&source[span.clone()], text, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Modifier order ----
    //
    // The reference writes `[ "volatile" ] [ "foreign" | "unsafe" ] "func"`:
    // `volatile` comes first, and `foreign` and `unsafe` are alternatives. Each
    // count is compared with the same function written without the extra
    // modifier, so a rule about bodies cannot hide a rule about order.

    /// Counts the diagnostics of many sources with one interner.
    struct Counter(Option<Interner>);

    impl Counter {
        fn new() -> Self {
            Counter(Some(Interner::new()))
        }

        /// How many diagnostics reading one statement reports for the source.
        fn count(&mut self, source: &str) -> usize {
            let interner = self
                .0
                .take()
                .expect("the interner comes back after each count");
            let (parser, _) = run_with(interner, source);
            let count = parser.diagnostics.len();
            self.0 = Some(parser.interner);
            count
        }
    }

    #[test]
    fn test_volatile_before_foreign_is_accepted_and_after_it_is_reported() {
        let mut counter = Counter::new();
        for (accepted, reported, base) in [
            (
                "volatile foreign func f()",
                "foreign volatile func f()",
                "foreign func f()",
            ),
            (
                "volatile\nforeign\nfunc f()",
                "foreign\nvolatile\nfunc f()",
                "foreign\nfunc f()",
            ),
        ] {
            assert_eq!(counter.count(accepted), counter.count(base), "{accepted:?}");
            assert!(
                counter.count(reported) > counter.count(base),
                "{reported:?}"
            );
        }
    }

    #[test]
    fn test_volatile_with_unsafe_is_reported_in_either_order() {
        let mut counter = Counter::new();
        let base = counter.count("unsafe func f {}");
        for source in ["volatile unsafe func f {}", "unsafe volatile func f {}"] {
            assert!(counter.count(source) > base, "{source:?}");
        }
    }

    #[test]
    fn test_unsafe_and_foreign_together_are_reported_in_either_order() {
        let mut counter = Counter::new();
        let base = counter
            .count("unsafe func f {}")
            .max(counter.count("foreign func f()"));
        for source in [
            "unsafe foreign func f {}",
            "foreign unsafe func f {}",
            "unsafe\nforeign\nfunc f {}",
            "foreign\nunsafe\nfunc f {}",
            "volatile unsafe foreign func f {}",
            "volatile foreign unsafe func f {}",
        ] {
            assert!(counter.count(source) > base, "{source:?}");
        }
    }

    // ---- Repeated modifiers ----
    //
    // Each modifier appears at most once. As with the order tests, each count
    // is compared with the same function written once.

    #[test]
    fn test_a_repeated_unsafe_is_reported() {
        let mut counter = Counter::new();
        for (repeated, base) in [
            ("unsafe unsafe func f {}", "unsafe func f {}"),
            ("unsafe\nunsafe\nfunc f {}", "unsafe\nfunc f {}"),
        ] {
            assert!(
                counter.count(repeated) > counter.count(base),
                "{repeated:?}"
            );
        }
    }

    #[test]
    fn test_a_repeated_foreign_is_reported() {
        let mut counter = Counter::new();
        for (repeated, base) in [
            ("foreign foreign func f()", "foreign func f()"),
            ("foreign\nforeign\nfunc f()", "foreign\nfunc f()"),
            (
                "volatile foreign foreign func f()",
                "volatile foreign func f()",
            ),
        ] {
            assert!(
                counter.count(repeated) > counter.count(base),
                "{repeated:?}"
            );
        }
    }

    #[test]
    fn test_a_repeated_volatile_is_reported() {
        let mut counter = Counter::new();
        for (repeated, base) in [
            (
                "volatile volatile foreign func f()",
                "volatile foreign func f()",
            ),
            (
                "volatile\nvolatile\nforeign\nfunc f()",
                "volatile\nforeign\nfunc f()",
            ),
            ("volatile volatile func f {}", "volatile func f {}"),
        ] {
            assert!(
                counter.count(repeated) > counter.count(base),
                "{repeated:?}"
            );
        }
    }

    #[test]
    fn test_each_extra_repeat_of_a_modifier_is_reported() {
        let mut counter = Counter::new();
        for (word, rest, tail) in [
            ("unsafe", "", " {}"),
            ("foreign", "", "()"),
            ("volatile", "foreign ", "()"),
        ] {
            let counts: Vec<usize> = (1..=3)
                .map(|times| {
                    let source = format!("{}{rest}func f{tail}", format!("{word} ").repeat(times));
                    counter.count(&source)
                })
                .collect();
            assert!(
                counts[0] < counts[1] && counts[1] < counts[2],
                "{word}: {counts:?}"
            );
        }
    }

    #[test]
    fn test_a_function_with_a_repeated_modifier_is_still_read() {
        let mut interner = Interner::new();
        for source in [
            "unsafe unsafe func f {}",
            "foreign foreign func f()",
            "volatile volatile func f {}",
            "volatile volatile foreign func f()",
            "volatile foreign foreign func f()",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(result.module.len(), 1, "{source:?}");
            let (Stmt::Function(function), _) = &result.module[0] else {
                panic!("{source:?}: the statement is not a function");
            };
            assert_eq!(name_text(source, function), "f", "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Type arguments ----

    fn type_arg_texts<'a>(source: &'a str, function: &Function) -> Vec<&'a str> {
        function
            .type_args
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect()
    }

    #[test]
    fn test_a_function_reads_its_type_arguments() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f {}", vec![]),
            ("func f<T> {}", vec!["T"]),
            ("func f<K, V> {}", vec!["K", "V"]),
            ("func f<X, Y, Z> {}", vec!["X", "Y", "Z"]),
            ("func f <T> {}", vec!["T"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_type_argument_spans() {
        let source = "func f<K, V> {}";
        let (_, result) = run(source);
        let (function, _) = function_of(source, &result);
        let spans: Vec<_> = function
            .type_args
            .iter()
            .map(|(_, span)| span.clone())
            .collect();
        assert_eq!(spans, vec![7..8, 10..11]);
    }

    #[test]
    fn test_type_arguments_may_wrap_lines() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f<\nT, U> {}", vec!["T", "U"]),
            ("func f<K, V\n> {}", vec!["K", "V"]),
            ("func f<K,\n> {}", vec!["K"]),
            ("func f\n<T> {}", vec!["T"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // A function without type arguments accepts a newline before its `{`, and
    // so does a class header that ends in type arguments.
    #[test]
    fn test_a_newline_may_separate_the_type_arguments_from_the_body() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f<T>\n{}", vec!["T"]),
            ("func f<K, V>\n\n{\n}", vec!["K", "V"]),
            ("func f<List<T>>\n{}", vec!["List<T>"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_trailing_comma_in_type_arguments_is_allowed() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f<K,> {}", vec!["K"]),
            ("func f<K, V,> {}", vec!["K", "V"]),
            ("func f<K,\n> {}", vec!["K"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_doubled_comma_in_type_arguments_is_reported_and_skipped() {
        let source = "func f<K,,L> {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser), ["expected type argument"]);
        assert_eq!(label_texts(source, &parser), [","]);
        assert_eq!(parser.diagnostics[0].labels[0].span, 9..10);
        assert_eq!(type_arg_texts(source, function), ["K", "L"]);
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_leading_comma_in_type_arguments_is_reported() {
        let source = "func f<,K> {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser)[0], "expected type argument");
        assert_eq!(label_texts(source, &parser)[0], ",");
        assert_eq!(name_text(source, function), "f");
    }

    #[test]
    fn test_type_argument_errors() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("func f<> {}", "expected type argument"),
            ("func f<", "expected type argument"),
            ("func f<K V> {}", "expected '>'"),
            ("func f<K", "expected '>'"),
            ("func f<K {}", "expected '>'"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(messages(&parser)[0], first, "{source:?}");
            interner = parser.interner;
        }
    }

    // The `{` is still found after a missing `>`, so the body is read.
    #[test]
    fn test_a_missing_closing_angle_bracket_does_not_hide_the_body() {
        let source = "func f<K {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser), ["expected '>'"]);
        assert_eq!(label_texts(source, &parser), ["{"]);
        assert_eq!(type_arg_texts(source, function), ["K"]);
        assert_eq!(next_text(&parser), None);
    }

    #[test]
    fn test_a_nested_type_argument_is_one_argument() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f<List<T>> {}", vec!["List<T>"]),
            ("func f<List<T>>{}", vec!["List<T>"]),
            ("func f<Map<K, List<V>>> {}", vec!["Map<K, List<V>>"]),
            ("func f<K, List<V>> {}", vec!["K", "List<V>"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_type_arguments_come_with_modifiers_attributes_and_a_body() {
        let mut interner = Interner::new();
        for (source, attributes, args) in [
            ("unsafe func f<T> {}", 0, vec!["T"]),
            ("#a\nfunc f<T> {}", 1, vec!["T"]),
            ("#a\n#b = 1\nunsafe func f<K, V> {}", 2, vec!["K", "V"]),
            ("func f<T> { x }", 0, vec!["T"]),
            ("func f<T> { var m = {\"a\": 1} }", 0, vec!["T"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(function.attributes.len(), attributes, "{source:?}");
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parse_never_panics_on_function_type_argument_soup() {
        check_all_sources(&["func ", "f", "<", ">", ">>", ",", "T", "{", "}", "\n"], 4);
    }

    #[test]
    fn test_every_prefix_and_suffix_of_a_generic_function_module_keeps_its_invariants() {
        let mut interner = Interner::new();
        let source =
            "func f<K, List<V>,> {}\nunsafe func g<T> { x }\n#a\nfunc h<List<Map<K, V>>>{}\n";
        let mut parser = parser_with(interner, source);
        let statements = read_all(&mut parser);
        assert_clean(source, &parser);
        assert_eq!(statements.len(), 3);
        interner = parser.interner;

        for end in 0..=source.len() {
            let prefix = &source[..end];
            let mut parser = parser_with(interner, prefix);
            let statements = read_all(&mut parser);
            assert_invariants(prefix, &parser, &statements);
            interner = parser.interner;
        }
        for start in 0..=source.len() {
            let suffix = &source[start..];
            let mut parser = parser_with(interner, suffix);
            let statements = read_all(&mut parser);
            assert_invariants(suffix, &parser, &statements);
            interner = parser.interner;
        }
    }

    // ---- Parameters and the result ----

    /// Each parameter as its name and the text of its type, if it has one.
    fn param_texts<'a>(source: &'a str, function: &Function) -> Vec<(&'a str, Option<&'a str>)> {
        function
            .params
            .iter()
            .map(|(param, _)| {
                (
                    &source[param.name.1.clone()],
                    param
                        .param_type
                        .as_ref()
                        .map(|(_, span)| &source[span.clone()]),
                )
            })
            .collect()
    }

    fn return_text<'a>(source: &'a str, function: &Function) -> Option<&'a str> {
        function
            .return_type
            .as_ref()
            .map(|(_, span)| &source[span.clone()])
    }

    fn type_kind(kind: &Type) -> &'static str {
        match kind {
            Type::Path { .. } => "path",
            Type::Function { .. } => "function",
            Type::Optional(_) => "optional",
            Type::Ref(_) => "ref",
            Type::RefMut(_) => "ref mut",
            Type::Never => "never",
            _ => "other",
        }
    }

    #[test]
    fn test_a_function_reads_its_parameters() {
        let mut interner = Interner::new();
        for (source, params) in [
            ("func f() {}", vec![]),
            ("func f( ) {}", vec![]),
            ("func f(a: Num) {}", vec![("a", Some("Num"))]),
            (
                "func f(a: Num, b: Str) {}",
                vec![("a", Some("Num")), ("b", Some("Str"))],
            ),
            (
                "func f(a: Num, b: Str, c: Bool) {}",
                vec![("a", Some("Num")), ("b", Some("Str")), ("c", Some("Bool"))],
            ),
            (
                "func f(\na: Num,\nb: Num\n) {}",
                vec![("a", Some("Num")), ("b", Some("Num"))],
            ),
            ("func f(_a: Num) {}", vec![("_a", Some("Num"))]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(param_texts(source, function), params, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parameter_spans() {
        let source = "func f(a: Num, b: Str) {}";
        let (_, result) = run(source);
        let (function, _) = function_of(source, &result);
        let spans: Vec<_> = function
            .params
            .iter()
            .map(|(_, span)| span.clone())
            .collect();
        let names: Vec<_> = function
            .params
            .iter()
            .map(|(param, _)| param.name.1.clone())
            .collect();
        assert_eq!(spans, vec![7..13, 15..21]);
        assert_eq!(names, vec![7..8, 15..16]);
    }

    // Mutability and optionality belong to the type of a parameter.
    #[test]
    fn test_a_parameter_type_keeps_its_kind() {
        let mut interner = Interner::new();
        for (source, kind) in [
            ("func f(a: Num) {}", "path"),
            ("func f(a: List<Num>) {}", "path"),
            ("func f(a: &Num) {}", "ref"),
            ("func f(a: &mut Num) {}", "ref mut"),
            ("func f(a: ?Num) {}", "optional"),
            ("func f(a: Func(Num): Num) {}", "function"),
            ("func f(a: Never) {}", "never"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            let (param, _) = &function.params[0];
            let (param_type, _) = param.param_type.as_ref().expect("a parameter type");
            assert_eq!(type_kind(param_type), kind, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_newline_may_separate_the_parts_of_the_header() {
        let mut interner = Interner::new();
        for source in [
            "func f(a: Num)\n{}",
            "func f(a: Num): Num\n{}",
            "func f\n(a: Num) {}",
            "func f(\n\na: Num\n\n) {}",
            "func f(a:\nNum) {}",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(function.params.len(), 1, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    // The reference gives every parameter a type.
    #[test]
    fn test_a_parameter_without_a_type_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "func f(a) {}",
            "func f(a, b: Num) {}",
            "func f(a: Num, b) {}",
        ] {
            let (parser, _) = run_with(interner, source);
            assert!(!parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parameter_errors() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("func f(5) {}", "5"),
            ("func f(a: Num {}", "{"),
            ("func f(a: Num b: Num) {}", "b"),
            ("func f(", ""),
            ("func f(a: Num", ""),
        ] {
            let (parser, result) = run_with(interner, source);
            function_of(source, &result);
            assert_eq!(messages(&parser)[0], "expected ')'", "{source:?}");
            assert_eq!(label_texts(source, &parser)[0], label, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_function_reads_its_return_type() {
        let mut interner = Interner::new();
        for (source, result_text) in [
            ("func f() {}", None),
            ("func f(): Num {}", Some("Num")),
            ("func f(a: Num): Num {}", Some("Num")),
            ("func f(): List<Num> {}", Some("List<Num>")),
            ("func f(): Func(Num): Num {}", Some("Func(Num): Num")),
            ("func f(): ?Num {}", Some("?Num")),
            ("func f(): &Num {}", Some("&Num")),
            ("func f(): &mut Num {}", Some("&mut Num")),
            ("func f(): Never {}", Some("Never")),
            ("func f(): Num\n{}", Some("Num")),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(return_text(source, function), result_text, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_return_type_keeps_its_kind() {
        let mut interner = Interner::new();
        for (source, kind) in [
            ("func f(): Num {}", "path"),
            ("func f(): &Num {}", "ref"),
            ("func f(): &mut Num {}", "ref mut"),
            ("func f(): ?Num {}", "optional"),
            ("func f(): Func(Num): Num {}", "function"),
            ("func halt(): Never {}", "never"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            let (return_type, _) = function.return_type.as_ref().expect("a return type");
            assert_eq!(type_kind(return_type), kind, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_return_type_span_is_the_type_text() {
        let source = "func f(a: Num): List<Num> {}";
        let (_, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(function.return_type.as_ref().unwrap().1, 16..25);
    }

    #[test]
    fn test_a_missing_return_type_after_a_colon_is_reported() {
        let mut interner = Interner::new();
        for source in ["func f(): {}", "func f(a: Num): {}", "func f():"] {
            let (parser, result) = run_with(interner, source);
            function_of(source, &result);
            assert!(!parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parameters_and_a_result_come_with_type_arguments_modifiers_and_attributes() {
        let mut interner = Interner::new();
        for (source, attributes, args, params, result_text) in [
            (
                "func f<T>(a: T): T {}",
                0,
                vec!["T"],
                vec![("a", Some("T"))],
                Some("T"),
            ),
            (
                "func f<K, V>(k: K, v: V) {}",
                0,
                vec!["K", "V"],
                vec![("k", Some("K")), ("v", Some("V"))],
                None,
            ),
            (
                "#a\nunsafe func f(a: Num): Num { x }",
                1,
                vec![],
                vec![("a", Some("Num"))],
                Some("Num"),
            ),
            (
                "#a\n#b = 1\nfunc f(a: &mut Num): ?Num { var m = {\"k\": 1} }",
                2,
                vec![],
                vec![("a", Some("&mut Num"))],
                Some("?Num"),
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(function.attributes.len(), attributes, "{source:?}");
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_eq!(param_texts(source, function), params, "{source:?}");
            assert_eq!(return_text(source, function), result_text, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // A name is public unless it starts with an underscore.
    #[test]
    fn test_a_function_is_public_unless_its_name_starts_with_an_underscore() {
        let mut interner = Interner::new();
        for (source, is_public) in [
            ("func f {}", true),
            ("func area {}", true),
            ("func _f {}", false),
            ("func _ {}", false),
            ("func f() {}", true),
            ("func _f(a: Num): Num {}", false),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(function.is_public, is_public, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parse_never_panics_on_function_parameter_soup() {
        check_all_sources(
            &["func ", "f", "(", ")", ":", ",", "a", "Num", "{", "}", "\n"],
            4,
        );
    }

    const PARAMETER_MODULE: &str = "func f<T>(a: T, b: List<T>): T { x }\nunsafe func g(a: &mut Num): ?Num {}\n#a\nfunc h() {}\n";

    #[test]
    fn test_a_module_of_functions_with_parameters_is_clean() {
        let mut parser = parser_for(PARAMETER_MODULE);
        let statements = read_all(&mut parser);
        assert_clean(PARAMETER_MODULE, &parser);
        assert_eq!(statements.len(), 3);
    }

    #[test]
    fn test_every_prefix_and_suffix_of_a_function_module_with_parameters_keeps_its_invariants() {
        let mut interner = Interner::new();
        for end in 0..=PARAMETER_MODULE.len() {
            let prefix = &PARAMETER_MODULE[..end];
            let mut parser = parser_with(interner, prefix);
            let statements = read_all(&mut parser);
            assert_invariants(prefix, &parser, &statements);
            interner = parser.interner;
        }
        for start in 0..=PARAMETER_MODULE.len() {
            let suffix = &PARAMETER_MODULE[start..];
            let mut parser = parser_with(interner, suffix);
            let statements = read_all(&mut parser);
            assert_invariants(suffix, &parser, &statements);
            interner = parser.interner;
        }
    }

    // ---- Bounds ----

    fn is_bound(ty: &Type) -> bool {
        matches!(ty, Type::Bound { .. })
    }

    #[test]
    fn test_a_function_reads_bounded_type_arguments() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("func f<T: Comparable>() {}", vec!["T: Comparable"]),
            ("func f<K: Hashable, V>() {}", vec!["K: Hashable", "V"]),
            ("func f<T: Comparable<T>>() {}", vec!["T: Comparable<T>"]),
            ("func f<T: Comparable,> {}", vec!["T: Comparable"]),
            ("func f<T:\nComparable>() {}", vec!["T:\nComparable"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(type_arg_texts(source, function), args, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_bounded_type_argument_is_a_bound() {
        let source = "func f<K: Hashable, V>() {}";
        let (_, result) = run(source);
        let (function, _) = function_of(source, &result);
        let kinds: Vec<bool> = function
            .type_args
            .iter()
            .map(|(ty, _)| is_bound(ty))
            .collect();
        assert_eq!(kinds, [true, false]);
    }

    #[test]
    fn test_a_bounded_function_keeps_its_parameters_and_result() {
        let source = "func max<T: Comparable>(a: T, b: T): T {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(type_arg_texts(source, function), ["T: Comparable"]);
        assert_eq!(
            param_texts(source, function),
            vec![("a", Some("T")), ("b", Some("T"))]
        );
        assert_eq!(return_text(source, function), Some("T"));
        assert_clean(source, &parser);
    }

    #[test]
    fn test_a_bound_without_a_binding_in_type_arguments_is_reported() {
        let source = "func f<T:> {}";
        let (parser, result) = run(source);
        function_of(source, &result);
        assert_eq!(messages(&parser)[0], "expected type expression");
    }

    // The reference allows any name before the colon of a bound.
    #[test]
    fn test_a_bound_name_may_be_longer_than_one_letter() {
        let mut interner = Interner::new();
        for source in [
            "func f<Item: Comparable>() {}",
            "func f<Key: Hashable, Value>() {}",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert!(is_bound(&function.type_args[0].0), "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // ---- Bodies ----

    const FUNCTION_CLOSE_ERROR: &str = "expected '}' to close the body of func 'f'";
    const BLOCK_CLOSE_ERROR: &str = "expected '}': unclosed block";

    /// What each statement of a function body is.
    fn body_kinds(function: &Function) -> Vec<&'static str> {
        function
            .body
            .iter()
            .map(|(stmt, _)| match stmt {
                Stmt::Var { mutable: true, .. } => "var",
                Stmt::Var { mutable: false, .. } => "let",
                Stmt::Expr(_) => "expr",
                Stmt::Block(_) => "block",
                Stmt::AttributeBlock { .. } => "attribute block",
                Stmt::Class(_) => "class",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn test_a_function_body_keeps_its_statements() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            ("func f {}", vec![]),
            ("func f { x }", vec!["expr"]),
            ("func f { x\ny }", vec!["expr", "expr"]),
            ("func f {\n  x\n  y\n}", vec!["expr", "expr"]),
            ("func f { var a = 1\nvar b = 2 }", vec!["var", "var"]),
            ("func f { let a = 1 }", vec!["let"]),
            ("func f { {} }", vec!["block"]),
            ("func f { #a\n{} }", vec!["attribute block"]),
            (
                "func f { var m = {\"a\": 1}\n({\"b\": 2}) }",
                vec!["var", "expr"],
            ),
            ("func f(a: Num): Num { a }", vec!["expr"]),
            ("func f<T>(a: T): T { var b = a\nb }", vec!["var", "expr"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(body_kinds(function), kinds, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_block_in_a_function_body_keeps_its_own_statements() {
        let mut interner = Interner::new();
        let source = "func f { { x\ny } }";
        let (parser, result) = run_with(interner, source);
        let (function, _) = function_of(source, &result);
        let Stmt::Block(inner) = &function.body[0].0 else {
            panic!("the statement is not a block");
        };
        assert_eq!(inner.len(), 2);
        interner = parser.interner;

        let source = "func f { #a\n{ var y = 1 } }";
        let (_, result) = run_with(interner, source);
        let (function, _) = function_of(source, &result);
        let Stmt::AttributeBlock { body, attributes } = &function.body[0].0 else {
            panic!("the statement is not an attributed block");
        };
        assert_eq!(attributes.len(), 1);
        assert_eq!(body.len(), 1);
        assert!(function.attributes.is_empty());
    }

    // Attributes before a statement in the body belong to that statement,
    // and the attributes before `func` belong to the function.
    #[test]
    fn test_attributes_in_a_body_stay_on_their_statement() {
        let source = "#f\nfunc f { #a\nvar x = 1 }";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(attribute_names(source, function), ["f"]);
        let Stmt::Var { attributes, .. } = &function.body[0].0 else {
            panic!("the statement is not a variable");
        };
        assert_eq!(attributes.len(), 1);
        assert_eq!(&source[attributes[0].0.name.1.clone()], "a");
        assert_clean(source, &parser);
    }

    #[test]
    fn test_body_statements_lie_inside_the_function_in_order() {
        let mut interner = Interner::new();
        for source in [
            "func f { x\ny }",
            "func f { var a = 1\nvar b = 2 }",
            "func f { { x }\n{ y } }",
            "func f {\n  #a\n  { x }\n  var z = 1\n}",
            "func f(a: Num): Num { var m = {\"k\": 1}\n({}) }",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            let opening = source.find('{').unwrap();
            let mut previous_end = opening + 1;
            for (_, statement) in &function.body {
                assert!(
                    statement.start >= previous_end && statement.start < statement.end,
                    "{source:?}: {statement:?} after {previous_end}"
                );
                assert!(statement.end <= span.end, "{source:?}: {statement:?}");
                previous_end = statement.end;
            }
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_bodies_of_neighbouring_functions_stay_apart() {
        let source = "func f { x }\nfunc g { y\nz }\nfunc h {}";
        let mut parser = parser_for(source);
        let statements = read_all(&mut parser);
        assert_clean(source, &parser);
        let lengths: Vec<usize> = statements
            .iter()
            .map(|(stmt, _)| match stmt {
                Stmt::Function(function) => function.body.len(),
                other => panic!("expected a function, got {other:?}"),
            })
            .collect();
        assert_eq!(lengths, [1, 2, 0]);
    }

    #[test]
    fn test_every_class_in_a_function_body_is_reported_and_kept() {
        let mut interner = Interner::new();
        for (source, kinds, labels) in [
            (
                "func f { class A {}\nclass B {} }",
                vec!["class", "class"],
                vec!["class A {}", "class B {}"],
            ),
            (
                "func f { x\nclass A {}\ny }",
                vec!["expr", "class", "expr"],
                vec!["class A {}"],
            ),
            (
                "func f { { class A {} } }",
                vec!["block"],
                vec!["class A {}"],
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(body_kinds(function), kinds, "{source:?}");
            assert_eq!(
                messages(&parser),
                vec![CLASS_IN_BODY_ERROR; labels.len()],
                "{source:?}"
            );
            assert_eq!(label_texts(source, &parser), labels, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_error_in_a_body_statement_does_not_hide_the_function() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("func f { var x = }", "expected expression after '='"),
            ("func f { var = 1 }", "expected variable name"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(messages(&parser)[0], first, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_unclosed_block_in_a_function_body_is_reported() {
        let mut interner = Interner::new();
        let source = "func f { { x }";
        let (parser, result) = run_with(interner, source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser), [FUNCTION_CLOSE_ERROR]);
        assert_eq!(body_kinds(function), ["block"]);
        interner = parser.interner;

        let source = "func f { { x";
        let (parser, result) = run_with(interner, source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser), [BLOCK_CLOSE_ERROR, FUNCTION_CLOSE_ERROR]);
        assert_eq!(body_kinds(function), ["block"]);
    }

    const FOREIGN_BODY_WARNING: &str = "'foreign func' can not have body";

    // "A foreign func has no body. Every other func has one." A `{` on the
    // line of the signature is reported, and it is still read as a block.
    #[test]
    fn test_a_foreign_function_with_a_body_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "foreign func f() {}",
            "foreign func f(): Num {}",
            "foreign func f<T>(a: T) {}",
            "volatile foreign func f(): Num { x }",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                result
                    .diagnostics
                    .iter()
                    .map(|d| d.message.as_str())
                    .collect::<Vec<_>>(),
                [FOREIGN_BODY_WARNING],
                "{source:?}"
            );
            assert!(
                matches!(result.diagnostics[0].severity, Severity::Warning),
                "{source:?}"
            );
            assert_eq!(result.module.len(), 2, "{source:?}");
            assert!(
                matches!(result.module[0].0, Stmt::Function(_)),
                "{source:?}"
            );
            assert!(matches!(result.module[1].0, Stmt::Block(_)), "{source:?}");
            interner = result.interner;
        }
    }

    // A `{` on a later line is a standalone block, so nothing is reported.
    #[test]
    fn test_a_block_on_the_next_line_after_a_foreign_function_is_not_reported() {
        let mut interner = Interner::new();
        for source in [
            "foreign func f()\n{}",
            "foreign func f()\n\n{}",
            "foreign func f(): Num\n{}",
            "foreign func f<T>(a: T)\n{ x }",
        ] {
            let result = parse_with(interner, source);
            assert!(
                result.diagnostics.is_empty(),
                "{source:?}: {:?}",
                result.diagnostics
            );
            assert_eq!(result.module.len(), 2, "{source:?}");
            assert!(
                matches!(result.module[0].0, Stmt::Function(_)),
                "{source:?}"
            );
            assert!(matches!(result.module[1].0, Stmt::Block(_)), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_function_without_a_body_is_read() {
        let mut interner = Interner::new();
        for source in [
            "foreign func f()",
            "foreign func f(a: Num): Num",
            "volatile foreign func f(): Num",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert!(function.body.is_empty(), "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_foreign_function_without_a_body_ends_at_its_line() {
        let source = "foreign func f(a: Num)\nfunc g { x }";
        let mut parser = parser_for(source);
        let statements = read_all(&mut parser);
        assert_clean(source, &parser);
        assert_eq!(statements.len(), 2);
        let Stmt::Function(second) = &statements[1].0 else {
            panic!("the second statement is not a function");
        };
        assert_eq!(name_text(source, second), "g");
        assert_eq!(body_kinds(second), ["expr"]);
    }

    #[test]
    fn test_a_function_that_is_not_foreign_needs_a_body() {
        let mut interner = Interner::new();
        for source in [
            "func f()",
            "func f(a: Num): Num",
            "unsafe func f()",
            "func f<T>(a: T)",
        ] {
            let (parser, result) = run_with(interner, source);
            function_of(source, &result);
            assert_eq!(
                messages(&parser)[0],
                "expected '{' for func 'f'",
                "{source:?}"
            );
            interner = parser.interner;
        }
    }

    #[test]
    fn test_parse_never_panics_on_function_body_soup() {
        check_all_sources(
            &[
                "func f ",
                "{",
                "}",
                "var a = 1",
                "x",
                "\n",
                "class A {}",
                "#a\n",
                "foreign ",
            ],
            4,
        );
    }

    const BODY_MODULE: &str = "func f(a: Num): Num {\n  var m = {\"k\": 1}\n  #a\n  { x }\n  ({})\n}\nfunc g { y\nz }\nfunc h {}\n";

    #[test]
    fn test_a_module_of_functions_with_bodies_is_clean() {
        let mut parser = parser_for(BODY_MODULE);
        let statements = read_all(&mut parser);
        assert_clean(BODY_MODULE, &parser);
        assert_eq!(statements.len(), 3);
    }

    #[test]
    fn test_every_prefix_and_suffix_of_a_function_module_with_bodies_keeps_its_invariants() {
        let mut interner = Interner::new();
        for end in 0..=BODY_MODULE.len() {
            let prefix = &BODY_MODULE[..end];
            let mut parser = parser_with(interner, prefix);
            let statements = read_all(&mut parser);
            assert_invariants(prefix, &parser, &statements);
            interner = parser.interner;
        }
        for start in 0..=BODY_MODULE.len() {
            let suffix = &BODY_MODULE[start..];
            let mut parser = parser_with(interner, suffix);
            let statements = read_all(&mut parser);
            assert_invariants(suffix, &parser, &statements);
            interner = parser.interner;
        }
    }

    // ---- Pinned borrows ----

    fn pinned_texts<'a>(source: &'a str, function: &Function) -> Vec<&'a str> {
        function
            .pinned_borrows
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect()
    }

    #[test]
    fn test_a_function_reads_its_pinned_borrows() {
        let mut interner = Interner::new();
        for (source, pins) in [
            ("func f(a: &Num): &Num from(a) {}", vec!["a"]),
            (
                "func f(a: &Num, b: &Num): &Num from(a, b) {}",
                vec!["a", "b"],
            ),
            ("func f(a: &Num, b: &Num): &Num from(b) {}", vec!["b"]),
            (
                "func f(a: &Num, b: &Num): &Num from(b, a) {}",
                vec!["b", "a"],
            ),
            (
                "func f(a: &Num, b: &Num): &Num from(a, a) {}",
                vec!["a", "a"],
            ),
            (
                "func f(a: &Num, b: &Num, c: &Num): &Num from(a, b, c) {}",
                vec!["a", "b", "c"],
            ),
            ("func f(a: &Num): &Num from ( a ) {}", vec!["a"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert_eq!(pinned_texts(source, function), pins, "{source:?}");
            assert_eq!(return_text(source, function), Some("&Num"), "{source:?}");
            assert_eq!(&source[span.clone()], source, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_pinned_borrow_spans_are_the_names() {
        let source = "func f(a: &Num, b: &Num): &Num from(a, b) {}";
        let (_, result) = run(source);
        let (function, _) = function_of(source, &result);
        let at = source.find("from(").unwrap() + "from(".len();
        let spans: Vec<_> = function
            .pinned_borrows
            .iter()
            .map(|(_, span)| span.clone())
            .collect();
        assert_eq!(spans, vec![at..at + 1, at + 3..at + 4]);
    }

    #[test]
    fn test_a_function_without_a_from_clause_pins_nothing() {
        let mut interner = Interner::new();
        for source in [
            "func f {}",
            "func f(a: &Num) {}",
            "func f(a: &Num): &Num {}",
            "foreign func f(a: &Num): &Num",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert!(function.pinned_borrows.is_empty(), "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_newline_may_separate_the_parts_of_a_pinned_result() {
        let mut interner = Interner::new();
        for source in [
            "func f(a: &Num): &Num\nfrom(a) {}",
            "func f(a: &Num): &Num\n\nfrom(a) {}",
            "func f(a: &Num): &Num from\n(a) {}",
            "func f(a: &Num): &Num from(\na\n) {}",
            "func f(a: &Num): &Num from(\n\na\n\n) {}",
            "func f(a: &Num): &Num from(a)\n{}",
            "func f(a: &Num, b: &Num): &Num from(a,\nb) {}",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert!(!function.pinned_borrows.is_empty(), "{source:?}");
            assert_eq!(&source[span.clone()], source, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_pinned_result_may_follow_any_result_type() {
        let mut interner = Interner::new();
        for (source, result_type) in [
            ("func f(a: Num): Slice from(a) {}", "Slice"),
            ("func f(a: Num): List<Num> from(a) {}", "List<Num>"),
            ("func f(a: &Num): &Num from(a) {}", "&Num"),
            ("func f(a: &Num): &mut Num from(a) {}", "&mut Num"),
            ("func f(a: Num): ?Num from(a) {}", "?Num"),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(
                return_text(source, function),
                Some(result_type),
                "{source:?}"
            );
            assert_eq!(pinned_texts(source, function), ["a"], "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_pinned_borrows_come_with_type_arguments_modifiers_and_attributes() {
        let mut interner = Interner::new();
        for (source, pins) in [
            ("#x\nunsafe func f(a: &Num): &Num from(a) {}", vec!["a"]),
            ("func f<T>(a: &T): &T from(a) {}", vec!["a"]),
            ("func f<T: Comparable>(a: &T): &T from(a) {}", vec!["a"]),
            (
                "#x\n#y = 1\nunsafe func f<K, V>(a: &K, b: &V): &K from(a, b) {}",
                vec!["a", "b"],
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert_eq!(pinned_texts(source, function), pins, "{source:?}");
            assert_eq!(&source[span.clone()], source, "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_pinned_function_keeps_its_body() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            ("func f(a: &Num): &Num from(a) {}", vec![]),
            ("func f(a: &Num): &Num from(a) { a }", vec!["expr"]),
            (
                "func f(a: &Num): &Num from(a)\n{\n  var x = 1\n  a\n}",
                vec!["var", "expr"],
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert_eq!(body_kinds(function), kinds, "{source:?}");
            assert_eq!(&source[span.clone()], source, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    #[test]
    fn test_the_pinned_borrows_of_neighbouring_functions_stay_apart() {
        let source = "func f(a: &Num): &Num from(a) {}\nfunc g(b: &Num): &Num from(b) {}\nfunc h(c: &Num): &Num {}\n";
        let mut parser = parser_for(source);
        let statements = read_all(&mut parser);
        assert_clean(source, &parser);
        let pins: Vec<Vec<&str>> = statements
            .iter()
            .map(|(statement, _)| match statement {
                Stmt::Function(function) => pinned_texts(source, function),
                other => panic!("expected a function, got {other:?}"),
            })
            .collect();
        assert_eq!(pins, vec![vec!["a"], vec!["b"], vec![]]);
    }

    // ---- Pinned names that are not parameters ----

    #[test]
    fn test_a_pinned_name_with_no_parameters_is_unknown() {
        let source = "func f(): &Num from(a) {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert_eq!(messages(&parser), ["unknown parameter"]);
        assert_eq!(label_texts(source, &parser), ["a"]);
        assert!(function.pinned_borrows.is_empty());
    }

    // The reference requires every name to be a parameter of the same function.
    #[test]
    fn test_a_pinned_name_that_is_not_a_parameter_is_unknown() {
        let mut interner = Interner::new();
        for (source, name, pins) in [
            ("func f(a: &Num): &Num from(b) {}", "b", vec![]),
            (
                "func f(a: &Num, b: &Num): &Num from(a, z) {}",
                "z",
                vec!["a"],
            ),
            (
                "func f(a: &Num, b: &Num): &Num from(z, a) {}",
                "z",
                vec!["a"],
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(messages(&parser), ["unknown parameter"], "{source:?}");
            assert_eq!(label_texts(source, &parser), [name], "{source:?}");
            assert_eq!(pinned_texts(source, function), pins, "{source:?}");
            interner = parser.interner;
        }
    }

    // A parameter named with a leading underscore is a parameter like any other.
    #[test]
    fn test_a_parameter_with_a_leading_underscore_can_be_pinned() {
        let mut interner = Interner::new();
        for (source, pins) in [
            ("func f(_a: &Num): &Num from(_a) {}", vec!["_a"]),
            (
                "func f(a: &Num, _b: &Num): &Num from(a, _b) {}",
                vec!["a", "_b"],
            ),
            (
                "func f(_a: &Num, b: &Num): &Num from(_a, b) {}",
                vec!["_a", "b"],
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(pinned_texts(source, function), pins, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // ---- Pinned borrows on other kinds of function ----

    // The result of a foreign function can carry a `from` clause: the clause is
    // part of the result and a foreign function only lacks a body.
    #[test]
    fn test_a_foreign_function_can_pin_its_result() {
        let mut interner = Interner::new();
        for (source, pins, text) in [
            (
                "foreign func f(a: &Num): &Num from(a)",
                vec!["a"],
                "foreign func f(a: &Num): &Num from(a)",
            ),
            (
                "foreign func f(a: &Num, b: &Num): &Num from(a, b)",
                vec!["a", "b"],
                "foreign func f(a: &Num, b: &Num): &Num from(a, b)",
            ),
            (
                "volatile foreign func f(a: &Num): &Num from(a)",
                vec!["a"],
                "volatile foreign func f(a: &Num): &Num from(a)",
            ),
            (
                "foreign func f(a: &Num): &Num from(a)\nfunc g {}",
                vec!["a"],
                "foreign func f(a: &Num): &Num from(a)",
            ),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert!(function.is_foreign, "{source:?}");
            assert_eq!(pinned_texts(source, function), pins, "{source:?}");
            assert_eq!(&source[span.clone()], text, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // The grammar puts `from` after the result type, so a function with no
    // result type has nothing to pin.
    #[test]
    fn test_a_from_clause_without_a_result_type_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "func f(a: &Num) from(a) {}",
            "unsafe func f(a: &Num) from(a) {}",
        ] {
            let (parser, result) = run_with(interner, source);
            function_of(source, &result);
            assert!(!parser.diagnostics.is_empty(), "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Errors in the pinned list ----

    #[test]
    fn test_pinned_borrow_errors() {
        let mut interner = Interner::new();
        for (source, message) in [
            ("func f(a: &Num): &Num from {}", "expected '('"),
            ("func f(a: &Num): &Num from a {}", "expected '('"),
            ("func f(a: &Num): &Num from() {}", "expected parameter"),
            ("func f(a: &Num): &Num from(5) {}", "expected parameter"),
            (
                "func f(a: &Num, b: &Num): &Num from(, a) {}",
                "expected parameter",
            ),
            ("func f(a: &Num): &Num from(a {}", "expected ')'"),
            (
                "func f(a: &Num, b: &Num): &Num from(a b) {}",
                "expected ')'",
            ),
            ("func f(a: &Num): &Num from(a.b) {}", "expected ')'"),
            ("func f(a: &Num): &Num from", "expected '('"),
            ("func f(a: &Num): &Num from(", "expected parameter"),
            ("func f(a: &Num): &Num from(a", "expected ')'"),
        ] {
            let (parser, result) = run_with(interner, source);
            function_of(source, &result);
            assert_eq!(messages(&parser)[0], message, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_doubled_comma_in_the_pinned_list_is_reported_and_skipped() {
        let source = "func f(a: &Num, b: &Num): &Num from(a,, b) {}";
        let (parser, result) = run(source);
        let (function, span) = function_of(source, &result);
        assert!(!parser.diagnostics.is_empty());
        assert_eq!(pinned_texts(source, function), ["a", "b"]);
        assert_eq!(&source[span.clone()], source);
    }

    #[test]
    fn test_an_empty_pinned_list_is_one_error_and_keeps_the_body() {
        let mut interner = Interner::new();
        for source in [
            "func f(a: &Num): &Num from() { a }",
            "func f(a: &Num): &Num from(\n) { a }",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert_eq!(messages(&parser), ["expected parameter"], "{source:?}");
            assert_eq!(body_kinds(function), ["expr"], "{source:?}");
            assert_eq!(&source[span.clone()], source, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_an_unclosed_pinned_list_keeps_the_body() {
        let source = "func f(a: &Num): &Num from(a { a }";
        let (parser, result) = run(source);
        let (function, span) = function_of(source, &result);
        assert!(!parser.diagnostics.is_empty());
        assert_eq!(body_kinds(function), ["expr"]);
        assert_eq!(&source[span.clone()], source);
    }

    // A `from` with no `(` ends the function there. The body is not read, and
    // what follows is read as separate statements.
    #[test]
    fn test_a_from_without_a_list_ends_the_function_at_from() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            (
                "func f(a: &Num): &Num from { a }",
                vec!["function", "block"],
            ),
            (
                "func f(a: &Num): &Num from a { a }",
                vec!["function", "expr", "block"],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(result.diagnostics[0].message, "expected '('", "{source:?}");
            let found: Vec<&str> = result
                .module
                .iter()
                .map(|(statement, _)| match statement {
                    Stmt::Function(_) => "function",
                    Stmt::Block(_) => "block",
                    Stmt::Expr(_) => "expr",
                    _ => "other",
                })
                .collect();
            assert_eq!(found, kinds, "{source:?}");
            let (Stmt::Function(function), span) = &result.module[0] else {
                panic!("{source:?}: the first statement is not a function");
            };
            assert!(function.body.is_empty(), "{source:?}");
            assert!(function.pinned_borrows.is_empty(), "{source:?}");
            assert_eq!(
                &source[span.clone()],
                "func f(a: &Num): &Num from",
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_repeated_from_clause_is_reported() {
        let source = "func f(a: &Num): &Num from(a) from(a) {}";
        let (parser, result) = run(source);
        let (function, _) = function_of(source, &result);
        assert!(!parser.diagnostics.is_empty());
        assert_eq!(pinned_texts(source, function), ["a"]);
    }

    #[test]
    fn test_a_pinned_function_needs_a_body_unless_it_is_foreign() {
        let mut interner = Interner::new();
        for source in [
            "func f(a: &Num): &Num from(a)",
            "unsafe func f(a: &Num): &Num from(a)",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(
                messages(&parser)[0],
                "expected '{' for func 'f'",
                "{source:?}"
            );
            assert_eq!(pinned_texts(source, function), ["a"], "{source:?}");
            interner = parser.interner;
        }
    }

    // ---- Never panics, with pinned borrows ----

    #[test]
    fn test_parse_never_panics_on_pinned_borrow_soup() {
        check_all_sources(
            &[
                "func f",
                "(a: &Num)",
                ": &Num",
                " from",
                "(",
                "a",
                ",",
                ")",
                " {",
                "}",
                "\n",
            ],
            4,
        );
    }

    const PINNED_MODULE: &str = "#a\nunsafe func f<T>(a: &T, b: &T): &T from(a, b) {\n  a\n}\nfunc g(x: &Num): &Num from(\n  x\n) {\n  x\n}\nfunc h(y: &Num): &Num from(y)\n{}\n";

    #[test]
    fn test_a_module_of_pinned_functions_is_clean() {
        let mut parser = parser_for(PINNED_MODULE);
        let statements = read_all(&mut parser);
        assert_clean(PINNED_MODULE, &parser);
        assert_eq!(statements.len(), 3);
    }

    #[test]
    fn test_every_prefix_and_suffix_of_a_pinned_module_keeps_its_invariants() {
        let mut interner = Interner::new();
        for end in 0..=PINNED_MODULE.len() {
            let prefix = &PINNED_MODULE[..end];
            let mut parser = parser_with(interner, prefix);
            let statements = read_all(&mut parser);
            assert_invariants(prefix, &parser, &statements);
            interner = parser.interner;
        }
        for start in 0..=PINNED_MODULE.len() {
            let suffix = &PINNED_MODULE[start..];
            let mut parser = parser_with(interner, suffix);
            let statements = read_all(&mut parser);
            assert_invariants(suffix, &parser, &statements);
            interner = parser.interner;
        }
    }

    // ---- Attributes ----

    #[test]
    fn test_attributes_are_kept_on_the_function() {
        let mut interner = Interner::new();
        for (source, names) in [
            ("func f {}", vec![]),
            ("#a\nfunc f {}", vec!["a"]),
            ("#a\n#b = 1\nfunc f {}", vec!["a", "b"]),
            ("#g(x, y = 2)\nunsafe func f {}", vec!["g"]),
            ("#a #b\nfunc f {}", vec!["a", "b"]),
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(attribute_names(source, function), names, "{source:?}");
            assert_clean(source, &parser);
            interner = parser.interner;
        }
    }

    // ---- The body ----

    #[test]
    fn test_a_function_body_holds_statements() {
        let mut interner = Interner::new();
        for source in [
            "func f { x }",
            "func f { x\ny }",
            "func f {\n  x\n  y\n}",
            "func f { var x = 1 }",
            "func f { {} }",
            "func f { { x } }",
            "func f { #a\n{ x } }",
            "func f { var m = {\"a\": 1} }",
            "func f { ({\"a\": 1}) }",
            "func f { [{}] }",
        ] {
            let (parser, result) = run_with(interner, source);
            let (function, span) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_clean(source, &parser);
            assert_eq!(&source[span.clone()], source, "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_class_in_a_function_body_is_reported() {
        let source = "func f { class A {} }";
        let (parser, result) = run(source);
        function_of(source, &result);
        assert_eq!(messages(&parser), [CLASS_IN_BODY_ERROR]);
        assert_eq!(label_texts(source, &parser), ["class A {}"]);
        assert_eq!(next_text(&parser), None);
    }

    // ---- Errors ----

    #[test]
    fn test_a_missing_function_name_is_reported() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("func {}", "{"),
            ("func 5 {}", "5"),
            ("func class {}", "class"),
            ("func \"s\" {}", "\"s\""),
            ("func\n{}", "{"),
            ("func", ""),
            ("func\n", ""),
        ] {
            let (parser, result) = run_with(interner, source);
            assert!(result.is_none(), "{source:?}");
            assert_eq!(messages(&parser), [NAME_ERROR], "{source:?}");
            assert_eq!(label_texts(source, &parser), [label], "{source:?}");
            if !label.is_empty() {
                // A string token keeps its text without the quotes.
                assert_eq!(
                    next_text(&parser),
                    Some(label.trim_matches('"')),
                    "{source:?}"
                );
            }
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_missing_opening_brace_is_reported_and_the_function_is_still_read() {
        let mut interner = Interner::new();
        for (source, label) in [("func f", ""), ("func f x }", "x"), ("func f\n", "")] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(
                messages(&parser)[0],
                "expected '{' for func 'f'",
                "{source:?}"
            );
            assert_eq!(label_texts(source, &parser)[0], label, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_missing_closing_brace_is_reported_and_the_function_is_still_read() {
        let mut interner = Interner::new();
        for source in ["func f {", "func f { x", "func f {\n  x\n  y\n"] {
            let (parser, result) = run_with(interner, source);
            let (function, _) = function_of(source, &result);
            assert_eq!(name_text(source, function), "f", "{source:?}");
            assert_eq!(
                messages(&parser),
                ["expected '}' to close the body of func 'f'"],
                "{source:?}"
            );
            assert_eq!(label_texts(source, &parser), [""], "{source:?}");
            assert_eq!(next_text(&parser), None, "{source:?}");
            interner = parser.interner;
        }
    }

    #[test]
    fn test_a_function_name_is_part_of_its_brace_messages() {
        let mut interner = Interner::new();
        let source = "func area {";
        let (parser, _) = run_with(interner, source);
        assert_eq!(
            messages(&parser),
            ["expected '}' to close the body of func 'area'"]
        );
        interner = parser.interner;

        let source = "func area";
        let (parser, _) = run_with(interner, source);
        assert_eq!(messages(&parser)[0], "expected '{' for func 'area'");
    }

    #[test]
    fn test_text_after_a_function_on_the_same_line_is_reported() {
        let source = "func f {} x";
        let (parser, result) = run(source);
        function_of(source, &result);
        assert_eq!(messages(&parser), [NEWLINE_ERROR]);
        assert_eq!(label_texts(source, &parser), ["x"]);
        assert_eq!(next_text(&parser), Some("x"));
    }

    #[test]
    fn test_a_closing_brace_after_a_function_is_not_reported() {
        let source = "func f {}}";
        let (parser, result) = run(source);
        function_of(source, &result);
        assert_clean(source, &parser);
        assert_eq!(next_text(&parser), Some("}"));
    }

    // ---- Never panics ----

    #[test]
    fn test_parse_never_panics_on_function_token_soup() {
        check_all_sources(
            &[
                "func ",
                "f",
                "unsafe ",
                "volatile ",
                "foreign ",
                "{",
                "}",
                "\n",
                "x",
                "var a = 1",
                "#a\n",
                "class A {}",
            ],
            4,
        );
    }

    const FUNCTION_MODULE: &str =
        "#a\nunsafe func f {\n  var m = {\"k\": 1}\n  {}\n}\nfunc g { x }\n";

    #[test]
    fn test_every_prefix_and_suffix_of_a_function_module_keeps_its_invariants() {
        let mut interner = Interner::new();
        let mut parser = parser_with(interner, FUNCTION_MODULE);
        let statements = read_all(&mut parser);
        assert_clean(FUNCTION_MODULE, &parser);
        assert_eq!(statements.len(), 2);
        interner = parser.interner;

        for end in 0..=FUNCTION_MODULE.len() {
            if let Some(prefix) = FUNCTION_MODULE.get(..end) {
                let mut parser = parser_with(interner, prefix);
                let statements = read_all(&mut parser);
                assert_invariants(prefix, &parser, &statements);
                interner = parser.interner;
            }
        }
        for start in 0..=FUNCTION_MODULE.len() {
            if let Some(suffix) = FUNCTION_MODULE.get(start..) {
                let mut parser = parser_with(interner, suffix);
                let statements = read_all(&mut parser);
                assert_invariants(suffix, &parser, &statements);
                interner = parser.interner;
            }
        }
    }
}
