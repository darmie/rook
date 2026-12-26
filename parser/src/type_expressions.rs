use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{Expr, Type},
    lexer::Token,
};

impl Parser {
    pub(crate) fn type_expression(
        &mut self,
        is_type_arg: bool,
        is_super: bool,
    ) -> Option<Spanned<Type>> {
        self.skip_new_lines();

        let start = self.cur_span().start;

        let (is_ref, mutable) = if self.check(&Token::Amp) {
            let is_ref = self.match_token(&Token::Amp);
            self.skip_new_lines();
            let mutable = self.match_token(&Token::Mut);
            self.skip_new_lines();

            (is_ref, mutable)
        } else {
            (false, false)
        };

        let ref_mut = is_ref && mutable;
        let ref_only = is_ref && !mutable;

        let is_optional = if self.check(&Token::Question) {
            self.match_token(&Token::Question);
            let q_end = self.previous().span.end;

            while self.check(&Token::Question) {
                self.diagnostics.push(
                    Diagnostic::warning("redundant trailing '?'").with_label(start..q_end, "here"),
                );
                self.advance();
                self.skip_new_lines();
            }
            true
        } else {
            false
        };

        if (is_optional || is_ref) && self.is_at_end() {
            self.diagnostics
                .push(Diagnostic::error("invalid type expression").with_label(
                    start..self.cur_span().end,
                    "Did you intend to write a type expression? e.g '?Type', '&mut Type', '&Type'",
                ));
            return None;
        }

        let type_ = match self.peek()? {
            Token::Ident => {
                let mut path = vec![];
                let first = if self.match_token(&Token::Ident) {
                    let type_name = self.previous().text.clone();
                    let type_name_span = self.previous().span.clone();
                    let type_sym = self.interner.intern(&type_name);

                    let v = (type_sym, type_name_span);
                    path.push(v.clone());

                    Some(v)
                } else {
                    None
                };

                let start = self.prev_span().start;

                let mut has_dot = false;

                while self.match_token(&Token::Dot) {
                    self.skip_new_lines();
                    if self.expect(&Token::Ident, "expected type name") {
                        let type_name = self.previous().text.clone();
                        let type_name_span = self.previous().span.clone();
                        let type_sym = self.interner.intern(&type_name);

                        path.push((type_sym, type_name_span));
                        has_dot = true;
                    }
                }

                if is_type_arg && has_dot && self.check(&Token::Colon) {
                    self.diagnostics.push(
                        Diagnostic::error("invalid type expression")
                            .with_label(start..self.cur_span().end, "here")
                            .with_note("Use 'with' for multiple bindings"),
                    );
                    return None;
                }

                // <T: Comparable>
                if is_type_arg && self.check(&Token::Colon) {
                    self.advance();
                    self.skip_new_lines();

                    let binding = self.type_expression(false, false);
                    if matches!(binding, Some((Type::Bound { .. }, _))) {
                        self.diagnostics.push(
                            Diagnostic::error("invalid type expression")
                                .with_label(start..self.cur_span().end, "here")
                                .with_note("Use 'with' for chained bindings"),
                        );
                    }

                    if binding.is_none() {
                        self.diagnostics.push(
                            Diagnostic::error("expected type expression")
                                .with_label(start..self.cur_span().end, "here"),
                        );
                        return None;
                    }

                    let end = self.prev_span().end;

                    if let Some(binding) = binding
                        && !has_dot
                        && first.is_some()
                    {
                        if let Some(with_binding) = self.with_binding_expression(
                            (
                                Type::Bound {
                                    name: first.clone().unwrap(),
                                    binding: Box::new(binding.clone()),
                                },
                                start..end,
                            ),
                            start,
                        ) {
                            Some(with_binding)
                        } else {
                            Some((
                                Type::Bound {
                                    name: first.unwrap(),
                                    binding: Box::new(binding),
                                },
                                start..end,
                            ))
                        }
                    } else {
                        None
                    }
                } else {
                    let params = self.parse_type_args();
                    let end = self.prev_span().end;
                    Some((Type::Path { path, params }, start..end))
                }
            }
            Token::FuncType | Token::Block => {
                let is_block =
                    !self.match_token(&Token::FuncType) && self.match_token(&Token::Block);
                let start = self.prev_span().start;
                self.skip_new_lines();
                self.expect(&Token::LeftParen, "expected '(' for Func");

                let mut params = vec![];

                let type_ = self.type_expression(false, false);
                if let Some(type_) = type_ {
                    params.push(type_);
                }

                while self.match_token(&Token::Comma) {
                    self.skip_new_lines();

                    if self.check(&Token::Comma) {
                        let span = self.cur_span();
                        self.diagnostics
                            .push(Diagnostic::error("expected type name").with_label(span, "here"));
                    }

                    let type_ = self.type_expression(false, false);
                    if let Some(type_) = type_ {
                        params.push(type_);
                    }
                }
                self.skip_new_lines();

                self.expect(&Token::RightParen, "expected ')'");

                self.skip_new_lines();

                let ret = if self.match_token(&Token::Colon) {
                    self.type_expression(false, false).map(|t| Box::new(t))
                } else {
                    None
                };
                let end = self.prev_span().end;

                Some((
                    Type::Function {
                        params,
                        ret,
                        is_block,
                    },
                    start..end,
                ))
            }
            Token::Never => {
                self.match_token(&Token::Never);
                Some((Type::Never, self.prev_span()))
            }
            Token::SelfType => {
                self.match_token(&Token::SelfType);
                let start = self.prev_span().start;
                self.skip_new_lines();
                let params = self.parse_type_args();
                Some((Type::TypeSelf(params), start..self.prev_span().end))
            }
            Token::LeftParen => {
                self.match_token(&Token::LeftParen);
                let start = self.prev_span().start;
                let type_exp = self.type_expression(is_type_arg, false);
                self.skip_new_lines();
                self.expect(&Token::RightParen, "expected ')'");
                if let Some(type_exp) = type_exp {
                    Some(type_exp)
                } else {
                    Some((Type::Never, start..self.prev_span().end))
                }
            }
            Token::StringLit => {
                if !is_type_arg {
                    self.diagnostics
                        .push(Diagnostic::error("invalid type expression").with_label(
                            self.cur_span(),
                            "Const literal is only allowed in type parameters",
                        ));
                    if is_super {
                        self.diagnostics.push(
                            Diagnostic::error("expected superclass")
                                .with_label(self.cur_span(), "here"),
                        );
                    }
                    return None;
                }
                self.match_token(&Token::StringLit);
                let string = self.previous().text.clone();
                let exp = Box::new((Expr::Str(string), self.previous().span.clone()));
                Some((Type::Const(exp), self.previous().span.clone()))
            }
            Token::Number => {
                if !is_type_arg {
                    self.diagnostics
                        .push(Diagnostic::error("invalid type expression").with_label(
                            self.cur_span(),
                            "Const literal is only allowed in type parameters",
                        ));

                    if is_super {
                        self.diagnostics.push(
                            Diagnostic::error("expected superclass")
                                .with_label(self.cur_span(), "here"),
                        );
                    }

                    return None;
                }
                self.match_token(&Token::Number);
                let num_string = self.previous().text.clone();
                let exp = self.parse_num(&num_string).map(|e| Box::new(e))?;
                Some((Type::Const(exp), self.previous().span.clone()))
            }
            Token::True | Token::False => {
                if !is_type_arg {
                    self.diagnostics
                        .push(Diagnostic::error("invalid type expression").with_label(
                            self.cur_span(),
                            "Const literal is only allowed in type parameters",
                        ));
                    if is_super {
                        self.diagnostics.push(
                            Diagnostic::error("expected superclass")
                                .with_label(self.cur_span(), "here"),
                        );
                    }

                    return None;
                }
                self.advance();

                let bool_string = self.previous().text.clone();
                let exp = Box::new((
                    Expr::Bool(if bool_string == "true" { true } else { false }),
                    self.previous().span.clone(),
                ));

                Some((Type::Const(exp), self.previous().span.clone()))
            }
            _ => {
                if is_ref | is_optional {
                    self.diagnostics.push(
                        Diagnostic::error("expected type expression")
                            .with_label(start..self.cur_span().end, "here"),
                    );
                }

                return None;
            }
        };

        if is_optional {
            match type_ {
                Some(t) => Some((Type::Optional(Box::new(t)), start..self.prev_span().end)),
                None => {
                    self.diagnostics.push(
                        Diagnostic::error("unexpected expression '?'").with_label(
                            start..self.cur_span().end,
                            "Did you intend to write a type expression? e.g '?Type'",
                        ),
                    );
                    None
                }
            }
        } else if ref_only {
            match type_ {
                Some(t) => Some((Type::Ref(Box::new(t)), start..self.prev_span().end)),
                None => {
                    self.diagnostics
                        .push(Diagnostic::error("invalid type expression").with_label(
                            start..self.cur_span().end,
                            "Did you intend to write a type expression? e.g '&Type'",
                        ));
                    None
                }
            }
        } else if ref_mut {
            match type_ {
                Some(t) => Some((Type::RefMut(Box::new(t)), start..self.prev_span().end)),
                None => {
                    self.diagnostics
                        .push(Diagnostic::error("invalid type expression").with_label(
                            start..self.cur_span().end,
                            "Did you intend to write a type expression? e.g '&mut Type'",
                        ));
                    None
                }
            }
        } else {
            type_
        }
    }

