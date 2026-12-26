use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{Attribute, Stmt},
    lexer::Token,
};

impl Parser {
    pub(crate) fn var_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        let mutable = if self.match_token(&Token::Var) {
            true
        } else if self.match_token(&Token::Let) {
            false
        } else {
            return None;
        };

        self.skip_new_lines();

        if !matches!(self.peek(), Some(Token::Ident | Token::Field)) {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error("expected variable name").with_label(span, "here"));
            return None;
        }
        self.advance();

        let name = self.previous().text.clone();
        let is_public = !name.starts_with("_");
        let var_name_span = self.previous().span.clone();
        let var_sym = self.interner.intern(&name);

        let mut end = var_name_span.end;

        self.skip_new_lines();
        let type_hint = if self.match_token(&Token::Colon) {
            self.type_expression(false, false)
        } else {
            None
        };

        if type_hint.is_some() {
            end = type_hint.clone().unwrap().1.end;
        }

        self.skip_new_lines();

        let mut initializer = None;

        if self.match_token(&Token::Eq) {
            end = self.prev_span().end;
            let exp = self.parse_expression();
            if exp.is_none() {
                self.diagnostics.push(
                    Diagnostic::error("expected expression after '='")
                        .with_label(start..end, "here"),
                );
            } else {
                end = self.prev_span().end;
            }

            initializer = exp;
        }

        Some((
            Stmt::Var {
                name: (var_sym, var_name_span),
                initializer,
                attributes,
                mutable,
                is_public,
                type_hint,
            },
            start..end,
        ))
    }
}

#[cfg(test)]
mod var_decl_test {
    use crate::ParserResult;
    use crate::ast::{Expr, Stmt};
    use crate::parser_tests::{assert_clean, messages, module_texts, parse, parse_with};
    use rook_common::interner::Interner;
    use rook_common::{Span, Spanned};

    const NAME_ERROR: &str = "expected variable name";
    const EXPRESSION_ERROR: &str = "expected expression after '='";
    const LIST_ERROR: &str = "expected ']' to close List literal";

    // ---- Helpers ----

