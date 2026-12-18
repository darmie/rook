use rook_common::{Spanned, SymbolId};
use rook_diagnostics::Diagnostic;

use crate::{Parser, lexer::Token};

impl Parser {
    pub (crate) fn parse_type_args(&mut self) -> Vec<Spanned<SymbolId>> {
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
}

#[cfg(test)]
mod type_args_test {
    use crate::parser_tests::{arg_spans, assert_clean, class_decls, messages, parent_of, parse};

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

    // ---- Superclass type arguments ----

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
}