    pub(crate) fn with_binding_expression(
        &mut self,
        left: Spanned<Type>,
        start: usize,
    ) -> Option<Spanned<Type>> {
        self.skip_new_lines();
        if self.match_token(&Token::With) {
            if let Some(type_exp) = self.type_expression(false, false) {
                if let Some(with_binding) = self.with_binding_expression(
                    (
                        Type::With {
                            left: Box::new(left.clone()),
                            binding: Box::new(type_exp.clone()),
                        },
                        start..type_exp.1.end,
                    ),
                    start,
                ) {
                    Some(with_binding)
                } else {
                    Some((
                        Type::With {
                            left: Box::new(left),
                            binding: Box::new(type_exp.clone()),
                        },
                        start..type_exp.1.end,
                    ))
                }
            } else {
                self.diagnostics.push(
                    Diagnostic::error("expected type after 'with'")
                        .with_label(start..self.cur_span().end, "here"),
                );
                None
            }
        } else {
            None
        }
    }
}

#[cfg(test)]
mod type_expression_test {
    use std::{sync::mpsc, thread, time::Duration};

    use rook_common::{Span, Spanned, interner::Interner};
    use rook_diagnostics::{Diagnostic, Severity};

    use crate::{Parser, ast::Type, lexer::lex};

    // ---- Helpers ----

    /// What one call to `type_expression` produced.
    #[derive(Debug)]
    struct Outcome {
        ty: Option<Spanned<Type>>,
        diagnostics: Vec<Diagnostic>,
        /// The source from the first token the call left unread.
        rest: String,
    }

    fn run(source: &str) -> Outcome {
        run_with(Interner::new(), source).0
    }

    /// `run` with an interner the caller supplies and gets back.
    fn run_with(interner: Interner, source: &str) -> (Outcome, Interner) {
        run_as_with(interner, source, false)
    }

    /// Like `run`, but reads the source as a type argument, where a name can
    /// carry a bound.
    fn run_argument(interner: Interner, source: &str) -> (Outcome, Interner) {
        run_as_with(interner, source, true)
    }

    /// `run_as` with an interner the caller supplies and gets back.
    fn run_as_with(interner: Interner, source: &str, is_type_arg: bool) -> (Outcome, Interner) {
        let (lexemes, _docs, errors) = lex(source);
        let mut parser = Parser::new(interner);
        parser.tokens = lexemes;
        parser.diagnostics = errors;
        let ty = parser.type_expression(is_type_arg, false);
        let rest = parser
            .peek_lexeme()
            .map(|lexeme| source[lexeme.span.start..].to_string())
            .unwrap_or_default();
        (
            Outcome {
                ty,
                diagnostics: parser.diagnostics,
                rest,
            },
            parser.interner,
        )
    }

    /// Like `run`, but fails the test when the parser does not return. A
    /// thread that never returns keeps running until the test process exits.
    fn run_bounded(source: &str) -> Outcome {
        run_bounded_with(Interner::new(), source).0
    }

