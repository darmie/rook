use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::Type,
    lexer::{Lexeme, Token},
};

impl Parser {
    pub(crate) fn insert_token_in_place(&mut self, value: Lexeme, index: usize) {
        self.tokens.insert(index, value);
    }
    pub(crate) fn parse_type_args(&mut self) -> Vec<Spanned<Type>> {
        let mut type_args = Vec::new();

        // <
        if self.match_token(&Token::Lt) {
            let r#type = self.type_expression(true, false);
            if let Some(type_) = r#type {
                type_args.push(type_);
            } else {
                let span = self.cur_span();
                self.diagnostics
                    .push(Diagnostic::error("expected type argument").with_label(span, "here"));
                return vec![];
            }

            self.skip_new_lines();

            while self.match_token(&Token::Comma) {
                self.skip_new_lines();

                if self.check(&Token::Comma) {
                    let span = self.cur_span();
                    self.diagnostics.push(
                        Diagnostic::warning("expected type argument").with_label(span, "here"),
                    );
                }

                let r#type = self.type_expression(true, false);
                if let Some(type_) = r#type {
                    type_args.push(type_);
                }
            }

            self.skip_new_lines();

            // If logos matches `>>` or `>>=` instead of `>`
            if matches!(self.peek(), Some(Token::GtGt | Token::GtGtEq)) {
                let span = self.peek_lexeme().unwrap().span.clone();
                let next_token = self.peek().unwrap().clone();

                self.tokens.remove(self.curr_pos);

                self.insert_token_in_place(
                    Lexeme {
                        token: Token::Gt,
                        text: ">".to_string(),
                        span: span.start..span.start + 1,
                    },
                    self.curr_pos,
                );

                let next = Lexeme {
                    token: Token::Gt,
                    text: ">".to_string(),
                    span: span.start + 1..span.start + 2,
                };
                if let Some(_) = self.tokens.get(self.curr_pos + 1) {
                    self.insert_token_in_place(next, self.curr_pos + 1);
                } else {
                    self.tokens.push(next);
                }

                if next_token == Token::GtGtEq
                    && let Some(_) = self.tokens.get(self.curr_pos + 2)
                {
                    let next = Lexeme {
                        token: Token::Eq,
                        text: "=".to_string(),
                        span: span.start + 2..span.start + 3,
                    };
                    self.insert_token_in_place(next, self.curr_pos + 2);
                } else if next_token == Token::GtGtEq {
                    self.tokens.push(Lexeme {
                        token: Token::Eq,
                        text: "=".to_string(),
                        span: span.start + 2..span.start + 3,
                    });
                }
            } else if matches!(self.peek(), Some(Token::GtEq)) {
                let span = self.peek_lexeme().unwrap().span.clone();

                self.tokens.remove(self.curr_pos);

                self.insert_token_in_place(
                    Lexeme {
                        token: Token::Gt,
                        text: ">".to_string(),
                        span: span.start..span.start + 1,
                    },
                    self.curr_pos,
                );
                let next = Lexeme {
                    token: Token::Eq,
                    text: "=".to_string(),
                    span: span.start + 1..span.start + 2,
                };
                if let Some(_) = self.tokens.get(self.curr_pos + 1) {
                    self.insert_token_in_place(next, self.curr_pos + 1);
                } else {
                    self.tokens.push(next);
                }
            }
            self.expect(&Token::Gt, "expected '>'");
            if type_args.is_empty() {
                let span = self.cur_span();
                self.diagnostics
                    .push(Diagnostic::error("expected type argument").with_label(span, "here"));
                return vec![];
            }
        }

        type_args
    }
}

#[cfg(test)]
mod type_args_test {
    use crate::ast::Type;
    use crate::parser_tests::{
        arg_spans, assert_clean, class_decls, messages, parent_of, parse, parse_with,
    };
    use rook_common::{Spanned, interner::Interner};

    // ---- Type arguments ----