    /// A variable declaration of a module, with its names read from the source.
    struct Var<'a> {
        name: &'a str,
        name_span: Span,
        mutable: bool,
        is_public: bool,
        attributes: Vec<&'a str>,
    }

    fn vars<'a>(source: &'a str, result: &ParserResult) -> Vec<Var<'a>> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Var {
                    name,
                    mutable,
                    is_public,
                    attributes,
                    ..
                } => Some(Var {
                    name: &source[name.1.clone()],
                    name_span: name.1.clone(),
                    mutable: *mutable,
                    is_public: *is_public,
                    attributes: attributes
                        .iter()
                        .map(|(attribute, _)| &source[attribute.name.1.clone()])
                        .collect(),
                }),
                _ => None,
            })
            .collect()
    }

    fn var_names<'a>(source: &'a str, result: &ParserResult) -> Vec<&'a str> {
        vars(source, result).iter().map(|var| var.name).collect()
    }

    /// The initializer of each variable of a module, in source order.
    fn initializers(result: &ParserResult) -> Vec<Option<&Spanned<Expr>>> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Var { initializer, .. } => Some(initializer.as_ref()),
                _ => None,
            })
            .collect()
    }

    /// Like `initializers`, without the spans.
    fn initializer_exprs(result: &ParserResult) -> Vec<Option<Expr>> {
        initializers(result)
            .into_iter()
            .map(|initializer| initializer.map(|(expr, _)| expr.clone()))
            .collect()
    }

    /// The source text of each variable's type hint, in source order.
    fn hint_texts<'a>(source: &'a str, result: &ParserResult) -> Vec<Option<&'a str>> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Var { type_hint, .. } => {
                    Some(type_hint.as_ref().map(|(_, span)| &source[span.clone()]))
                }
                _ => None,
            })
            .collect()
    }

    /// An expression as text, with every name shown as `ident` because the
    /// interner gives all names the same symbol.
    fn describe(expr: &Expr) -> String {
        match expr {
            Expr::Ident(_) => "ident".to_string(),
            Expr::ListLiteral(items) => {
                let items: Vec<String> = items.iter().map(|(item, _)| describe(item)).collect();
                format!("[{}]", items.join(", "))
            }
            other => format!("{other:?}"),
        }
    }

    /// Like `initializer_exprs`, shown as text.
    fn initializer_shown(result: &ParserResult) -> Vec<Option<String>> {
        initializer_exprs(result)
            .iter()
            .map(|initializer| initializer.as_ref().map(describe))
            .collect()
    }

    /// The source text each diagnostic label covers.
    fn label_texts<'a>(source: &'a str, result: &ParserResult) -> Vec<&'a str> {
        result
            .diagnostics
            .iter()
            .map(|diagnostic| &source[diagnostic.labels[0].span.clone()])
            .collect()
    }

    fn is_identifier(text: &str) -> bool {
        let mut chars = text.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    /// Statement spans lie inside the source and do not overlap. A variable's
    /// name and attributes lie inside its statement, and the statement starts
    /// at `#` or at `var`.
    fn assert_module_invariants(source: &str, result: &ParserResult) {
        let mut previous_end = 0;
        for (stmt, span) in &result.module {
            assert!(
                span.start <= span.end && span.end <= source.len(),
                "{source:?}: {span:?}"
            );
            assert!(span.start >= previous_end, "{source:?}: {span:?}");
            previous_end = span.end;

            if let Stmt::Var {
                name, attributes, ..
            } = stmt
            {
                assert!(
                    span.start <= name.1.start && name.1.end <= span.end,
                    "{source:?}: {span:?}"
                );
                assert!(is_identifier(&source[name.1.clone()]), "{source:?}");
                let text = &source[span.clone()];
                assert!(
                    text.starts_with("var") || text.starts_with('#'),
                    "{source:?}: {text:?}"
                );
                for (_, attribute_span) in attributes {
                    assert!(
                        span.start <= attribute_span.start && attribute_span.end <= span.end,
                        "{source:?}: {attribute_span:?}"
                    );
                }
            }
        }
    }

    // ---- Declarations ----

    #[test]
    fn test_var_declares_a_mutable_variable_with_no_initializer() {
        let source = "var x";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(result.module.len(), 1);
        match &result.module[0].0 {
            Stmt::Var {
                initializer,
                attributes,
                mutable,
                ..
            } => {
                assert!(initializer.is_none());
                assert!(attributes.is_empty());
                assert!(*mutable);
            }
            other => panic!("expected a var, got {other:?}"),
        }
    }

    #[test]
    fn test_variable_names() {
        let mut interner = Interner::new();
        for name in [
            "x",
            "X",
            "x1",
            "x_y",
            "x_",
            "camelCase",
            "snake_case_2",
            "A1b2",
            "variable",
            "classes",
            "letter",
            "island",
            "trueish",
            "nullable",
            "format",
            "thisOne",
            "staticField",
        ] {
            let source = format!("var {name}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let found = vars(&source, &result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(found[0].name, name, "{source:?}");
            assert!(found[0].mutable, "{source:?}");
            interner = result.interner;
        }
    }

    // A name that starts with `_` is private, whether it lexes as an identifier
    // (`_`, `_1`, `__`) or as a field token (`_name`).
    #[test]
    fn test_a_variable_is_public_unless_its_name_starts_with_an_underscore() {
        let mut interner = Interner::new();
        for (name, is_public) in [
            ("x", true),
            ("X", true),
            ("x_", true),
            ("x_y", true),
            ("a1", true),
            ("_", false),
            ("_1", false),
            ("__", false),
            ("_x", false),
            ("_X", false),
            ("_count", false),
            ("_x_y", false),
        ] {
            let source = format!("var {name}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let found = vars(&source, &result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(found[0].is_public, is_public, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_name_span_covers_only_the_name() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("var x", 4..5),
            ("var  x", 5..6),
            ("var\tx", 4..5),
            ("var\nx", 4..5),
            ("var\n\n  x", 7..8),
            ("var counter", 4..11),
            ("var x // c", 4..5),
            ("  var x", 6..7),
            ("#a\nvar x", 7..8),
        ] {
            let result = parse_with(interner, source);
            let found = vars(source, &result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(found[0].name_span, span, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_statement_span_runs_from_var_to_the_end_of_the_name() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x", "var x"),
            ("var  x", "var  x"),
            ("var\nx", "var\nx"),
            ("var\n\n  x", "var\n\n  x"),
            ("  var x", "var x"),
            ("\n\nvar x", "var x"),
            ("var x\n", "var x"),
            ("var x\n\n\n", "var x"),
            ("var x   ", "var x"),
            ("var x // c", "var x"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), [expected], "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Several declarations ----

    #[test]
    fn test_several_variables_in_one_module() {
        let mut interner = Interner::new();
        for (source, names) in [
            ("var x\nvar y\nvar z", vec!["x", "y", "z"]),
            ("var x\n\n\nvar y", vec!["x", "y"]),
            ("var x var y", vec!["x", "y"]),
            ("var x   var y", vec!["x", "y"]),
            ("var x\r\nvar y", vec!["x", "y"]),
            ("var x // c\nvar y", vec!["x", "y"]),
            ("var x\n\n// c\nvar y", vec!["x", "y"]),
            ("var x/* c */var y", vec!["x", "y"]),
            ("var x\nvar x", vec!["x", "x"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(var_names(source, &result), names, "{source:?}");
            let texts: Vec<String> = names.iter().map(|name| format!("var {name}")).collect();
            assert_eq!(module_texts(source, &result), texts, "{source:?}");
            interner = result.interner;
        }

        let source = "var\tx\tvar\ty";
        let result = parse_with(interner, source);
        assert_clean(&result);
        assert_eq!(var_names(source, &result), ["x", "y"]);
        assert_eq!(module_texts(source, &result), ["var\tx", "var\ty"]);
    }

    #[test]
    fn test_each_variable_has_its_own_span() {
        let source = "var x\n\nvar  yy\nvar zzz";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            module_texts(source, &result),
            ["var x", "var  yy", "var zzz"]
        );
        let spans: Vec<_> = vars(source, &result)
            .into_iter()
            .map(|var| var.name_span)
            .collect();
        assert_eq!(spans, [4..5, 12..14, 19..22]);
    }

    #[test]
    fn test_variables_and_classes_keep_source_order() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x\nclass A {}", vec!["var x", "class A {}"]),
            ("class A {}\nvar x", vec!["class A {}", "var x"]),
            (
                "var x\nclass A {}\nvar y",
                vec!["var x", "class A {}", "var y"],
            ),
            (
                "class A {}\nvar x\nclass B {}",
                vec!["class A {}", "var x", "class B {}"],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Attributes ----
    //
    // These tests check how attributes attach to a variable, not diagnostics.

    #[test]
    fn test_attributes_attach_to_the_variable_after_them() {
        let mut interner = Interner::new();
        for (source, names) in [
            ("#a\nvar x", vec!["a"]),
            ("#a var x", vec!["a"]),
            ("#a\n\nvar x", vec!["a"]),
            ("#a\n#b\nvar x", vec!["a", "b"]),
            ("#a #b #c var x", vec!["a", "b", "c"]),
            ("#a\n\n\n#b\nvar x", vec!["a", "b"]),
            ("#a = 1\nvar x", vec!["a"]),
            ("#a = [1, 2]\n#g(x)\nvar x", vec!["a", "g"]),
            ("#g(x, y = 2)\nvar x", vec!["g"]),
            ("#!a\nvar x", vec!["a"]),
            ("#a // c\nvar x", vec!["a"]),
            ("#a\n/// doc\nvar x", vec!["a"]),
            ("/// doc\n#a\nvar x", vec!["a"]),
        ] {
            let result = parse_with(interner, source);
            let found = vars(source, &result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(found[0].name, "x", "{source:?}");
            assert_eq!(found[0].attributes, names, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_do_not_carry_over_to_the_next_variable() {
        let source = "#a\nvar x\nvar y\n#b\nvar z";
        let result = parse(source);
        let found = vars(source, &result);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].attributes, ["a"]);
        assert!(found[1].attributes.is_empty());
        assert_eq!(found[2].attributes, ["b"]);
    }

    #[test]
    fn test_an_attributed_variable_span_starts_at_its_first_attribute() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("#a\nvar x", vec!["#a\nvar x"]),
            ("#a var x", vec!["#a var x"]),
            ("#a\n#b = 1\nvar x", vec!["#a\n#b = 1\nvar x"]),
            ("#!a\nvar x", vec!["#!a\nvar x"]),
            ("#a // c\nvar x", vec!["#a // c\nvar x"]),
            ("/// doc\n#a\nvar x", vec!["#a\nvar x"]),
            ("var y\n#a\nvar x", vec!["var y", "#a\nvar x"]),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_before_a_var_without_a_name_are_dropped() {
        let mut interner = Interner::new();
        for source in ["#a\nvar", "#a\nvar 5", "#a #b\nvar =", "#g(x)\nvar\n"] {
            let result = parse_with(interner, source);
            assert!(result.module.is_empty(), "{source:?}");
            let name_errors = messages(&result)
                .into_iter()
                .filter(|message| *message == NAME_ERROR)
                .count();
            assert_eq!(name_errors, 1, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_a_missing_variable_name_is_reported_at_the_next_token() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("var 5", "5"),
            ("var =", "="),
            ("var \"s\"", "\"s\""),
            ("var {", "{"),
            ("var }", "}"),
            ("var [", "["),
            ("var ,", ","),
            ("var .", "."),
            ("var +", "+"),
            ("var\n5", "5"),
            ("var\n\n  5", "5"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [NAME_ERROR], "{source:?}");
            assert_eq!(label_texts(source, &result), [label], "{source:?}");
            assert!(result.module.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    // The `(` is dropped, and the `x` after it is an expression statement.
    #[test]
    fn test_a_name_after_a_rejected_token_is_read_as_a_statement() {
        let source = "var (x)";
        let result = parse(source);
        assert_eq!(messages(&result), [NAME_ERROR]);
        assert_eq!(label_texts(source, &result), ["("]);
        assert_eq!(module_texts(source, &result), ["x"]);
    }

    #[test]
    fn test_a_missing_variable_name_at_the_end_of_input() {
        let mut interner = Interner::new();
        for source in ["var", "var\n", "var\n\n", "var   "] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [NAME_ERROR], "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, 3..3, "{source:?}");
            assert!(result.module.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_keyword_cannot_be_a_variable_name() {
        let mut interner = Interner::new();
        for word in [
            "this", "class", "var", "let", "true", "false", "null", "in", "is", "static", "super",
            "mut", "take", "func", "foreign", "volatile", "unsafe", "if", "else", "while", "for",
            "return", "import",
        ] {
            let source = format!("var {word}");
            let result = parse_with(interner, &source);
            assert_eq!(messages(&result), [NAME_ERROR], "{source:?}");
            assert_eq!(label_texts(&source, &result), [word], "{source:?}");
            assert!(result.module.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_recovery_after_a_missing_variable_name() {
        let mut interner = Interner::new();
        for source in [
            "var 5\nvar y",
            "var =\nvar y",
            "var \"s\"\nvar y",
            "var (x)\nvar y",
            "var this\nvar y",
            "var 5 var y",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [NAME_ERROR], "{source:?}");
            assert_eq!(var_names(source, &result), ["y"], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_error_keeps_the_variables_around_it() {
        let mut interner = Interner::new();
        let source = "var x\nvar 5\nvar z";
        let result = parse_with(interner, source);
        assert_eq!(messages(&result), [NAME_ERROR]);
        assert_eq!(var_names(source, &result), ["x", "z"]);
        interner = result.interner;

        let source = "var x\nvar";
        let result = parse_with(interner, source);
        assert_eq!(messages(&result), [NAME_ERROR]);
        assert_eq!(result.diagnostics[0].labels[0].span, 9..9);
        assert_eq!(var_names(source, &result), ["x"]);
    }

    // ---- Initializers ----

    #[test]
    fn test_an_initializer_is_read_after_the_equals_sign() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x = 42", Expr::Integer(42)),
            ("var x = 7", Expr::Integer(7)),
            ("var x = 0x1F", Expr::Integer(31)),
            ("var x = 2.5", Expr::Num(2.5)),
            ("var x = 1e3", Expr::Num(1000.0)),
            ("var x = \"text\"", Expr::Str("text".into())),
            ("var x = \"\"", Expr::Str(String::new())),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(var_names(source, &result), ["x"], "{source:?}");
            assert_eq!(initializer_exprs(&result), [Some(expected)], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_identifier_initializer() {
        let mut interner = Interner::new();
        for name in [
            "y",
            "Y",
            "x",
            "camelCase",
            "x1",
            "x_y",
            "format",
            "trueish",
            "classes",
        ] {
            let source = format!("var x = {name}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let found = initializers(&result);
            assert_eq!(found.len(), 1, "{source:?}");
            let (expr, span) = found[0].expect("an initializer");
            assert!(matches!(expr, Expr::Ident(_)), "{source:?}: {expr:?}");
            assert_eq!(&source[span.clone()], name, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_initializer_span_covers_only_the_expression() {
        let mut interner = Interner::new();
        for (source, text) in [
            ("var x = 42", "42"),
            ("var x=42", "42"),
            ("var x =   42  ", "42"),
            ("var x = 2.5", "2.5"),
            ("var x = 0x1F", "0x1F"),
            ("var x = \"a b\"", "\"a b\""),
            ("var x = y", "y"),
            ("var x = y // c", "y"),
            ("var x = 42\nvar y", "42"),
            ("var x: Int = 42", "42"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let (_, span) = initializers(&result)[0].expect("an initializer");
            assert_eq!(&source[span.clone()], text, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_whitespace_and_newlines_around_the_equals_sign() {
        let mut interner = Interner::new();
        for source in [
            "var x=42",
            "var x =42",
            "var x= 42",
            "var x  =  42",
            "var x\t=\t42",
            "var x =\n42",
            "var x =\n\n  42",
            "var x\n= 42",
            "var x\n=\n42",
            "var x\n\n=\n\n42",
            "var x /* c */ = /* c */ 42",
            "var x = // c\n42",
            "var x\r\n=\r\n42",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(
                initializer_exprs(&result),
                [Some(Expr::Integer(42))],
                "{source:?}"
            );
            let (_, span) = initializers(&result)[0].expect("an initializer");
            assert_eq!(&source[span.clone()], "42", "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_statement_span_runs_to_the_end_of_the_initializer() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x = 42", vec!["var x = 42"]),
            ("var x=42", vec!["var x=42"]),
            ("var x = 2.5", vec!["var x = 2.5"]),
            ("var x = \"text\"", vec!["var x = \"text\""]),
            ("var x = y", vec!["var x = y"]),
            ("var x =\n42", vec!["var x =\n42"]),
            ("var x\n= 42", vec!["var x\n= 42"]),
            ("var x = 42\n", vec!["var x = 42"]),
            ("var x = 42\n\n\n", vec!["var x = 42"]),
            ("var x = 42   ", vec!["var x = 42"]),
            ("var x = 42 // c", vec!["var x = 42"]),
            ("  var x = 42", vec!["var x = 42"]),
            ("\n\nvar x = 42", vec!["var x = 42"]),
            ("var x: Int = 42", vec!["var x: Int = 42"]),
            ("var x: A<B>= 42", vec!["var x: A<B>= 42"]),
            (
                "var x = 42\nvar y = \"s\"",
                vec!["var x = 42", "var y = \"s\""],
            ),
            ("var x = 42 var y = 2.5", vec!["var x = 42", "var y = 2.5"]),
            ("var x\nvar y = 42", vec!["var x", "var y = 42"]),
            ("var x = 42\nclass A {}", vec!["var x = 42", "class A {}"]),
            ("class A {}\nvar x = 42", vec!["class A {}", "var x = 42"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_initializer_may_follow_a_type_hint() {
        let mut interner = Interner::new();
        for (source, hint, expected) in [
            ("var x: Int = 42", "Int", Expr::Integer(42)),
            ("var x:Int=42", "Int", Expr::Integer(42)),
            ("var x : Int = 42", "Int", Expr::Integer(42)),
            ("var x: Int\n= 42", "Int", Expr::Integer(42)),
            ("var x: Int =\n42", "Int", Expr::Integer(42)),
            ("var x: Num = 2.5", "Num", Expr::Num(2.5)),
            ("var x: String = \"s\"", "String", Expr::Str("s".into())),
            ("var x: Array<Int> = 42", "Array<Int>", Expr::Integer(42)),
            ("var x: Map<K, V> = 42", "Map<K, V>", Expr::Integer(42)),
            ("var x: ?Int = 42", "?Int", Expr::Integer(42)),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(hint_texts(source, &result), [Some(hint)], "{source:?}");
            assert_eq!(initializer_exprs(&result), [Some(expected)], "{source:?}");
            interner = result.interner;
        }
    }

    // A `>` that the lexer joined to the `=` after it (`>=`, `>>=`) closes the
    // type hint, and the `=` starts the initializer.
    #[test]
    fn test_a_joined_closing_token_in_a_type_hint_leaves_the_equals_sign() {
        let mut interner = Interner::new();
        for (source, hint) in [
            ("var x: A<B>= 42", "A<B>"),
            ("var x: A<B<C>>= 42", "A<B<C>>"),
            ("var x: A<B<C<D>>>= 42", "A<B<C<D>>>"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(hint_texts(source, &result), [Some(hint)], "{source:?}");
            assert_eq!(
                initializer_exprs(&result),
                [Some(Expr::Integer(42))],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_initializer_belongs_to_its_own_variable() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x", vec![None]),
            ("var x: Int", vec![None]),
            ("var x = 42", vec![Some(Expr::Integer(42))]),
            (
                "var x = 42\nvar y = \"s\"",
                vec![Some(Expr::Integer(42)), Some(Expr::Str("s".into()))],
            ),
            (
                "var x = 42 var y = 2.5",
                vec![Some(Expr::Integer(42)), Some(Expr::Num(2.5))],
            ),
            ("var x\nvar y = 42", vec![None, Some(Expr::Integer(42))]),
            ("var x = 42\nvar y", vec![Some(Expr::Integer(42)), None]),
            (
                "var x: Array<Int>\nvar y = 42",
                vec![None, Some(Expr::Integer(42))],
            ),
            (
                "var x\nvar y\nvar z = 7",
                vec![None, None, Some(Expr::Integer(7))],
            ),
            (
                "var x = 42\nclass A {}\nvar y",
                vec![Some(Expr::Integer(42)), None],
            ),
            ("class A {}\nvar x = 42", vec![Some(Expr::Integer(42))]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(initializer_exprs(&result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // These tests check how an attribute and an initializer sit on one
    // variable, not diagnostics.
    #[test]
    fn test_an_attributed_variable_keeps_its_initializer() {
        let mut interner = Interner::new();
        for (source, names) in [
            ("#a\nvar x = 42", vec!["a"]),
            ("#a var x = 42", vec!["a"]),
            ("#a\n#b\nvar x = 42", vec!["a", "b"]),
            ("#g(p, q = 2)\nvar x = 42", vec!["g"]),
            ("#!a\nvar x = 42", vec!["a"]),
        ] {
            let result = parse_with(interner, source);
            let found = vars(source, &result);
            assert_eq!(found.len(), 1, "{source:?}");
            assert_eq!(found[0].attributes, names, "{source:?}");
            assert_eq!(
                initializer_exprs(&result),
                [Some(Expr::Integer(42))],
                "{source:?}"
            );
            assert_eq!(module_texts(source, &result), [source], "{source:?}");
            interner = result.interner;
        }
    }

    // ---- List initializers ----

    #[test]
    fn test_a_list_initializer_holds_its_items() {
        let mut interner = Interner::new();
        for (source, shown) in [
            ("var x = []", "[]"),
            ("var x = [\n]", "[]"),
            ("var x = [1, 2, 3]", "[Integer(1), Integer(2), Integer(3)]"),
            (
                "var x = [a, \"s\", 2.5, null]",
                "[ident, Str(\"s\"), Num(2.5), Null]",
            ),
            (
                "var x = [[1], [2, 3]]",
                "[[Integer(1)], [Integer(2), Integer(3)]]",
            ),
            ("var x = [1, 2,]", "[Integer(1), Integer(2)]"),
            ("var x = [\n1,\n2\n]", "[Integer(1), Integer(2)]"),
            ("var x = [()]", "[Null]"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(var_names(source, &result), ["x"], "{source:?}");
            assert_eq!(
                initializer_shown(&result),
                [Some(shown.to_string())],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_list_initializer_span_covers_the_brackets() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("var x = []", 8..10),
            ("var x=[1]", 6..9),
            ("var x = [1, 2, 3]", 8..17),
            ("var x = [1, 2,]", 8..15),
            ("var x = [\n1,\n2\n]", 8..16),
            ("var x = [\n]", 8..11),
            ("var x: Array<Int> = [1, 2]", 20..26),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let (_, found) = initializers(&result)[0].expect("an initializer");
            assert_eq!(*found, span, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_items_of_a_list_initializer_have_their_own_spans() {
        let source = "var x = [1, 22, \"s\"]";
        let result = parse(source);
        assert_clean(&result);
        let (Expr::ListLiteral(items), _) = initializers(&result)[0].expect("an initializer")
        else {
            panic!("expected a list");
        };
        let spans: Vec<_> = items.iter().map(|(_, span)| span.clone()).collect();
        assert_eq!(spans, [9..10, 12..14, 16..19]);
    }

    #[test]
    fn test_the_statement_span_covers_a_list_initializer() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("var x = []", vec!["var x = []"]),
            ("var x = [1, 2, 3]", vec!["var x = [1, 2, 3]"]),
            ("var x = [\n1,\n2\n]", vec!["var x = [\n1,\n2\n]"]),
            ("var x = [\n1,\n2\n]\n", vec!["var x = [\n1,\n2\n]"]),
            ("var x = [1]   ", vec!["var x = [1]"]),
            ("var x = [1] // c", vec!["var x = [1]"]),
            (
                "var x: Array<Int> = [1, 2]",
                vec!["var x: Array<Int> = [1, 2]"],
            ),
            ("#a\nvar x = [1]", vec!["#a\nvar x = [1]"]),
            (
                "var x = [1]\nvar y = [2, 3]",
                vec!["var x = [1]", "var y = [2, 3]"],
            ),
            (
                "var x = [1] var y = [2]",
                vec!["var x = [1]", "var y = [2]"],
            ),
            ("var x = [1]\nclass A {}", vec!["var x = [1]", "class A {}"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_list_initializer_belongs_to_its_own_variable() {
        let mut interner = Interner::new();
        for (source, expected) in [
            (
                "var x = [1]\nvar y = [2, 3]",
                vec![Some("[Integer(1)]"), Some("[Integer(2), Integer(3)]")],
            ),
            (
                "var x = [1] var y = [2]",
                vec![Some("[Integer(1)]"), Some("[Integer(2)]")],
            ),
            ("var x\nvar y = [1]", vec![None, Some("[Integer(1)]")]),
            ("var x = [1]\nvar y", vec![Some("[Integer(1)]"), None]),
            (
                "var x = []\nvar y = 42",
                vec![Some("[]"), Some("Integer(42)")],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let expected: Vec<Option<String>> = expected
                .into_iter()
                .map(|shown| shown.map(str::to_string))
                .collect();
            assert_eq!(initializer_shown(&result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_list_initializer_may_follow_a_type_hint() {
        let mut interner = Interner::new();
        for (source, hint, shown) in [
            (
                "var x: Array<Int> = [1, 2]",
                "Array<Int>",
                "[Integer(1), Integer(2)]",
            ),
            ("var x: List<Num> = []", "List<Num>", "[]"),
            ("var x: List<Num>= [1]", "List<Num>", "[Integer(1)]"),
            ("var x: A<B<C>>= []", "A<B<C>>", "[]"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(hint_texts(source, &result), [Some(hint)], "{source:?}");
            assert_eq!(
                initializer_shown(&result),
                [Some(shown.to_string())],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    // ---- List initializer errors ----

    #[test]
    fn test_an_unclosed_list_initializer_is_reported() {
        let mut interner = Interner::new();
        for (source, shown, label, statement) in [
            ("var x = [", "[]", "", "var x = ["),
            (
                "var x = [1, 2",
                "[Integer(1), Integer(2)]",
                "",
                "var x = [1, 2",
            ),
            ("var x = [1 2]", "[Integer(1)]", "2", "var x = [1"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [LIST_ERROR], "{source:?}");
            assert_eq!(label_texts(source, &result), [label], "{source:?}");
            assert_eq!(
                initializer_shown(&result)[0],
                Some(shown.to_string()),
                "{source:?}"
            );
            assert_eq!(module_texts(source, &result)[0], statement, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_number_that_is_too_large_in_a_list_initializer_is_left_out() {
        let source = "var x = [1, 99999999999999999999, 3]";
        let result = parse(source);
        let found = messages(&result);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("Cannot parse '99999999999999999999'"));
        assert_eq!(
            initializer_shown(&result),
            [Some("[Integer(1), Integer(3)]".to_string())]
        );
        assert_eq!(module_texts(source, &result), [source]);
    }

    // ---- Initializer errors ----

    #[test]
    fn test_a_missing_expression_after_the_equals_sign_is_reported() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("var x =", "var x ="),
            ("var x = ", "var x ="),
            ("var x = )", "var x ="),
            ("var x = }", "var x ="),
            ("var x = ,", "var x ="),
            ("var x = =", "var x ="),
            ("var x: Int =", "var x: Int ="),
            ("var x: Array<Int> = )", "var x: Array<Int> ="),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [EXPRESSION_ERROR], "{source:?}");
            assert_eq!(label_texts(source, &result), [label], "{source:?}");
            assert_eq!(var_names(source, &result), ["x"], "{source:?}");
            assert_eq!(initializer_exprs(&result), [None], "{source:?}");
            interner = result.interner;
        }
    }

    // The error and the statement end at the `=`, not at the newline after it.
    #[test]
    fn test_the_missing_expression_label_stops_at_the_equals_sign() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("var x =\n", "var x ="),
            ("var x =\n\n", "var x ="),
            ("var x =\nvar y", "var x ="),
            ("var x: Int =\n", "var x: Int ="),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [EXPRESSION_ERROR], "{source:?}");
            assert_eq!(label_texts(source, &result), [label], "{source:?}");
            assert_eq!(module_texts(source, &result)[0], label, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_recovery_after_a_missing_expression() {
        let mut interner = Interner::new();
        for (source, names, expected) in [
            ("var x = )\nvar y", vec!["x", "y"], vec![None, None]),
            ("var x =\nvar y", vec!["x", "y"], vec![None, None]),
            ("var x = var y", vec!["x", "y"], vec![None, None]),
            (
                "var x =\nvar y = 42",
                vec!["x", "y"],
                vec![None, Some(Expr::Integer(42))],
            ),
            (
                "var x = ,\nvar y = 42",
                vec!["x", "y"],
                vec![None, Some(Expr::Integer(42))],
            ),
            (
                "var x = 42\nvar y =\nvar z = 7",
                vec!["x", "y", "z"],
                vec![Some(Expr::Integer(42)), None, Some(Expr::Integer(7))],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), [EXPRESSION_ERROR], "{source:?}");
            assert_eq!(var_names(source, &result), names, "{source:?}");
            assert_eq!(initializer_exprs(&result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Combinations ----

    // Every pair of declarations, joined by every separator, keeps both
    // declarations with their own names, attributes and spans.
    #[test]
    fn test_every_pair_of_variable_declarations() {
        let mut interner = Interner::new();
        let prefixes: [(&str, usize); 5] = [
            ("", 0),
            ("#a\n", 1),
            ("#a #b = 1 ", 2),
            ("#g(x, y = 2)\n", 1),
            ("#!a\n\n", 1),
        ];
        let gaps = ["var ", "var\n", "var   "];
        let names = ["x", "Y", "a1", "_", "variable"];
        let separators = ["\n", "\n\n", " ", " // c\n", "\r\n", "\t"];

        // (source text, expected statement text, name, attribute count)
        let mut forms = Vec::new();
        for (prefix, count) in prefixes {
            for gap in gaps {
                for name in names {
                    forms.push((format!("{prefix}{gap}{name}"), name, count));
                }
            }
        }

        for (first, first_name, first_count) in &forms {
            for (second, second_name, second_count) in &forms {
                for separator in separators {
                    let source = format!("{first}{separator}{second}");
                    let result = parse_with(interner, &source);
                    if *first_count == 0 && *second_count == 0 {
                        assert_clean(&result);
                    }
                    assert_module_invariants(&source, &result);
                    assert_eq!(
                        module_texts(&source, &result),
                        [first.as_str(), second.as_str()],
                        "{source:?}"
                    );
                    let found = vars(&source, &result);
                    assert_eq!(found.len(), 2, "{source:?}");
                    assert_eq!(found[0].name, *first_name, "{source:?}");
                    assert_eq!(found[1].name, *second_name, "{source:?}");
                    assert_eq!(found[0].attributes.len(), *first_count, "{source:?}");
                    assert_eq!(found[1].attributes.len(), *second_count, "{source:?}");
                    for var in &found {
                        assert!(var.mutable, "{source:?}");
                        assert_eq!(var.is_public, !var.name.starts_with('_'), "{source:?}");
                    }
                    interner = result.interner;
                }
            }
        }
    }

    // ---- Malformed input ----

    #[test]
    fn test_parse_never_panics_on_cut_variable_modules() {
        let mut interner = Interner::new();
        const MODULE: &str =
            "#a\n#b = [1, 2]\nvar x\n/// doc\nvar\ny // c\n#g(p, q = 2) var _z\nvar  w\r\nvar";
        for index in 0..=MODULE.len() {
            if !MODULE.is_char_boundary(index) {
                continue;
            }
            for source in [&MODULE[..index], &MODULE[index..]] {
                let result = parse_with(interner, source);
                assert_module_invariants(source, &result);
                interner = result.interner;
            }
        }
    }

    #[test]
    fn test_parse_never_panics_on_variable_token_soup() {
        const TOKENS: [&str; 14] = [
            "var", "x", "y", "#", "a", "=", "1", "\n", "class", "A", "{", "}", "(", "_",
        ];
        let mut interner = Interner::new();
        let mut count = 0;
        for a in TOKENS {
            for b in TOKENS {
                for c in TOKENS {
                    for d in TOKENS {
                        let source = format!("{a} {b} {c} {d}");
                        let result = parse_with(interner, &source);
                        assert_module_invariants(&source, &result);
                        interner = result.interner;
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, TOKENS.len().pow(4));
    }

    #[test]
    fn test_parse_never_panics_on_cut_initializer_modules() {
        let mut interner = Interner::new();
        const MODULE: &str = "#a\nvar x = 42\nvar y: Array<Int>= \"s\"\nvar z =\nvar w = y // c\r\n#g(p) var _v = 0x1F\nvar u: A<B<C>>=";
        for index in 0..=MODULE.len() {
            if !MODULE.is_char_boundary(index) {
                continue;
            }
            for source in [&MODULE[..index], &MODULE[index..]] {
                let result = parse_with(interner, source);
                assert_module_invariants(source, &result);
                interner = result.interner;
            }
        }
    }

    #[test]
    fn test_parse_never_panics_on_initializer_token_soup() {
        const TOKENS: [&str; 12] = [
            "var", "x", "=", "42", "\"s\"", "y", ":", "A", "<", ">", "\n", "_",
        ];
        let mut interner = Interner::new();
        let mut count = 0;
        for a in TOKENS {
            for b in TOKENS {
                for c in TOKENS {
                    for d in TOKENS {
                        let source = format!("{a} {b} {c} {d}");
                        let result = parse_with(interner, &source);
                        assert_module_invariants(&source, &result);
                        interner = result.interner;
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, TOKENS.len().pow(4));
    }

    #[test]
    fn test_parse_never_panics_on_cut_list_initializer_modules() {
        let mut interner = Interner::new();
        const MODULE: &str = "#a\nvar x = [1, [2], \"s\"]\nvar y: A<B>= [\n]\nvar z = [1 2]\nvar w = [()]\nvar v = [";
        for index in 0..=MODULE.len() {
            if !MODULE.is_char_boundary(index) {
                continue;
            }
            for source in [&MODULE[..index], &MODULE[index..]] {
                let result = parse_with(interner, source);
                assert_module_invariants(source, &result);
                interner = result.interner;
            }
        }
    }
}