    /// `run_bounded` with an interner the caller supplies and gets back.
    fn run_bounded_with(interner: Interner, source: &str) -> (Outcome, Interner) {
        let (sender, receiver) = mpsc::channel();
        let owned = source.to_string();
        thread::spawn(move || {
            let _ = sender.send(run_with(interner, &owned));
        });
        receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|_| panic!("{source:?}: type_expression did not return"))
    }

    /// The type of an outcome that has no diagnostic.
    fn expect_clean(source: &str, outcome: Outcome) -> Spanned<Type> {
        assert!(
            outcome.diagnostics.is_empty(),
            "{source:?}: {:?}",
            outcome.diagnostics
        );
        outcome
            .ty
            .unwrap_or_else(|| panic!("{source:?}: no type was parsed"))
    }

    /// The type of a source that parses without a diagnostic.
    fn clean(source: &str) -> Spanned<Type> {
        clean_with(Interner::new(), source).0
    }

    /// `clean` with an interner the caller supplies and gets back.
    fn clean_with(interner: Interner, source: &str) -> (Spanned<Type>, Interner) {
        let (outcome, interner) = run_with(interner, source);
        (expect_clean(source, outcome), interner)
    }

    /// `clean` for a source read as a type argument.
    fn clean_argument(source: &str) -> Spanned<Type> {
        clean_argument_with(Interner::new(), source).0
    }

    /// `clean_argument` with an interner the caller supplies and gets back.
    fn clean_argument_with(interner: Interner, source: &str) -> (Spanned<Type>, Interner) {
        let (outcome, interner) = run_argument(interner, source);
        (expect_clean(source, outcome), interner)
    }

    /// `clean` for sources with a dot, where a parser fault can be a loop.
    fn clean_bounded(source: &str) -> Spanned<Type> {
        clean_bounded_with(Interner::new(), source).0
    }

    /// `clean_bounded` with an interner the caller supplies and gets back.
    fn clean_bounded_with(interner: Interner, source: &str) -> (Spanned<Type>, Interner) {
        let (outcome, interner) = run_bounded_with(interner, source);
        (expect_clean(source, outcome), interner)
    }

    fn messages(outcome: &Outcome) -> Vec<&str> {
        outcome
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect()
    }

    fn label_spans(outcome: &Outcome) -> Vec<Span> {
        outcome
            .diagnostics
            .iter()
            .map(|d| d.labels[0].span.clone())
            .collect()
    }

    fn segments<'a>(source: &'a str, ty: &Type) -> Vec<&'a str> {
        match ty {
            Type::Path { path, .. } => path.iter().map(|(_, span)| &source[span.clone()]).collect(),
            other => panic!("{source:?}: expected a path, found {other:?}"),
        }
    }

    fn segment_spans(ty: &Type) -> Vec<Span> {
        match ty {
            Type::Path { path, .. } => path.iter().map(|(_, span)| span.clone()).collect(),
            other => panic!("expected a path, found {other:?}"),
        }
    }

    fn params(ty: &Type) -> &[Spanned<Type>] {
        match ty {
            Type::Path { params, .. } => params,
            other => panic!("expected a path, found {other:?}"),
        }
    }

    fn param_spans(ty: &Type) -> Vec<Span> {
        params(ty).iter().map(|(_, span)| span.clone()).collect()
    }

    fn function(ty: &Type) -> (&[Spanned<Type>], Option<&Spanned<Type>>, bool) {
        match ty {
            Type::Function {
                params,
                ret,
                is_block,
            } => (params, ret.as_deref(), *is_block),
            other => panic!("expected a function type, found {other:?}"),
        }
    }

    fn optional_inner(ty: &Type) -> &Spanned<Type> {
        match ty {
            Type::Optional(inner) => inner,
            other => panic!("expected an option, found {other:?}"),
        }
    }

    /// Holds for any source, valid or not: every span of a parsed type lies in
    /// the source, inside its parent's span, and in source order.
    fn check_type(source: &str, ty: &Spanned<Type>) {
        let (node, span) = ty;
        assert!(
            span.start < span.end && span.end <= source.len(),
            "{source:?}: bad span {span:?}"
        );
        let inside = |child: &Span| child.start >= span.start && child.end <= span.end;
        match node {
            Type::Path { path, params } => {
                let mut at = span.start;
                for (_, segment) in path {
                    assert!(
                        segment.start >= at && segment.start < segment.end && inside(segment),
                        "{source:?}: bad segment {segment:?} in {span:?}"
                    );
                    at = segment.end;
                }
                for param in params {
                    check_type(source, param);
                    assert!(
                        param.1.start >= at && inside(&param.1),
                        "{source:?}: bad argument {:?} in {span:?}",
                        param.1
                    );
                    at = param.1.end;
                }
            }
            Type::TypeSelf(params) => {
                let mut at = span.start;
                for param in params {
                    check_type(source, param);
                    assert!(
                        param.1.start >= at && inside(&param.1),
                        "{source:?}: bad argument {:?} in {span:?}",
                        param.1
                    );
                    at = param.1.end;
                }
            }
            Type::Optional(inner) | Type::Ref(inner) | Type::RefMut(inner) => {
                check_type(source, inner);
                assert!(inside(&inner.1), "{source:?}: {:?} in {span:?}", inner.1);
            }
            Type::Named { inner, .. } => {
                check_type(source, inner);
                assert!(inside(&inner.1), "{source:?}: {:?} in {span:?}", inner.1);
            }
            Type::Function { params, ret, .. } => {
                let mut at = span.start;
                for param in params.iter().chain(ret.iter().map(|ret| &**ret)) {
                    check_type(source, param);
                    assert!(
                        param.1.start >= at && inside(&param.1),
                        "{source:?}: bad part {:?} in {span:?}",
                        param.1
                    );
                    at = param.1.end;
                }
            }
            Type::Anonymous(_) | Type::Never | Type::Const(_) => {}
            Type::With { left, binding } => {
                check_type(source, left);
                check_type(source, binding);
                assert!(
                    inside(&left.1),
                    "{source:?}: bad left side {:?} in {span:?}",
                    left.1
                );
                assert!(
                    binding.1.start >= left.1.end && inside(&binding.1),
                    "{source:?}: bad binding {:?} in {span:?}",
                    binding.1
                );
            }
            Type::Bound { name, binding } => {
                assert!(
                    name.1.start >= span.start && name.1.start < name.1.end && inside(&name.1),
                    "{source:?}: bad name {:?} in {span:?}",
                    name.1
                );
                check_type(source, binding);
                assert!(
                    binding.1.start >= name.1.end && inside(&binding.1),
                    "{source:?}: bad binding {:?} in {span:?}",
                    binding.1
                );
            }
        }
    }

    fn check_outcome(source: &str, outcome: &Outcome) {
        if let Some(ty) = &outcome.ty {
            check_type(source, ty);
        }
        for span in label_spans(outcome) {
            assert!(span.end <= source.len(), "{source:?}: label {span:?}");
        }
    }

    /// Runs one source and checks what must hold whatever it contains.
    fn check_source(source: &str) {
        check_source_with(Interner::new(), source);
    }

    /// `check_source` with an interner the caller supplies and gets back.
    fn check_source_with(interner: Interner, source: &str) -> Interner {
        let (outcome, interner) = run_as_with(interner, source, false);
        check_outcome(source, &outcome);
        interner
    }

    /// `check_source` for sources with a dot.
    fn check_source_bounded(interner: Interner, source: &str) -> Interner {
        let (outcome, interner) = run_bounded_with(interner, source);
        check_outcome(source, &outcome);
        interner
    }

    // ---- Names ----

    #[test]
    fn test_a_name_is_a_path_with_one_segment() {
        let mut interner = Interner::new();
        for source in [
            "Num", "String", "Point", "a", "A1", "x_y", "point_2", "X", "_",
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source}");
            let (ty, span) = outcome.ty.expect(source);
            assert_eq!(span, 0..source.len(), "{source}");
            assert_eq!(segments(source, &ty), [source], "{source}");
            assert_eq!(segment_spans(&ty), vec![0..source.len()], "{source}");
            assert!(params(&ty).is_empty(), "{source}");
            assert_eq!(outcome.rest, "", "{source}");
        }
    }

    #[test]
    fn test_a_token_that_cannot_start_a_type_gives_none_and_stays_unread() {
        let mut interner = Interner::new();
        for source in [
            "null", "this", "_x", "__x", "class", "var", "let", "func", "static", "mut", "take",
            "import", "while", "}", ")", ",", ">", "<", ":", ";", ".", "..", "...",
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.ty.is_none(), "{source}");
            assert!(outcome.diagnostics.is_empty(), "{source}");
            assert_eq!(outcome.rest, source, "{source}");
        }
    }

    #[test]
    fn test_no_input_gives_none() {
        let mut interner = Interner::new();
        for source in ["", "\n", "\n\n", "   ", " \n "] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.ty.is_none(), "{source:?}");
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.rest, "", "{source:?}");
        }
    }

    #[test]
    fn test_leading_newlines_and_spaces_are_skipped() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("\n\nNum", 2..5),
            ("\n  Num", 3..6),
            ("  Num", 2..5),
            ("\n\n\nList<Num>", 3..12),
        ] {
            let ((ty, got), next) = clean_with(interner, source);
            interner = next;
            assert_eq!(got, span, "{source:?}");
            assert_eq!(segment_spans(&ty)[0].start, span.start, "{source:?}");
        }
    }

    #[test]
    fn test_the_type_ends_where_the_next_token_begins() {
        let mut interner = Interner::new();
        for (source, span, rest) in [
            ("Num extra", 0..3, "extra"),
            ("Num, Str", 0..3, ", Str"),
            ("Num> x", 0..3, "> x"),
            ("Num\nStr", 0..3, "\nStr"),
            ("Num) x", 0..3, ") x"),
            ("Num = 1", 0..3, "= 1"),
            ("Num {}", 0..3, "{}"),
            ("List<Num> x", 0..9, "x"),
            ("List<Num>\nx", 0..9, "\nx"),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.ty.expect(source).1, span, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }

    // ---- Type arguments ----

    #[test]
    fn test_one_type_argument() {
        let (ty, span) = clean("List<Num>");
        assert_eq!(span, 0..9);
        assert_eq!(segments("List<Num>", &ty), ["List"]);
        assert_eq!(param_spans(&ty), vec![5..8]);
        assert_eq!(segments("List<Num>", &params(&ty)[0].0), ["Num"]);
    }

    #[test]
    fn test_several_type_arguments() {
        let mut interner = Interner::new();
        let source = "Map<String, Num>";
        let ((ty, span), next) = clean_with(interner, source);
        interner = next;
        assert_eq!(span, 0..16);
        assert_eq!(param_spans(&ty), vec![4..10, 12..15]);
        assert_eq!(segments(source, &params(&ty)[0].0), ["String"]);
        assert_eq!(segments(source, &params(&ty)[1].0), ["Num"]);

        let ((ty, span), _) = clean_with(interner, "Triple<A, B, C>");
        assert_eq!(span, 0..15);
        assert_eq!(param_spans(&ty), vec![7..8, 10..11, 13..14]);
    }

    #[test]
    fn test_type_arguments_nest() {
        let mut interner = Interner::new();
        let source = "List<Map<K, V> >";
        let ((ty, span), next) = clean_with(interner, source);
        interner = next;
        assert_eq!(span, 0..16);
        assert_eq!(param_spans(&ty), vec![5..14]);
        let inner = &params(&ty)[0].0;
        assert_eq!(segments(source, inner), ["Map"]);
        assert_eq!(param_spans(inner), vec![9..10, 12..13]);

        let source = "A<B<C<D> > >";
        let ((ty, span), _) = clean_with(interner, source);
        assert_eq!(span, 0..12);
        assert_eq!(param_spans(&ty), vec![2..10]);
        let b = &params(&ty)[0].0;
        assert_eq!(param_spans(b), vec![4..8]);
        let c = &params(b)[0].0;
        assert_eq!(param_spans(c), vec![6..7]);
        assert_eq!(segments(source, &params(c)[0].0), ["D"]);
    }

    #[test]
    fn test_nested_and_wide_argument_lists_of_any_size() {
        let mut interner = Interner::new();
        let depth = 100;
        let source = format!("{}T{}", "A< ".repeat(depth), " >".repeat(depth));
        let ((ty, span), next) = clean_with(interner, &source);
        interner = next;
        assert_eq!(span, 0..source.len());
        let mut level = 0;
        let mut node = &ty;
        while let [(next, _)] = params(node) {
            level += 1;
            node = next;
        }
        assert_eq!(level, depth);

        let args = vec!["A"; 1000].join(", ");
        let source = format!("T<{args}>");
        let ((ty, span), _) = clean_with(interner, &source);
        assert_eq!(span, 0..source.len());
        assert_eq!(params(&ty).len(), 1000);
    }

    #[test]
    fn test_type_arguments_may_wrap_lines() {
        let mut interner = Interner::new();
        for (source, spans, end) in [
            ("Map<\nK,\nV\n>", vec![5..6, 8..9], 11),
            ("Map<K\n,V>", vec![4..5, 7..8], 9),
            ("Map<K,\nV>", vec![4..5, 7..8], 9),
            ("Map<\n\nK\n\n,\n\nV\n\n>", vec![6..7, 12..13], 16),
        ] {
            let ((ty, span), next) = clean_with(interner, source);
            interner = next;
            assert_eq!(param_spans(&ty), spans, "{source:?}");
            assert_eq!(span, 0..end, "{source:?}");
        }
    }

    #[test]
    fn test_a_trailing_comma_is_allowed() {
        let mut interner = Interner::new();
        for (source, spans, end) in [
            ("Map<K, V,>", vec![4..5, 7..8], 10),
            ("Map<K,>", vec![4..5], 7),
            ("Map<K,\n>", vec![4..5], 8),
            ("Map<K, V, W,>", vec![4..5, 7..8, 10..11], 13),
        ] {
            let ((ty, span), next) = clean_with(interner, source);
            interner = next;
            assert_eq!(param_spans(&ty), spans, "{source:?}");
            assert_eq!(span, 0..end, "{source:?}");
        }
    }

    #[test]
    fn test_a_doubled_comma_is_a_warning_and_keeps_the_arguments() {
        let mut interner = Interner::new();
        for (source, spans, label) in [
            ("Map<K,,V>", vec![4..5, 7..8], 6..7),
            ("Map<K,,>", vec![4..5], 6..7),
            ("Map<K, V,, W>", vec![4..5, 7..8, 11..12], 9..10),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome), ["expected type argument"], "{source}");
            assert!(
                matches!(outcome.diagnostics[0].severity, Severity::Warning),
                "{source}"
            );
            assert_eq!(label_spans(&outcome), vec![label], "{source}");
            let (ty, _) = outcome.ty.expect(source);
            assert_eq!(param_spans(&ty), spans, "{source}");
        }
    }

    #[test]
    fn test_each_extra_comma_gets_its_own_warning() {
        let outcome = run("Map<K,,,V>");
        assert_eq!(
            messages(&outcome),
            ["expected type argument", "expected type argument"]
        );
        assert_eq!(label_spans(&outcome), vec![6..7, 7..8]);
        assert_eq!(param_spans(&outcome.ty.unwrap().0), vec![4..5, 8..9]);
    }

    // ---- Errors ----

    #[test]
    fn test_a_bad_argument_list_keeps_the_name_and_the_arguments_read_so_far() {
        let mut interner = Interner::new();
        for (source, message, label, kept) in [
            ("List<>", "expected type argument", 5..6, 0),
            ("List<)>", "expected type argument", 5..6, 0),
            ("List<;>", "expected type argument", 5..6, 0),
            ("List<,Num>", "expected type argument", 5..6, 0),
            ("List<", "expected type argument", 5..5, 0),
            ("List<Num", "expected '>'", 8..8, 1),
            ("List<Num Str>", "expected '>'", 9..12, 1),
            ("List<Num;", "expected '>'", 8..9, 1),
            ("Map<K, V", "expected '>'", 8..8, 2),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome), [message], "{source}");
            assert_eq!(label_spans(&outcome), vec![label], "{source}");
            let (ty, _) = outcome.ty.expect(source);
            assert_eq!(segments(source, &ty).len(), 1, "{source}");
            assert_eq!(params(&ty).len(), kept, "{source}");
        }
    }

    // ---- Spans hold for every source ----

    #[test]
    fn test_spans_of_valid_and_invalid_types_stay_inside_the_source() {
        let mut interner = Interner::new();
        for source in [
            "Num",
            "List<Num>",
            "Map<String, List<Num> >",
            "A<B<C<D> > >",
            "Map<\nK,\n V\n>",
            "Map<K, V,>",
            "Map<K,,V>",
            "List<>",
            "List<",
            "List<Num",
            "List<Num Str>",
            "List<,Num>",
            "\n\nList<Num>\n",
            "List<T: A with B>",
            "List<T: A with B with C>",
            "List<T: A\nwith B\n>",
            "List<T: A<X> with B<Y>>",
            "List<T: A with>",
            "List<T: A with, U>",
            "List<T: with B>",
            "List<T: A with U: B>",
        ] {
            interner = check_source_with(interner, source);
        }
    }

    #[test]
    fn test_parse_never_panics_on_cut_types() {
        let mut interner = Interner::new();
        for source in [
            "Map<String, List<Num> >",
            "A<B<C<D> > >",
            "Map<\nK,\n V,\n>",
            "List<Num>>",
            "Map<K: A with B, V: C with D>",
            "List<T: A with B with C>",
        ] {
            for end in 0..=source.len() {
                interner = check_source_with(interner, &source[..end]);
            }
            for start in 0..=source.len() {
                interner = check_source_with(interner, &source[start..]);
            }
        }
    }

    #[test]
    fn test_parse_never_panics_on_type_token_soup() {
        const TOKENS: [&str; 16] = [
            "A", "B", "<", ">", ">>", ",", "\n", "1", "?", "&", "(", ")", ":", "Func", "mut",
            "\"s\"",
        ];
        let mut sources = vec![String::new()];
        let mut layer = vec![String::new()];
        for _ in 0..4 {
            let mut next = Vec::new();
            for prefix in &layer {
                for token in TOKENS {
                    next.push(format!("{prefix} {token}"));
                }
            }
            sources.extend(next.iter().cloned());
            layer = next;
        }
        let mut interner = Interner::new();
        for source in &sources {
            interner = check_source_with(interner, source);
        }
    }

    /// The main soup is too shallow to reach a bound, so this one starts inside
    /// a type argument list that already holds a bound.
    #[test]
    fn test_parse_never_panics_on_with_binding_soup() {
        const TOKENS: [&str; 8] = ["with", "A", "B", ",", ">", "<", ":", "\n"];
        let mut sources = vec![String::from("List<T: A")];
        let mut layer = sources.clone();
        for _ in 0..5 {
            let mut next = Vec::new();
            for prefix in &layer {
                for token in TOKENS {
                    next.push(format!("{prefix} {token}"));
                }
            }
            sources.extend(next.iter().cloned());
            layer = next;
        }
        let mut interner = Interner::new();
        for source in &sources {
            interner = check_source_with(interner, source);
        }
    }

    // ---- Dotted paths ----

    #[test]
    fn test_a_dotted_path_has_one_segment_per_name() {
        let mut interner = Interner::new();
        for (source, spans, end) in [
            ("geo.Point", vec![0..3, 4..9], 9),
            ("a.b.c", vec![0..1, 2..3, 4..5], 5),
            ("geo . Point", vec![0..3, 6..11], 11),
        ] {
            let ((ty, span), next) = clean_bounded_with(interner, source);
            interner = next;
            assert_eq!(segment_spans(&ty), spans, "{source}");
            assert_eq!(span, 0..end, "{source}");
        }

        let source = "geo.Point<Num>";
        let ((ty, span), _) = clean_bounded_with(interner, source);
        assert_eq!(segments(source, &ty), ["geo", "Point"]);
        assert_eq!(param_spans(&ty), vec![10..13]);
        assert_eq!(span, 0..14);
    }

    #[test]
    fn test_any_identifier_can_be_a_segment() {
        let mut interner = Interner::new();
        for source in [
            "geo.Point",
            "Geo.point",
            "a.b",
            "x.y_z",
            "a1.b2",
            "std.io.Fmt",
        ] {
            let ((ty, span), next) = clean_bounded_with(interner, source);
            interner = next;
            let expected: Vec<_> = source.split('.').collect();
            assert_eq!(segments(source, &ty), expected, "{source}");
            assert_eq!(span, 0..source.len(), "{source}");
        }
    }

    #[test]
    fn test_a_path_can_have_many_segments() {
        let mut interner = Interner::new();
        for count in [2, 3, 10, 100] {
            let source = vec!["a"; count].join(".");
            let (result, next) = clean_bounded_with(interner, &source);
            interner = next;
            assert_eq!(segments(&source, &result.0), vec!["a"; count]);
            assert_eq!(result.1, 0..source.len());
            check_type(&source, &result);
        }
    }

    #[test]
    fn test_the_type_after_a_dotted_path_is_left_unread() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("geo.Point x", "x"),
            ("geo.Point, y", ", y"),
            ("geo.Point>", ">"),
            ("geo.Point\nx", "\nx"),
            ("geo.Point {}", "{}"),
        ] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.ty.expect(source).1, 0..9, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }

    #[test]
    fn test_type_arguments_can_be_dotted_paths() {
        let mut interner = Interner::new();
        let source = "List<geo.Point>";
        let ((ty, span), next) = clean_bounded_with(interner, source);
        interner = next;
        assert_eq!(span, 0..15);
        assert_eq!(param_spans(&ty), vec![5..14]);
        let arg = &params(&ty)[0].0;
        assert_eq!(segments(source, arg), ["geo", "Point"]);
        assert_eq!(segment_spans(arg), vec![5..8, 9..14]);

        let source = "Map<a.K, b.V>";
        let ((ty, span), next) = clean_bounded_with(interner, source);
        interner = next;
        assert_eq!(span, 0..13);
        assert_eq!(param_spans(&ty), vec![4..7, 9..12]);

        let source = "geo.List<geo.Point>";
        let ((ty, span), next) = clean_bounded_with(interner, source);
        interner = next;
        assert_eq!(span, 0..19);
        assert_eq!(segment_spans(&ty), vec![0..3, 4..8]);
        assert_eq!(param_spans(&ty), vec![9..18]);
        assert_eq!(segment_spans(&params(&ty)[0].0), vec![9..12, 13..18]);

        let source = "a.B<c.D<e.F> >";
        let ((ty, span), _) = clean_bounded_with(interner, source);
        assert_eq!(span, 0..14);
        assert_eq!(param_spans(&ty), vec![4..12]);
        assert_eq!(param_spans(&params(&ty)[0].0), vec![8..11]);
    }

    #[test]
    fn test_type_arguments_end_a_path() {
        let source = "a.B<C>.D";
        let outcome = run_bounded(source);
        assert!(outcome.diagnostics.is_empty());
        let (ty, span) = outcome.ty.unwrap();
        assert_eq!(span, 0..6);
        assert_eq!(segments(source, &ty), ["a", "B"]);
        assert_eq!(param_spans(&ty), vec![4..5]);
        assert_eq!(outcome.rest, ".D");
    }

    #[test]
    fn test_a_range_token_is_not_a_dot() {
        let mut interner = Interner::new();
        for (source, rest) in [("geo..Point", "..Point"), ("geo...Point", "...Point")] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source}");
            let (ty, span) = outcome.ty.unwrap();
            assert_eq!(segments(source, &ty), ["geo"], "{source}");
            assert_eq!(span, 0..3, "{source}");
            assert_eq!(outcome.rest, rest, "{source}");
        }
    }

    #[test]
    fn test_a_dot_without_a_name_is_reported() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("geo.", 4..4),
            ("geo.1", 4..5),
            ("geo.<Num>", 4..5),
            ("geo.class", 4..9),
            ("geo._x", 4..6),
            ("geo.Point.", 10..10),
        ] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome)[0], "expected type name", "{source}");
            assert_eq!(label_spans(&outcome)[0], label, "{source}");
            let (ty, _) = outcome.ty.expect(source);
            assert_eq!(segments(source, &ty)[0], "geo", "{source}");
        }
    }

    #[test]
    fn test_a_dot_in_an_argument_list_is_reported_and_the_list_goes_on() {
        let source = "Map<a., b.V>";
        let outcome = run_bounded(source);
        assert_eq!(messages(&outcome)[0], "expected type name");
        assert_eq!(label_spans(&outcome)[0], 6..7);
        check_outcome(source, &outcome);
    }

    #[test]
    fn test_spans_of_dotted_types_stay_inside_the_source() {
        let mut interner = Interner::new();
        for source in [
            "geo.Point",
            "geo.Point<a.B, c.D<e.F> >",
            "geo.",
            "geo.1",
            "a.b.c.",
            "List<geo.>",
            "Map<a., b.V>",
            "geo..Point",
            "a.B<C>.D",
            "\n\ngeo.Point\n",
        ] {
            interner = check_source_bounded(interner, source);
        }
    }

    #[test]
    fn test_parse_never_panics_on_cut_dotted_types() {
        let mut interner = Interner::new();
        for source in [
            "geo.Point<a.B, c.D<e.F> >",
            "a.b.c.d",
            "std.io.Fmt<x.Y,\n z.W,>",
        ] {
            for end in 0..=source.len() {
                interner = check_source_bounded(interner, &source[..end]);
            }
            for start in 0..=source.len() {
                interner = check_source_bounded(interner, &source[start..]);
            }
        }
    }

    #[test]
    fn test_parse_never_panics_on_dotted_token_soup() {
        let mut interner = Interner::new();
        const TOKENS: [&str; 8] = ["a", "B", ".", "<", ">", ",", "\n", "?"];
        let mut sources = vec![String::new()];
        let mut layer = vec![String::new()];
        for _ in 0..4 {
            let mut next = Vec::new();
            for prefix in &layer {
                for token in TOKENS {
                    next.push(format!("{prefix} {token}"));
                }
            }
            sources.extend(next.iter().cloned());
            layer = next;
        }
        for source in &sources {
            interner = check_source_bounded(interner, source);
        }
    }

    #[test]
    fn test_an_option_is_a_question_mark_before_a_type() {
        let mut interner = Interner::new();
        for (source, span, inner) in [
            ("?Num", 0..4, 1..4),
            ("? Num", 0..5, 2..5),
            ("?List<Num>", 0..10, 1..10),
        ] {
            let ((ty, got), next) = clean_with(interner, source);
            interner = next;
            assert_eq!(got, span, "{source}");
            assert_eq!(optional_inner(&ty).1, inner, "{source}");
        }

        let source = "List<?Num>";
        let ((ty, span), next) = clean_with(interner, source);
        interner = next;
        assert_eq!(span, 0..10);
        assert_eq!(param_spans(&ty), vec![5..9]);
        assert_eq!(optional_inner(&params(&ty)[0].0).1, 6..9);

        let source = "Map<K, ?V>";
        let ((ty, span), _) = clean_with(interner, source);
        assert_eq!(span, 0..10);
        assert_eq!(param_spans(&ty), vec![4..5, 7..9]);
        assert_eq!(optional_inner(&params(&ty)[1].0).1, 8..9);
    }

    #[test]
    fn test_a_question_mark_after_a_type_is_left_for_the_caller() {
        let mut interner = Interner::new();
        for (source, span, rest) in [
            ("Num?", 0..3, "?"),
            ("Num ?", 0..3, "?"),
            ("List<Num>? x", 0..9, "? x"),
            ("?Num?", 0..4, "?"),
            ("?Num ? a : b", 0..4, "? a : b"),
            ("geo.Path ? a : b", 0..8, "? a : b"),
        ] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            assert_eq!(outcome.ty.expect(source).1, span, "{source:?}");
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }

    #[test]
    fn test_an_option_of_an_option_is_an_error() {
        let mut interner = Interner::new();
        for source in ["??Num", "???Num", "? ?Num"] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(!outcome.diagnostics.is_empty(), "{source}");
            assert!(outcome.ty.is_some(), "{source}");
            interner = check_source_with(interner, source);
        }
    }

    #[test]
    fn test_a_question_mark_without_a_type_is_an_error() {
        let mut interner = Interner::new();
        for source in ["?", "?)", "?,", "?>", "? 1"] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(!outcome.diagnostics.is_empty(), "{source}");
            interner = check_source_with(interner, source);
        }
    }

    #[test]
    fn test_an_option_of_a_dotted_path() {
        let mut interner = Interner::new();
        for (source, span, inner) in [
            ("?geo.Path", 0..9, 1..9),
            ("? geo.Path", 0..10, 2..10),
            ("?geo.Path<Num>", 0..14, 1..14),
        ] {
            let ((ty, got), next) = clean_bounded_with(interner, source);
            interner = next;
            assert_eq!(got, span, "{source}");
            let inner_type = optional_inner(&ty);
            assert_eq!(inner_type.1, inner, "{source}");
            assert_eq!(segments(source, &inner_type.0)[0], "geo", "{source}");
        }
    }

    #[test]
    fn test_an_option_of_an_option_of_a_dotted_path_is_an_error() {
        let mut interner = Interner::new();
        for source in ["??geo.Path", "???geo.Path"] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert!(!outcome.diagnostics.is_empty(), "{source}");
            let (ty, _) = outcome.ty.clone().unwrap();
            assert!(matches!(ty, Type::Optional(_)), "{source}");
            check_outcome(source, &outcome);
        }
    }

    // ---- Function types ----

    #[test]
    fn test_a_function_type() {
        let mut interner = Interner::new();
        for (source, params_at, ret_at, span) in [
            ("Func(Num)", vec![5..8], None, 0..9),
            ("Func()", vec![], None, 0..6),
            (
                "Func(Num, String): Num",
                vec![5..8, 10..16],
                Some(19..22),
                0..22,
            ),
            ("Func(Num):Num", vec![5..8], Some(10..13), 0..13),
        ] {
            let ((ty, got), next) = clean_with(interner, source);
            interner = next;
            let (params, ret, is_block) = function(&ty);
            assert!(!is_block, "{source}");
            assert_eq!(got, span, "{source}");
            let spans: Vec<_> = params.iter().map(|(_, s)| s.clone()).collect();
            assert_eq!(spans, params_at, "{source}");
            assert_eq!(ret.map(|(_, s)| s.clone()), ret_at, "{source}");
        }
    }

    #[test]
    fn test_an_option_marker_applies_to_what_follows_it() {
        let mut interner = Interner::new();
        // An option of the whole function type.
        let ((ty, span), next) = clean_with(interner, "?Func(Num): Num");
        interner = next;
        assert_eq!(span, 0..15);
        let inner = optional_inner(&ty);
        assert_eq!(inner.1, 1..15);
        let (_, ret, _) = function(&inner.0);
        let ret = ret.unwrap();
        assert_eq!(ret.1, 12..15);
        assert!(matches!(ret.0, Type::Path { .. }));

        // A function that returns an option.
        let ((ty, span), next) = clean_with(interner, "Func(Num): ?Num");
        interner = next;
        assert_eq!(span, 0..15);
        let (_, ret, _) = function(&ty);
        let ret = ret.unwrap();
        assert_eq!(ret.1, 11..15);
        assert_eq!(optional_inner(&ret.0).1, 12..15);

        // A function that takes an option.
        let ((ty, _), _) = clean_with(interner, "Func(?Num): Num");
        let (params, _, _) = function(&ty);
        assert_eq!(params[0].1, 5..9);
        assert_eq!(optional_inner(&params[0].0).1, 6..9);
    }

    #[test]
    fn test_a_function_type_can_use_dotted_paths() {
        let source = "Func(geo.Point): geo.Result";
        let (ty, span) = clean_bounded(source);
        assert_eq!(span, 0..27);
        let (params, ret, _) = function(&ty);
        assert_eq!(segments(source, &params[0].0), ["geo", "Point"]);
        assert_eq!(segments(source, &ret.unwrap().0), ["geo", "Result"]);
    }

    #[test]
    fn test_function_types_nest() {
        let (ty, _) = clean("Func(Func(Num): Num): Num");
        let (params, ret, _) = function(&ty);
        assert!(ret.is_some());
        assert!(matches!(params[0].0, Type::Function { .. }));
    }

    #[test]
    fn test_a_block_type_is_a_function_type_that_cannot_escape() {
        let mut interner = Interner::new();
        for (source, has_ret) in [("Block(Num)", false), ("Block(): String", true)] {
            let ((ty, _), next) = clean_with(interner, source);
            interner = next;
            let (_, ret, is_block) = function(&ty);
            assert!(is_block, "{source}");
            assert_eq!(ret.is_some(), has_ret, "{source}");
        }
    }

    #[test]
    fn test_a_borrow_of_a_dotted_path() {
        let source = "&mut geo.Point";
        let (ty, span) = clean_bounded(source);
        assert_eq!(span, 0..14);
        match &ty {
            Type::RefMut(inner) => {
                assert_eq!(inner.1, 5..14);
                assert_eq!(segments(source, &inner.0), ["geo", "Point"]);
            }
            other => panic!("expected a mutable borrow, found {other:?}"),
        }
    }

    #[test]
    fn test_a_borrow_type() {
        let mut interner = Interner::new();
        let ((ty, span), next) = clean_with(interner, "&String");
        interner = next;
        assert_eq!(span, 0..7);
        assert!(matches!(&ty, Type::Ref(inner) if inner.1 == (1..7)));

        let ((ty, span), next) = clean_with(interner, "&mut List<Num>");
        interner = next;
        assert_eq!(span, 0..14);
        assert!(matches!(&ty, Type::RefMut(inner) if inner.1 == (5..14)));

        let ((ty, span), _) = clean_with(interner, "& String");
        assert_eq!(span, 0..8);
        assert!(matches!(&ty, Type::Ref(inner) if inner.1 == (2..8)));
    }

    #[test]
    fn test_a_borrow_without_a_type_is_an_error() {
        let mut interner = Interner::new();
        for source in ["&", "&mut", "&)"] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(!outcome.diagnostics.is_empty(), "{source}");
            interner = check_source_with(interner, source);
        }
    }

    #[test]
    fn test_never_and_self_are_their_own_types() {
        let mut interner = Interner::new();
        let ((ty, span), next) = clean_with(interner, "Never");
        interner = next;
        assert_eq!((ty, span), (Type::Never, 0..5));
        let ((ty, span), next) = clean_with(interner, "Self");
        interner = next;
        assert_eq!((ty, span), (Type::TypeSelf(vec![]), 0..4));

        let ((ty, _), next) = clean_with(interner, "List<Self>");
        interner = next;
        assert_eq!(params(&ty)[0], (Type::TypeSelf(vec![]), 5..9));
        let ((ty, _), _) = clean_with(interner, "?Never");
        assert_eq!(optional_inner(&ty).0, Type::Never);
    }

    #[test]
    fn test_parentheses_group_a_type() {
        let mut interner = Interner::new();
        for source in ["(Num)", "((Num))"] {
            let ((ty, _), next) = clean_with(interner, source);
            interner = next;
            assert_eq!(segments(source, &ty), ["Num"], "{source}");
        }
        let ((ty, _), next) = clean_with(interner, "?(Num)");
        interner = next;
        assert!(matches!(optional_inner(&ty).0, Type::Path { .. }));
        let ((ty, _), _) = clean_with(interner, "(?Num)");
        assert!(matches!(optional_inner(&ty).0, Type::Path { .. }));
    }

    #[test]
    fn test_an_unclosed_parenthesis_is_an_error() {
        let (outcome, interner) = run_with(Interner::new(), "(Num");
        assert!(!outcome.diagnostics.is_empty());
        check_source_with(interner, "(Num");
    }

    #[test]
    fn test_a_type_argument_can_be_a_constant() {
        let mut interner = Interner::new();
        let ((ty, span), next) = clean_with(interner, "Array<U64, 8>");
        interner = next;
        assert_eq!(span, 0..13);
        assert_eq!(param_spans(&ty), vec![6..9, 11..12]);
        assert!(matches!(params(&ty)[1].0, Type::Const(_)));

        let ((ty, span), _) = clean_with(interner, "Tagged<\"user\", 8>");
        assert_eq!(span, 0..17);
        assert_eq!(param_spans(&ty), vec![7..13, 15..16]);
        assert!(params(&ty).iter().all(|(t, _)| matches!(t, Type::Const(_))));
    }

    // ---- A closing `>` that the lexer joined to the next character ----

    #[test]
    fn test_a_greater_equal_token_closes_an_argument_list() {
        let outcome = run("A<B>= 1");
        assert!(outcome.diagnostics.is_empty(), "{:?}", outcome.diagnostics);
        let (ty, span) = outcome.ty.expect("no type was parsed");
        assert_eq!(span, 0..4);
        assert_eq!(param_spans(&ty), vec![2..3]);
        assert_eq!(outcome.rest, "= 1");
    }

    #[test]
    fn test_a_shift_token_and_a_greater_equal_token_close_three_lists() {
        let outcome = run("A<B<C<D>>>= 1");
        assert!(outcome.diagnostics.is_empty(), "{:?}", outcome.diagnostics);
        let (ty, span) = outcome.ty.expect("no type was parsed");
        assert_eq!(span, 0..10);
        assert_eq!(param_spans(&ty), vec![2..9]);
        let b = &params(&ty)[0].0;
        assert_eq!(param_spans(b), vec![4..8]);
        assert_eq!(param_spans(&params(b)[0].0), vec![6..7]);
        assert_eq!(outcome.rest, "= 1");
    }

    #[test]
    fn test_a_shift_token_closes_two_argument_lists() {
        let mut interner = Interner::new();
        let source = "List<List<Num>>";
        let ((ty, span), next) = clean_with(interner, source);
        interner = next;
        assert_eq!(span, 0..15);
        assert_eq!(param_spans(&ty), vec![5..14]);
        assert_eq!(param_spans(&params(&ty)[0].0), vec![10..13]);

        let source = "Map<K, List<V>>";
        let ((ty, span), next) = clean_with(interner, source);
        interner = next;
        assert_eq!(span, 0..15);
        assert_eq!(param_spans(&ty), vec![4..5, 7..14]);

        let source = "A<B<C<D>>>";
        let ((ty, span), _) = clean_with(interner, source);
        assert_eq!(span, 0..10);
        assert_eq!(param_spans(&ty), vec![2..9]);
        let b = &params(&ty)[0].0;
        assert_eq!(param_spans(b), vec![4..8]);
        assert_eq!(param_spans(&params(b)[0].0), vec![6..7]);
    }

    #[test]
    fn test_a_closing_shift_token_leaves_its_second_half_unread() {
        let outcome = run("List<Num>> x");
        assert!(outcome.diagnostics.is_empty());
        assert_eq!(outcome.ty.unwrap().1, 0..9);
        assert_eq!(outcome.rest, "> x");
    }

    // ---- Bounds ----

    /// The name and the binding of a bound, as source text.
    fn bound_texts<'a>(source: &'a str, ty: &Type) -> (&'a str, &'a str) {
        match ty {
            Type::Bound { name, binding } => (&source[name.1.clone()], &source[binding.1.clone()]),
            other => panic!("{source:?}: expected a bound, found {other:?}"),
        }
    }

    #[test]
    fn test_a_bound_has_a_name_and_a_binding() {
        let mut interner = Interner::new();
        for (source, name, binding) in [
            ("T: Comparable", "T", "Comparable"),
            ("T:Comparable", "T", "Comparable"),
            ("K: Hashable<Num>", "K", "Hashable<Num>"),
            ("T: List<U>", "T", "List<U>"),
            ("T: geo.Shape", "T", "geo.Shape"),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, "", "{source:?}");
            let result = expect_clean(source, outcome);
            assert_eq!(result.1, 0..source.len(), "{source:?}");
            assert_eq!(
                bound_texts(source, &result.0),
                (name, binding),
                "{source:?}"
            );
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_bound_name_and_binding_spans() {
        let source = "K: Hashable<Num>";
        let (ty, _) = clean_argument(source);
        let Type::Bound { name, binding } = &ty else {
            panic!("expected a bound");
        };
        assert_eq!(name.1, 0..1);
        assert_eq!(binding.1, 3..16);
    }

    #[test]
    fn test_a_bound_may_wrap_after_the_colon() {
        let mut interner = Interner::new();
        for source in ["T:\nComparable", "T:\n\nComparable"] {
            let (result, next) = clean_argument_with(interner, source);
            interner = next;
            assert_eq!(
                bound_texts(source, &result.0),
                ("T", "Comparable"),
                "{source:?}"
            );
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_bound_ends_before_the_next_token() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("T: Comparable, U", ", U"),
            ("T: Comparable) x", ") x"),
            ("T: Comparable> y", "> y"),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, rest, "{source:?}");
            let (_, span) = expect_clean(source, outcome);
            assert_eq!(span, 0..13, "{source:?}");
        }
    }

    #[test]
    fn test_a_single_name_is_not_a_bound() {
        let mut interner = Interner::new();
        for source in ["T", "K"] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            assert_eq!(segments(source, &result.0), vec![source], "{source:?}");
        }
    }

    #[test]
    fn test_a_colon_after_a_name_is_not_a_bound_outside_type_arguments() {
        let mut interner = Interner::new();
        for source in ["T: Comparable", "K:Hashable"] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert!(outcome.diagnostics.is_empty(), "{source:?}");
            let (ty, span) = outcome.ty.expect(source);
            assert_eq!(segments(source, &ty), [&source[..1]], "{source:?}");
            assert_eq!(span, 0..1, "{source:?}");
            assert_eq!(outcome.rest, &source[1..], "{source:?}");
        }
    }

    #[test]
    fn test_a_bound_without_a_binding_is_reported() {
        let mut interner = Interner::new();
        for source in ["T:", "T: ", "T:\n"] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert!(outcome.ty.is_none(), "{source:?}");
            assert_eq!(
                messages(&outcome)[0],
                "expected type expression",
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_a_dotted_name_cannot_be_bound() {
        let mut interner = Interner::new();
        for source in ["a.B: C", "T.U: V"] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert!(outcome.ty.is_none(), "{source:?}");
            assert_eq!(
                messages(&outcome),
                ["invalid type expression"],
                "{source:?}"
            );
            assert!(outcome.rest.starts_with(':'), "{source:?}");
        }
    }

    #[test]
    fn test_bounds_inside_type_arguments() {
        let mut interner = Interner::new();
        for (source, bounds) in [
            ("List<T: Comparable>", vec![("T", "Comparable")]),
            (
                "Map<K: Hashable, V: Comparable>",
                vec![("K", "Hashable"), ("V", "Comparable")],
            ),
            ("List<T: Comparable<T>>", vec![("T", "Comparable<T>")]),
        ] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            let found: Vec<_> = params(&result.0)
                .iter()
                .map(|(arg, _)| bound_texts(source, arg))
                .collect();
            assert_eq!(found, bounds, "{source:?}");
            check_type(source, &result);
        }
    }
    // ---- With bindings ----

    /// The source text of each bound that `with` joins, left to right, however
    /// the `with` nodes nest. A bound without `with` is one bound.
    fn with_leaves<'a>(source: &'a str, ty: &Spanned<Type>) -> Vec<&'a str> {
        match &ty.0 {
            Type::Bound { binding, .. } => with_leaves(source, binding),
            Type::With { left, binding } => {
                let mut leaves = with_leaves(source, left);
                leaves.extend(with_leaves(source, binding));
                leaves
            }
            _ => vec![&source[ty.1.clone()]],
        }
    }

    /// The name a bound introduces, whether the bound holds the `with` or sits
    /// on its left.
    fn bound_name<'a>(source: &'a str, ty: &Type) -> &'a str {
        match ty {
            Type::Bound { name, .. } => &source[name.1.clone()],
            Type::With { left, .. } => bound_name(source, &left.0),
            other => panic!("{source:?}: expected a bound, found {other:?}"),
        }
    }

    /// The span and the two sides of the outermost `with` of a type, looking
    /// through a bound.
    fn with_parts(ty: &Spanned<Type>) -> (&Span, &Spanned<Type>, &Spanned<Type>) {
        match &ty.0 {
            Type::Bound { binding, .. } => with_parts(binding),
            Type::With { left, binding } => (&ty.1, &**left, &**binding),
            other => panic!("expected a with binding, found {other:?}"),
        }
    }

    #[test]
    fn test_a_with_binding_keeps_the_name_and_every_bound() {
        let mut interner = Interner::new();
        for (source, name, bounds) in [
            ("T: A with B", "T", vec!["A", "B"]),
            ("T:A with B", "T", vec!["A", "B"]),
            (
                "K: Hashable<Num> with Copy",
                "K",
                vec!["Hashable<Num>", "Copy"],
            ),
            (
                "T: geo.Shape with geo.Hashable",
                "T",
                vec!["geo.Shape", "geo.Hashable"],
            ),
            (
                "T: List<U> with Map<K, V>",
                "T",
                vec!["List<U>", "Map<K, V>"],
            ),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, "", "{source:?}");
            let result = expect_clean(source, outcome);
            assert_eq!(result.1, 0..source.len(), "{source:?}");
            assert_eq!(bound_name(source, &result.0), name, "{source:?}");
            assert_eq!(with_leaves(source, &result), bounds, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_with_binding_spans_from_its_left_side_to_its_right_side() {
        let mut interner = Interner::new();
        for (source, left, right) in [
            ("T: A with B", "A", "B"),
            ("T: A<X> with B<Y>", "A<X>", "B<Y>"),
            ("T: a.A with b.B", "a.A", "b.B"),
            ("T: A\nwith B", "A", "B"),
            ("T: A with\nB", "A", "B"),
            ("T: A\n\nwith\n\nB", "A", "B"),
        ] {
            let (result, next) = clean_argument_with(interner, source);
            interner = next;
            let (span, found_left, found_right) = with_parts(&result);
            let found = &source[found_left.1.clone()];
            assert!(found.ends_with(left), "{source:?}: left side {found:?}");
            assert_eq!(&source[found_right.1.clone()], right, "{source:?}");
            assert_eq!(*span, found_left.1.start..found_right.1.end, "{source:?}");
        }
    }

    #[test]
    fn test_a_with_binding_may_wrap_around_with() {
        let mut interner = Interner::new();
        for source in [
            "T: A\nwith B",
            "T: A with\nB",
            "T: A\nwith\nB",
            "T: A\n\nwith\n\nB",
            "T:\nA\nwith\nB",
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, "", "{source:?}");
            let result = expect_clean(source, outcome);
            assert_eq!(with_leaves(source, &result), ["A", "B"], "{source:?}");
        }
    }

    #[test]
    fn test_a_with_binding_ends_before_the_next_token() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("T: A with B, U", ", U"),
            ("T: A with B) x", ") x"),
            ("T: A with B> y", "> y"),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, rest, "{source:?}");
            let (_, span) = expect_clean(source, outcome);
            assert_eq!(span.end, 11, "{source:?}");
        }
    }

    #[test]
    fn test_a_bound_ends_at_its_last_token_not_at_a_newline_after_it() {
        let mut interner = Interner::new();
        for (source, end) in [
            ("T: A\n, U", 4),
            ("T: A\nfoo", 4),
            ("T: A\n\n, U", 4),
            ("T: A<X>\n, U", 7),
            ("T: A with B\n, U", 11),
        ] {
            let ((_, span), next) = clean_argument_with(interner, source);
            interner = next;
            assert_eq!(span.end, end, "{source:?}");
        }
    }

    #[test]
    fn test_with_bindings_chain() {
        let mut interner = Interner::new();
        for (source, bounds) in [
            ("T: A with B with C", vec!["A", "B", "C"]),
            ("T: A with B with C with D", vec!["A", "B", "C", "D"]),
            ("T: A<X> with b.B with C<Y>", vec!["A<X>", "b.B", "C<Y>"]),
            ("T: A\nwith B\nwith C", vec!["A", "B", "C"]),
            ("T: A with B\nwith\nC", vec!["A", "B", "C"]),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(outcome.rest, "", "{source:?}");
            let result = expect_clean(source, outcome);
            assert_eq!(result.1, 0..source.len(), "{source:?}");
            assert_eq!(with_leaves(source, &result), bounds, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_with_bindings_inside_type_arguments() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("List<T: A with B>", vec![vec!["A", "B"]]),
            (
                "Map<K: A with B, V: C with D>",
                vec![vec!["A", "B"], vec!["C", "D"]],
            ),
            ("Map<K: A with B, V>", vec![vec!["A", "B"], vec!["V"]]),
            ("Map<K, V: C with D>", vec![vec!["K"], vec!["C", "D"]]),
            ("List<T: A\nwith B\n>", vec![vec!["A", "B"]]),
            ("List<T: A with B,>", vec![vec!["A", "B"]]),
        ] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            let found: Vec<_> = params(&result.0)
                .iter()
                .map(|argument| with_leaves(source, argument))
                .collect();
            assert_eq!(found, arguments, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_chained_with_bindings_inside_type_arguments() {
        let mut interner = Interner::new();
        for (source, arguments) in [
            ("List<T: A with B with C>", vec![vec!["A", "B", "C"]]),
            (
                "Map<K: A with B with C, V: D>",
                vec![vec!["A", "B", "C"], vec!["D"]],
            ),
            (
                "Map<K: A with B, V: C with D with E>",
                vec![vec!["A", "B"], vec!["C", "D", "E"]],
            ),
        ] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            let found: Vec<_> = params(&result.0)
                .iter()
                .map(|argument| with_leaves(source, argument))
                .collect();
            assert_eq!(found, arguments, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_with_is_not_read_after_a_name_that_is_not_bound() {
        let mut interner = Interner::new();
        for source in ["A with B", "T with B"] {
            for is_type_arg in [false, true] {
                let (outcome, next) = run_as_with(interner, source, is_type_arg);
                interner = next;
                assert!(outcome.diagnostics.is_empty(), "{source:?}");
                let rest = outcome.rest.clone();
                let (ty, span) = outcome.ty.expect(source);
                assert_eq!(segments(source, &ty), [&source[..1]], "{source:?}");
                assert_eq!(span, 0..1, "{source:?}");
                assert_eq!(rest, &source[2..], "{source:?}");
            }
        }
    }

    #[test]
    fn test_a_bound_is_not_read_outside_type_arguments_with_a_with() {
        let source = "T: A with B";
        let outcome = run(source);
        assert!(outcome.diagnostics.is_empty());
        assert_eq!(outcome.rest, ": A with B");
        let (ty, span) = outcome.ty.expect(source);
        assert_eq!(segments(source, &ty), ["T"]);
        assert_eq!(span, 0..1);
    }

    #[test]
    fn test_a_plain_type_argument_can_not_take_a_with() {
        let mut interner = Interner::new();
        for source in ["List<A with B>", "List<T with B>"] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome), ["expected '>'"], "{source:?}");
            assert_eq!(outcome.rest, "with B>", "{source:?}");
        }
    }

    #[test]
    fn test_a_colon_after_a_with_binding_is_reported() {
        let source = "List<T: A with U: B>";
        let outcome = run(source);
        assert_eq!(messages(&outcome), ["expected '>'"]);
        assert!(outcome.rest.starts_with(':'), "{:?}", outcome.rest);
    }

    #[test]
    fn test_a_with_without_a_type_is_reported() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("T: A with", ""),
            ("T: A with ", ""),
            ("T: A with\n", ""),
            ("T: A with ,", ","),
            ("T: A with\n,", ","),
            ("T: A with )", ")"),
            ("T: A with >", ">"),
            ("T: A with }", "}"),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(
                messages(&outcome),
                ["expected type after 'with'"],
                "{source:?}"
            );
            assert_eq!(outcome.rest, rest, "{source:?}");
            check_outcome(source, &outcome);
        }
        let (outcome, _) = run_with(interner, "List<T: A with>");
        assert_eq!(messages(&outcome), ["expected type after 'with'"]);
        check_outcome("List<T: A with>", &outcome);
    }

    #[test]
    fn test_a_chained_with_without_a_type_is_reported() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("T: A with B with", ""),
            ("T: A with B with\n", ""),
            ("T: A with B with ,", ","),
            ("T: A with B with C with", ""),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert_eq!(
                messages(&outcome),
                ["expected type after 'with'"],
                "{source:?}"
            );
            assert_eq!(outcome.rest, rest, "{source:?}");
            check_outcome(source, &outcome);
        }
    }

    #[test]
    fn test_with_can_not_stand_for_the_first_bound() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("T: with B", "with B"),
            ("T: with", "with"),
            ("T: with with", "with with"),
        ] {
            let (outcome, next) = run_argument(interner, source);
            interner = next;
            assert!(outcome.ty.is_none(), "{source:?}");
            assert_eq!(
                messages(&outcome),
                ["expected type expression"],
                "{source:?}"
            );
            assert_eq!(outcome.rest, rest, "{source:?}");
        }
    }
    // ---- Parenthesized types ----

    /// The type that `?`, `&` or `&mut` wraps.
    fn wrapped_inner(ty: &Type) -> &Spanned<Type> {
        match ty {
            Type::Optional(inner) | Type::Ref(inner) | Type::RefMut(inner) => inner,
            other => panic!("expected a wrapped type, found {other:?}"),
        }
    }

    #[test]
    fn test_a_parenthesized_type_has_the_span_of_the_type_inside() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("(Num)", 1..4),
            ("( Num )", 2..5),
            ("((Num))", 2..5),
            ("(\nNum\n)", 2..5),
            ("(Num<T>)", 1..7),
            ("(geo.Num)", 1..8),
            ("(Func(A): B)", 1..11),
        ] {
            let (outcome, next) = run_bounded_with(interner, source);
            interner = next;
            assert_eq!(outcome.rest, "", "{source:?}");
            let result = expect_clean(source, outcome);
            assert_eq!(result.1, span, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_parenthesized_type_leaves_the_next_token_unread() {
        let mut interner = Interner::new();
        for (source, rest) in [
            ("(Num) x", "x"),
            ("(Num), x", ", x"),
            ("(Num)> y", "> y"),
            ("(Num))", ")"),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(outcome.rest, rest, "{source:?}");
            let (_, span) = expect_clean(source, outcome);
            assert_eq!(span, 1..4, "{source:?}");
        }
    }

    #[test]
    fn test_parentheses_inside_a_wrapper_keep_the_span_of_the_inner_type() {
        let mut interner = Interner::new();
        for (source, outer, inner) in [
            ("?(Num)", 0..6, 2..5),
            ("(?Num)", 1..5, 2..5),
            ("&(Num)", 0..6, 2..5),
            ("&mut (Num)", 0..10, 6..9),
            ("(&Num)", 1..5, 2..5),
            ("(&mut Num)", 1..9, 6..9),
        ] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            assert_eq!(result.1, outer, "{source:?}");
            assert_eq!(wrapped_inner(&result.0).1, inner, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_parenthesized_type_argument_has_the_span_of_the_type_inside() {
        let mut interner = Interner::new();
        for (source, spans) in [
            ("List<(Num)>", vec![6..9]),
            ("List<(A), (B)>", vec![6..7, 11..12]),
            ("List<(A<B>)>", vec![6..10]),
        ] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            assert_eq!(param_spans(&result.0), spans, "{source:?}");
            check_type(source, &result);
        }
    }

    #[test]
    fn test_a_parenthesized_function_part_has_the_span_of_the_type_inside() {
        let source = "Func((A), (B)): (C)";
        let result = clean(source);
        assert_eq!(result.1, 0..19);
        let (params, ret, _) = function(&result.0);
        let spans: Vec<_> = params.iter().map(|(_, span)| span.clone()).collect();
        assert_eq!(spans, vec![6..7, 11..12]);
        assert_eq!(ret.expect("a result type").1, 17..18);
        check_type(source, &result);
    }

    #[test]
    fn test_empty_parentheses_span_both_parentheses() {
        let mut interner = Interner::new();
        for (source, span) in [("()", 0..2), ("( )", 0..3), ("(\n)", 0..3)] {
            let (result, next) = clean_with(interner, source);
            interner = next;
            assert_eq!(result.0, Type::Never, "{source:?}");
            assert_eq!(result.1, span, "{source:?}");
        }
        let (result, next) = clean_with(interner, "?()");
        interner = next;
        assert_eq!(result.1, 0..3);
        assert_eq!(wrapped_inner(&result.0).1, 1..3);
        let (result, _) = clean_with(interner, "List<()>");
        assert_eq!(param_spans(&result.0), vec![5..7]);
    }

    #[test]
    fn test_an_unclosed_parenthesis_keeps_the_span_of_the_type_inside() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("(Num", 1..4),
            ("(Num ", 1..4),
            ("((Num)", 2..5),
            ("(Num Str)", 1..4),
        ] {
            let (outcome, next) = run_with(interner, source);
            interner = next;
            assert_eq!(messages(&outcome), ["expected ')'"], "{source:?}");
            assert_eq!(outcome.ty.expect(source).1, span, "{source:?}");
        }
    }

    #[test]
    fn test_spans_of_parenthesized_types_stay_inside_the_source() {
        let mut interner = Interner::new();
        for source in [
            "(Num)",
            "( Num )",
            "((Num))",
            "?(Num)",
            "&mut (Num)",
            "List<(Num)>",
            "Func((A)): (B)",
            "()",
            "( )",
            "(",
            "(\n",
            "(Num",
            "(,)",
            "((Num)",
            "(Num Str)",
            "List<(>",
            "List<()",
            "?(",
        ] {
            interner = check_source_with(interner, source);
        }
    }

    #[test]
    fn test_parse_never_panics_on_cut_parenthesized_types() {
        let mut interner = Interner::new();
        for source in ["Func((A), (B)): (C)", "List<(A), (B)>", "?(&mut (Num))"] {
            for end in 0..=source.len() {
                interner = check_source_with(interner, &source[..end]);
            }
            for start in 0..=source.len() {
                interner = check_source_with(interner, &source[start..]);
            }
        }
    }
}