    #[test]
    fn test_type_argument_counts() {
        let mut interner = Interner::new();
        for (source, count) in [
            ("class A {}", 0),
            ("class A<T> {}", 1),
            ("class A<K, V> {}", 2),
            ("class A<X, Y, Z> {}", 3),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(class_decls(&result)[0].type_args.len(), count, "{source}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for source in [
            "class Map<\nK, V> {}",
            "class Map<K, V\n> {}",
            "class Map<K, V>\n{}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(class_decls(&result)[0].type_args.len(), 2, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_type_argument_errors() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("class A<> {}", "expected type argument"),
            ("class A<", "expected type argument"),
            ("class A<K V> {}", "expected '>'"),
            ("class A<K", "expected '>'"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], first, "{source}");
            assert_eq!(class_decls(&result).len(), 1, "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_trailing_comma_in_type_arguments_is_allowed() {
        let mut interner = Interner::new();
        for (source, spans) in [
            ("class A<K,> {}", vec![8..9]),
            ("class A<K, V,> {}", vec![8..9, 11..12]),
            ("class A<K,\n> {}", vec![8..9]),
            ("class A<K,\n\n> {}", vec![8..9]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(arg_spans(&decls[0].type_args), spans, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_leading_comma_in_type_arguments_is_an_error() {
        let mut interner = Interner::new();
        for source in ["class A<,K> {}", "class A<,,K> {}", "class A<,> {}"] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "expected type argument", "{source}");
            assert_eq!(class_decls(&result).len(), 1, "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_doubled_comma_in_type_arguments_is_an_error() {
        let mut interner = Interner::new();
        for source in ["class A<K,,L> {}", "class A<K,,> {}"] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "expected type argument", "{source}");
            assert_eq!(result.diagnostics[0].labels[0].span, 10..11, "{source}");
            assert_eq!(class_decls(&result).len(), 1, "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_trailing_comma_keeps_the_attributes_of_the_class() {
        let result = parse("#a\nclass A<K,> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![11..12]);
        assert_eq!(decls[0].attributes.len(), 1);
    }

    // ---- Superclass type arguments ----

    #[test]
    fn test_superclass_type_arguments() {
        let result = parse("class Dog is Animal<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.path[0].1, 13..19);
        assert_eq!(arg_spans(&parent.type_args), vec![20..21]);
        assert!(decls[0].type_args.is_empty());
    }

    #[test]
    fn test_superclass_with_several_type_arguments() {
        let result = parse("class Pair is Tuple<A, B, C> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.path[0].1, 14..19);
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
        assert_eq!(parent.path[0].1, 19..28);
        assert_eq!(arg_spans(&parent.type_args), vec![29..30]);
    }

    #[test]
    fn test_a_foreign_generic_class_can_not_have_a_generic_superclass() {
        let result = parse("foreign class Buffer<T> is Resource<T> {}");
        assert_eq!(
            messages(&result),
            vec!["foreign class can not have a superclass"]
        );
        assert!(class_decls(&result).iter().all(|c| c.parent.is_none()));
    }

    #[test]
    fn test_superclass_type_arguments_may_wrap_lines() {
        let mut interner = Interner::new();
        for source in [
            "class Dog is Animal<\nT> {}",
            "class Dog is Animal<T\n> {}",
            "class Dog is Animal<T>\n{}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(parent_of(decls[0]).type_args.len(), 1, "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for (source, expected) in [
            ("class Dog is Animal {}", 13..19),
            ("class Dog is Animal<T> {}", 13..22),
            ("class Pair is Tuple<A, B> {}", 14..25),
            ("class Dog is Animal<T>\n{}", 13..22),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let span = decls[0].parent.as_ref().expect("superclass").1.clone();
            assert_eq!(span, expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_superclass_type_argument_errors() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("class Dog is Animal<> {}", "expected type argument"),
            ("class Dog is Animal<", "expected type argument"),
            ("class Dog is Animal<T U> {}", "expected '>'"),
            ("class Dog is Animal<T {}", "expected '>'"),
            ("class Dog is Animal<T", "expected '>'"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], first, "{source}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_some(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_trailing_comma_in_superclass_type_arguments_is_allowed() {
        let result = parse("class Dog is Animal<T,> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        assert_eq!(arg_spans(&parent.type_args), vec![20..21]);
        let span = decls[0].parent.as_ref().expect("superclass").1.clone();
        assert_eq!(span, 13..23);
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
        let mut interner = Interner::new();
        let source = "foreign class Box<K, V> is Container<K, V> {\n}\nclass Dog is Animal<T> {}\n";
        for end in 0..=source.len() {
            interner = parse_with(interner, &source[..end]).interner;
        }
        for start in 0..=source.len() {
            interner = parse_with(interner, &source[start..]).interner;
        }
    }

    // ---- Constant type arguments ----

    /// What each type argument holds: the constant as `Debug` text, or `type`.
    fn kinds(args: &[Spanned<Type>]) -> Vec<String> {
        args.iter()
            .map(|(ty, _)| match ty {
                Type::Const(expr) => format!("{:?}", expr.0),
                _ => "type".to_string(),
            })
            .collect()
    }

    #[test]
    fn test_a_class_header_accepts_a_constant_type_argument() {
        let mut interner = Interner::new();
        for (source, span, value) in [
            ("class A<1> {}", 8..9, "Integer(1)"),
            ("class A<2.5> {}", 8..11, "Num(2.5)"),
            ("class A<\"x\"> {}", 8..11, "Str(\"x\")"),
            ("class A<true> {}", 8..12, "Bool(true)"),
            ("class A<false> {}", 8..13, "Bool(false)"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(arg_spans(&decls[0].type_args), vec![span], "{source}");
            assert_eq!(kinds(&decls[0].type_args), vec![value], "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_constants_and_types_mix_in_a_class_header() {
        let mut interner = Interner::new();
        for (source, spans, values) in [
            (
                "class A<T, 8> {}",
                vec![8..9, 11..12],
                vec!["type", "Integer(8)"],
            ),
            (
                "class A<8, T> {}",
                vec![8..9, 11..12],
                vec!["Integer(8)", "type"],
            ),
            (
                "class A<\"user\", 8> {}",
                vec![8..14, 16..17],
                vec!["Str(\"user\")", "Integer(8)"],
            ),
            (
                "class A<T, true, U> {}",
                vec![8..9, 11..15, 17..18],
                vec!["type", "Bool(true)", "type"],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(arg_spans(&decls[0].type_args), spans, "{source}");
            assert_eq!(kinds(&decls[0].type_args), values, "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_trailing_comma_after_a_constant_is_allowed() {
        let mut interner = Interner::new();
        for (source, spans) in [
            ("class A<1,> {}", vec![8..9]),
            ("class A<\"x\", true,> {}", vec![8..11, 13..17]),
            ("class A<1,\n> {}", vec![8..9]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(arg_spans(&decls[0].type_args), spans, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_doubled_comma_between_constants_keeps_both_arguments() {
        let result = parse("class A<1,,2> {}");
        assert_eq!(messages(&result), vec!["expected type argument"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 10..11);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(arg_spans(&decls[0].type_args), vec![8..9, 11..12]);
    }

    #[test]
    fn test_constant_type_arguments_may_wrap_lines() {
        let result = parse("class A<\n1,\n\"x\"\n> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![9..10, 12..15]);
    }

    #[test]
    fn test_a_constant_inside_a_nested_type_argument() {
        let result = parse("class A<Array<8>> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let args = &decls[0].type_args;
        assert_eq!(arg_spans(args), vec![8..16]);
        match &args[0].0 {
            Type::Path { params, .. } => {
                assert_eq!(arg_spans(params), vec![14..15]);
                assert_eq!(kinds(params), vec!["Integer(8)"]);
            }
            other => panic!("expected a path, found {other:?}"),
        }
    }

    #[test]
    fn test_a_constant_type_argument_keeps_the_attributes_of_the_class() {
        let result = parse("#a\nclass A<1, \"x\"> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![11..12, 14..17]);
        assert_eq!(decls[0].attributes.len(), 1);
    }

    #[test]
    fn test_a_superclass_accepts_constant_type_arguments() {
        let mut interner = Interner::new();
        for (source, spans, values, parent_span) in [
            (
                "class Dog is Animal<1> {}",
                vec![20..21],
                vec!["Integer(1)"],
                13..22,
            ),
            (
                "class Dog is Tagged<\"x\", true> {}",
                vec![20..23, 25..29],
                vec!["Str(\"x\")", "Bool(true)"],
                13..30,
            ),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = parent_of(decls[0]);
            assert_eq!(arg_spans(&parent.type_args), spans, "{source}");
            assert_eq!(kinds(&parent.type_args), values, "{source}");
            assert_eq!(decls[0].parent.as_ref().unwrap().1, parent_span, "{source}");
            assert!(decls[0].type_args.is_empty(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_class_and_superclass_constants_are_kept_apart() {
        let result = parse("class Box<8, T> is Buffer<\"x\"> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![10..11, 13..14]);
        assert_eq!(kinds(&decls[0].type_args), vec!["Integer(8)", "type"]);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.path[0].1, 19..25);
        assert_eq!(arg_spans(&parent.type_args), vec![26..29]);
        assert_eq!(kinds(&parent.type_args), vec!["Str(\"x\")"]);
    }

    #[test]
    fn test_constant_type_argument_errors() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("class A<1 2> {}", "expected '>'"),
            ("class A<\"x\" \"y\"> {}", "expected '>'"),
            ("class A<true false> {}", "expected '>'"),
            ("class A<1", "expected '>'"),
            ("class A<\"x\"", "expected '>'"),
            ("class A<true", "expected '>'"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], first, "{source}");
            assert_eq!(class_decls(&result).len(), 1, "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_superclass_constant_type_argument_errors() {
        let mut interner = Interner::new();
        for (source, first) in [
            ("class Dog is Animal<1 2> {}", "expected '>'"),
            ("class Dog is Animal<\"x\" \"y\"> {}", "expected '>'"),
            ("class Dog is Animal<1", "expected '>'"),
            ("class Dog is Animal<true", "expected '>'"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], first, "{source}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_some(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_parse_never_panics_on_cut_constant_class_headers() {
        let mut interner = Interner::new();
        let source = "class A<1, \"x\", true> is B<8, false> {}\nclass C<2.5> {}\n";
        for end in 0..=source.len() {
            interner = parse_with(interner, &source[..end]).interner;
        }
        for start in 0..=source.len() {
            interner = parse_with(interner, &source[start..]).interner;
        }
    }

    // ---- Bounds ----

    #[test]
    fn test_a_class_header_accepts_bounds() {
        let mut interner = Interner::new();
        for (source, spans) in [
            ("class A<T: Comparable> {}", vec![8..21]),
            (
                "class A<K: Hashable, V: Comparable> {}",
                vec![8..19, 21..34],
            ),
            ("class A<T: Comparable> is B<T> {}", vec![8..21]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(arg_spans(&decls[0].type_args), spans, "{source}");
            assert!(
                decls[0]
                    .type_args
                    .iter()
                    .all(|(ty, _)| matches!(ty, Type::Bound { .. })),
                "{source}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_bound_and_a_plain_argument_mix_in_a_class_header() {
        let result = parse("class A<K: Hashable, V> {}");
        assert_clean(&result);
        let args = &class_decls(&result)[0].type_args;
        assert!(matches!(args[0].0, Type::Bound { .. }));
        assert!(matches!(args[1].0, Type::Path { .. }));
    }

    // The reference allows any name before the colon of a bound.
    #[test]
    fn test_a_class_bound_name_may_be_longer_than_one_letter() {
        let mut interner = Interner::new();
        for source in [
            "class A<Item: Comparable> {}",
            "class A<Key: Hashable, Value> {}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let args = &class_decls(&result)[0].type_args;
            assert!(matches!(args[0].0, Type::Bound { .. }), "{source}");
            interner = result.interner;
        }
    }
}
