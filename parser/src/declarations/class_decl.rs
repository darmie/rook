use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{self, Attribute, Stmt, Type},
    lexer::Token,
};

impl Parser {
    pub(crate) fn class_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
        is_view: bool,
        is_foreign: bool,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();

        if !self.check(&Token::Class) {
            return None;
        } else {
            self.advance();
            self.skip_new_lines();
        }
        if !self.check(&Token::Ident) {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error("expected class name").with_label(span, "here"));
            return None;
        }
        self.advance();

        let class_name = self.previous().text.clone();
        let class_name_span = self.previous().span.clone();
        let class_sym = self.interner.intern(&class_name);

        let type_args = if self.check(&Token::Lt) {
            self.parse_type_args()
        } else {
            Vec::new()
        };

        self.skip_new_lines();

        // class Dog is Animal
        let superclass = if self.match_token(&Token::Is) {
            if is_foreign {
                let span = self.cur_span();
                self.diagnostics.push(
                    Diagnostic::error("foreign class can not have a superclass")
                        .with_label(span, "here"),
                );
                return None;
            }
            self.skip_new_lines();
            match self.type_expression(false) {
                Some((t, pos)) => match t {
                    Type::Path { .. } => {
                        if let Some(with_binding) = self.with_binding_expression((t.clone(), pos.clone()), pos.start){
                            Some(with_binding)
                        }else {
                            
                            Some((t, pos))
                        }
                    },
                    _ => {
                        let span = self.prev_span();
                        self.diagnostics.push(
                            Diagnostic::error("invalid superclass type")
                                .with_label(span, "here")
                                .with_note("Provide a class name or path"),
                        );
                        None
                    }
                },
                None => {
                    let span = self.cur_span();
                    self.diagnostics
                        .push(Diagnostic::error("expected superclass").with_label(span, "here"));
                    None
                }
            }
        } else {
            None
        };

        self.skip_new_lines();
        self.expect(&Token::LeftBrace, "expected '{' after class name");
        self.skip_new_lines();

        let methods = Vec::new();

        self.expect(&Token::RightBrace, "expected '}' after class body");
        let end = self.prev_span().end;
        self.expect_statement_end();

        Some((
            Stmt::Class(ast::ClassDecl {
                name: (class_sym, class_name_span),
                parent: superclass,
                is_foreign,
                is_view,
                methods,
                type_args,
                attributes,
            }),
            start..end,
        ))
    }
}

#[cfg(test)]
mod class_decl_test {
    use crate::Parser;
    use crate::ast::{Stmt, Type};
    use crate::parser_tests::{
        arg_spans, assert_clean, class_decls, messages, module_texts, parent_of, parse,
        statement_kinds,
    };
    use rook_common::{Spanned, interner::Interner};

    // ---- Class declarations ----

    #[test]
    fn test_class_declaration() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Person {}
        "#;
        let result = parser.parse(source);
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..24);
    }

    #[test]
    fn test_class_declaration_error_unclosed() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Person {
        "#;
        let result = parser.parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );

        result.diagnostics[0].eprint(source);
        assert_eq!(
            result.diagnostics[0].message,
            "expected '}' after class body"
        );

        // Check if error doesn't panic the parser
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..24);
    }

    #[test]
    fn test_generic_class_declaration() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Map<K, V> {}
        "#;
        let result = parser.parse(source);

        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..27);
        if let Stmt::Class(class_decl) = stmt {
            assert_eq!(class_decl.type_args.len(), 2);
        }
    }

    #[test]
    fn test_generic_class_declaration_error_unclosed() {
        let parser = Parser::new(Interner::new());
        let source = r#"
        class Map<K
        "#;
        let result = parser.parse(source);
        assert!(
            !result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );

        result.diagnostics[0].eprint(source);
        assert_eq!(result.diagnostics[0].message, "expected '>'");

        // Check if error doesn't panic the parser
        assert!(!result.module.is_empty());
        assert_eq!(result.module.len(), 1);
        let (stmt, span) = &result.module[0];
        assert!(matches!(stmt, Stmt::Class(..)));
        assert_eq!(*span, 9..21);
        if let Stmt::Class(class_decl) = stmt {
            assert_eq!(class_decl.type_args.len(), 1);
        }
    }

    #[test]
    fn test_class_defaults() {
        let result = parse("class Person {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        let class = decls[0];
        assert_eq!(class.name.1, 6..12);
        assert!(!class.is_foreign);
        assert!(class.parent.is_none());
        assert!(class.type_args.is_empty());
        assert!(class.methods.is_empty());
        assert!(class.attributes.is_empty());
        assert_eq!(result.module[0].1, 0..15);
    }

    #[test]
    fn test_foreign_class() {
        let result = parse("foreign class Handle {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].is_foreign);
        assert_eq!(decls[0].name.1, 14..20);
        assert_eq!(result.module[0].1, 0..23);
    }

    #[test]
    fn test_foreign_generic_class() {
        let result = parse("foreign class Buffer<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].is_foreign);
        assert_eq!(decls[0].type_args.len(), 1);
    }

    #[test]
    fn test_multiple_classes() {
        let result = parse("class A {}\nclass B {}\n\nclass C {}");
        assert_clean(&result);
        let spans: Vec<_> = result.module.iter().map(|(_, s)| s.clone()).collect();
        assert_eq!(spans, vec![0..10, 11..21, 23..33]);
        let names: Vec<_> = class_decls(&result)
            .iter()
            .map(|c| c.name.1.clone())
            .collect();
        assert_eq!(names, vec![6..7, 17..18, 29..30]);
    }

    #[test]
    fn test_class_body_across_lines() {
        let result = parse("class A\n{\n}\n");
        assert_clean(&result);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 0..11);
    }

    #[test]
    fn test_blank_lines_around_class() {
        let result = parse("\n\n\nclass A {}\n\n\n");
        assert_clean(&result);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 3..13);
    }

    #[test]
    fn test_class_after_comments() {
        let result = parse("// first\n/* second */\nclass A {}");
        assert_clean(&result);
        assert_eq!(result.docs.len(), 2);
        assert_eq!(result.module.len(), 1);
        assert_eq!(result.module[0].1, 22..32);
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_missing_class_name() {
        // The `{}` after a rejected name is an empty block statement.
        for (source, kinds) in [
            ("class {}", vec![]),
            ("class 42 {}", vec!["block"]),
            ("class \"A\" {}", vec!["block"]),
            ("class class {}", vec!["block"]),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source}");
            assert_eq!(statement_kinds(&result), kinds, "{source}");
        }
        let result = parse("class {}");
        assert_eq!(result.diagnostics[0].labels[0].span, 6..7);
    }

    #[test]
    fn test_missing_class_name_at_end_of_input() {
        let result = parse("class");
        assert_eq!(messages(&result), vec!["expected class name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 5..5);
    }

    #[test]
    fn test_unclosed_class_label_points_after_the_brace() {
        for source in [
            "class Person {",
            "class Person {\n",
            "class Person {\n    \n",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, 14..14, "{source:?}");
        }
    }

    #[test]
    fn test_missing_open_brace() {
        let result = parse("class A");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert_eq!(result.module.len(), 1);
    }

    #[test]
    fn test_second_class_on_the_same_line() {
        let result = parse("class A {} class B {}");
        assert_eq!(messages(&result), vec!["expected newline after statement"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 11..16);
        assert_eq!(class_decls(&result).len(), 2);
    }

    #[test]
    fn test_recovery_after_a_bad_class_header() {
        let result = parse("class {}\nclass B {}");
        assert_eq!(messages(&result), vec!["expected class name"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 15..16);
    }

    // ---- Superclasses ----

    #[test]
    fn test_class_with_superclass() {
        let result = parse("class Dog is Animal {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(13..19)
        );
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_generic_class_with_superclass() {
        let result = parse("class Box<T> is Container {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls[0].type_args.len(), 1);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(16..25)
        );
    }

    #[test]
    fn test_superclass_may_wrap_lines() {
        for source in [
            "class Dog is\nAnimal {}",
            "class Dog is Animal\n{}",
            "class Dog is Animal {\n}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert!(class_decls(&result)[0].parent.is_some(), "{source:?}");
        }
    }

    #[test]
    fn test_superclass_chain() {
        let result = parse("class A {}\nclass B is A {}\nclass C is B {}");
        assert_clean(&result);
        let parents: Vec<_> = class_decls(&result)
            .iter()
            .map(|c| c.parent.as_ref().map(|(_, s)| s.clone()))
            .collect();
        assert_eq!(parents, vec![None, Some(22..23), Some(38..39)]);
    }

    #[test]
    fn test_class_span_with_superclass_excludes_the_newline() {
        let result = parse("class Dog is Animal {}\n");
        assert_clean(&result);
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_missing_superclass() {
        // A class whose superclass is missing is still read, without a parent.
        let result = parse("class Dog is {}");
        assert_eq!(messages(&result), vec!["expected superclass"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
        assert_eq!(statement_kinds(&result), vec!["class"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].parent.is_none());
    }

    #[test]
    fn test_a_superclass_that_is_not_a_type_is_reported() {
        for (source, first) in [
            ("class Dog is 42 {}", "invalid type expression"),
            ("class Dog is \"A\" {}", "invalid type expression"),
            ("class Dog is class Animal {}", "expected superclass"),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], first, "{source}");
            assert!(
                messages(&result).contains(&"expected superclass"),
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls[0].name.1, 6..9, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
        }
    }

    #[test]
    fn test_missing_superclass_at_end_of_input() {
        let result = parse("class Dog is");
        assert_eq!(
            messages(&result),
            vec![
                "expected superclass",
                "expected '{' after class name",
                "expected '}' after class body",
            ]
        );
        assert_eq!(result.diagnostics[0].labels[0].span, 12..12);
        assert!(class_decls(&result)[0].parent.is_none());
    }

    #[test]
    fn test_superclass_must_come_before_the_brace() {
        let result = parse("class Dog { is Animal }");
        assert_eq!(messages(&result)[0], "expected '}' after class body");
        assert!(class_decls(&result)[0].parent.is_none());
    }

    #[test]
    fn test_only_one_superclass() {
        let result = parse("class Dog is Animal is Pet {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
    }

    #[test]
    fn test_unclosed_class_with_superclass() {
        let result = parse("class Dog is Animal {");
        assert_eq!(messages(&result), vec!["expected '}' after class body"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 21..21);
        assert!(class_decls(&result)[0].parent.is_some());
    }

    #[test]
    fn test_missing_brace_after_superclass() {
        let result = parse("class Dog is Animal");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert!(class_decls(&result)[0].parent.is_some());
    }

    #[test]
    fn test_recovery_after_a_missing_superclass() {
        let result = parse("class Dog is {}\nclass B {}");
        assert_eq!(messages(&result), vec!["expected superclass"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(decls[1].name.1, 22..23);
        assert!(decls.iter().all(|class| class.parent.is_none()));
    }

    // ---- Newline before `is` ----

    #[test]
    fn test_newline_before_is() {
        for source in [
            "class Dog\nis Animal {}",
            "class Dog\n\nis Animal {}",
            "class Dog<T>\nis Animal {}",
            "class Dog\nis\nAnimal\n{}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].parent.is_some(), "{source:?}");
        }
    }

    #[test]
    fn test_newline_before_is_keeps_spans() {
        let result = parse("class Dog\nis Animal {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(parent_of(decls[0]).path[0].1, 13..19);
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_newline_before_is_with_type_arguments() {
        let result = parse("class Dog<T>\nis Animal<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![10..11]);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.path[0].1, 16..22);
        assert_eq!(arg_spans(&parent.type_args), vec![23..24]);
    }

    #[test]
    fn test_newline_before_is_and_before_the_brace() {
        let result = parse("class Dog\nis Animal<T>\n{\n}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(parent_of(decls[0]).type_args.len(), 1);
        assert_eq!(result.module[0].1, 0..26);
    }

    #[test]
    fn test_missing_superclass_after_a_newline() {
        let result = parse("class Dog\nis {}");
        assert_eq!(messages(&result), vec!["expected superclass"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
        assert!(class_decls(&result)[0].parent.is_none());
    }

    #[test]
    fn test_only_one_superclass_after_a_newline() {
        let result = parse("class Dog\nis Animal\nis Pet {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
    }

    #[test]
    fn test_name_followed_by_a_newline_and_another_class() {
        let result = parse("class A\nclass B {}");
        assert_eq!(messages(&result)[0], "expected '{' after class name");
        assert_eq!(result.diagnostics[0].labels[0].span, 8..13);
        assert_eq!(class_decls(&result).len(), 2);
    }

    // ---- Spans of classes that end in an error ----

    // A class that ends at a missing `{` or `}` ends after the newlines the
    // parser skipped looking for it.
    #[test]
    fn test_class_span_includes_the_newlines_skipped_before_a_missing_brace() {
        for (source, expected) in [
            ("class A\nclass B {}", vec!["class A\n", "class B {}"]),
            (
                "class A\n\n\nclass B {}",
                vec!["class A\n\n\n", "class B {}"],
            ),
            ("class A {\nclass B {}", vec!["class A {\n", "class B {}"]),
            ("class A<K>\nclass B {}", vec!["class A<K>\n", "class B {}"]),
            (
                "class A is B\nclass C {}",
                vec!["class A is B\n", "class C {}"],
            ),
            (
                "class A<K> is B<T>\nclass C {}",
                vec!["class A<K> is B<T>\n", "class C {}"],
            ),
            ("class A<K\nclass B {}", vec!["class A<K\n", "class B {}"]),
            (
                "class A is B<T\nclass C {}",
                vec!["class A is B<T\n", "class C {}"],
            ),
            (
                "foreign class A\nclass B {}",
                vec!["foreign class A\n", "class B {}"],
            ),
            ("class A\n", vec!["class A\n"]),
            ("class A\n\n", vec!["class A\n\n"]),
            ("class A {\n", vec!["class A {\n"]),
            ("class A {\n\n", vec!["class A {\n\n"]),
        ] {
            let result = parse(source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
        }
    }

    #[test]
    fn test_class_span_stops_at_its_last_token_when_no_newline_was_skipped() {
        for (source, expected) in [
            ("class A {", vec!["class A {"]),
            ("class A<K {}", vec!["class A<K {}"]),
            (
                "class A {} x\nclass B {}",
                vec!["class A {}", "x", "class B {}"],
            ),
        ] {
            let result = parse(source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
        }
    }

    // ---- View classes ----

    /// `(is_view, is_foreign)` of every class in the source, in order.
    fn flags(source: &str) -> Vec<(bool, bool)> {
        let result = parse(source);
        class_decls(&result)
            .iter()
            .map(|class| (class.is_view, class.is_foreign))
            .collect()
    }

    /// How many diagnostics reading the whole source reports.
    fn diagnostic_count(source: &str) -> usize {
        parse(source).diagnostics.len()
    }

    #[test]
    fn test_view_class() {
        let result = parse("view class A {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].is_view);
        assert!(!decls[0].is_foreign);
        assert_eq!(decls[0].name.1, 11..12);
        assert_eq!(result.module[0].1, 0..15);
    }

    #[test]
    fn test_a_class_without_view_is_not_a_view() {
        for source in ["class A {}", "foreign class A {}", "#a\nclass A {}"] {
            let result = parse(source);
            assert_clean(&result);
            assert!(!class_decls(&result)[0].is_view, "{source:?}");
        }
    }

    #[test]
    fn test_view_may_be_followed_by_newlines_and_comments() {
        for source in [
            "view\nclass A {}",
            "view\n\n\nclass A {}",
            "view /* c */ class A {}",
            "view // c\nclass A {}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(flags(source), vec![(true, false)], "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
        }
    }

    #[test]
    fn test_view_class_with_type_arguments_and_a_superclass() {
        for (source, args, has_parent) in [
            ("view class A<T> {}", 1, false),
            ("view class A<K, V> {}", 2, false),
            ("view class A<T: Comparable> {}", 1, false),
            ("view class A is B {}", 0, true),
            ("view class A<T> is B<T> {}", 1, true),
            ("view class A<T>\nis B<T>\n{\n}", 1, true),
            ("view class A is\nB {}", 0, true),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_view, "{source:?}");
            assert_eq!(decls[0].type_args.len(), args, "{source:?}");
            assert_eq!(decls[0].parent.is_some(), has_parent, "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
        }
    }

    #[test]
    fn test_the_span_of_a_view_class_starts_at_view() {
        for (source, text) in [
            ("view class A {}", "view class A {}"),
            ("view class A {}\n", "view class A {}"),
            ("\n\nview class A {}", "view class A {}"),
            ("view\nclass A\n{}", "view\nclass A\n{}"),
            ("view class A<T> is B<T> {}", "view class A<T> is B<T> {}"),
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), vec![text], "{source:?}");
        }
    }

    #[test]
    fn test_a_view_class_keeps_its_attributes() {
        for (source, names) in [
            ("#a\nview class A {}", vec!["a"]),
            ("#a\n#b\nview class A {}", vec!["a", "b"]),
            ("#a\n\nview\nclass A {}", vec!["a"]),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_view, "{source:?}");
            let found: Vec<_> = decls[0]
                .attributes
                .iter()
                .map(|(attribute, _)| &source[attribute.name.1.clone()])
                .collect();
            assert_eq!(found, names, "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
        }
    }

    #[test]
    fn test_view_applies_only_to_the_class_after_it() {
        for (source, expected) in [
            (
                "view class A {}\nclass B {}",
                vec![(true, false), (false, false)],
            ),
            (
                "class A {}\nview class B {}",
                vec![(false, false), (true, false)],
            ),
            (
                "view class A {}\nview class B {}",
                vec![(true, false), (true, false)],
            ),
            (
                "class A {}\nview class B {}\nclass C {}",
                vec![(false, false), (true, false), (false, false)],
            ),
            (
                "foreign class A {}\nview class B {}",
                vec![(false, true), (true, false)],
            ),
            (
                "view class A {}\nforeign class B {}",
                vec![(true, false), (false, true)],
            ),
            (
                "view class A {}\n\n\nclass B {}",
                vec![(true, false), (false, false)],
            ),
        ] {
            assert_clean(&parse(source));
            assert_eq!(flags(source), expected, "{source:?}");
        }
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_a_view_class_without_a_name_is_reported() {
        for (source, kinds) in [
            ("view class {}", vec![]),
            ("view class 42 {}", vec!["block"]),
            ("view class view {}", vec!["block"]),
            ("view class class {}", vec!["block"]),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source}");
            assert_eq!(statement_kinds(&result), kinds, "{source}");
        }
        assert_eq!(parse("view class {}").diagnostics[0].labels[0].span, 11..12);
        assert_eq!(parse("view class").diagnostics[0].labels[0].span, 10..10);
    }

    #[test]
    fn test_view_is_not_a_class_name() {
        for (source, message, span) in [
            ("class view {}", "expected class name", 6..10),
            ("foreign class view {}", "expected class name", 14..18),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec![message], "{source}");
            assert_eq!(result.diagnostics[0].labels[0].span, span, "{source}");
            assert!(class_decls(&result).is_empty(), "{source}");
        }
    }

    #[test]
    fn test_view_is_not_a_superclass_name() {
        let result = parse("class A is view {}");
        assert_eq!(messages(&result)[0], "expected superclass");
        assert_eq!(result.diagnostics[0].labels[0].span, 11..15);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].parent.is_none());
    }

    #[test]
    fn test_an_unclosed_view_class_is_still_a_view_class() {
        for (source, span) in [
            ("view class A {", 14..14),
            ("view class A {\n", 14..14),
            ("view class A is B {", 19..19),
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, span, "{source:?}");
            assert!(class_decls(&result)[0].is_view, "{source:?}");
        }
    }

    #[test]
    fn test_a_view_class_without_a_brace_is_still_a_view_class() {
        for source in ["view class A", "view class A is B"] {
            let result = parse(source);
            assert_eq!(
                messages(&result)[0],
                "expected '{' after class name",
                "{source:?}"
            );
            assert!(class_decls(&result)[0].is_view, "{source:?}");
        }
    }

    #[test]
    fn test_recovery_after_a_bad_view_class_header() {
        for (source, name, expected) in [
            ("view class {}\nview class B {}", 25..26, (true, false)),
            ("view class {}\nclass B {}", 20..21, (false, false)),
            ("view class {}\nforeign class B {}", 28..29, (false, true)),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(decls[0].name.1, name, "{source:?}");
            assert_eq!(
                (decls[0].is_view, decls[0].is_foreign),
                expected,
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_view_with_no_class_after_it_reads_no_class() {
        for source in ["view", "view\n", "view\n\n", "view view"] {
            let result = parse(source);
            assert!(class_decls(&result).is_empty(), "{source:?}");
        }
    }

    // ---- Combined with other modifiers ----

    #[test]
    fn test_view_before_foreign_is_reported() {
        for source in [
            "view foreign class A {}",
            "view\nforeign\nclass A {}",
            "view foreign class A is B {}",
        ] {
            let result = parse(source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn test_foreign_before_view_is_reported() {
        for source in ["foreign view class A {}", "foreign\nview\nclass A {}"] {
            let result = parse(source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn test_view_with_unsafe_or_volatile_is_reported() {
        for source in [
            "view unsafe class A {}",
            "unsafe view class A {}",
            "view volatile class A {}",
            "volatile view class A {}",
            "view\nunsafe\nclass A {}",
        ] {
            let result = parse(source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn test_a_repeated_view_is_reported() {
        for source in [
            "view view class A {}",
            "view\nview\nclass A {}",
            "view view view class A {}",
        ] {
            assert!(diagnostic_count(source) >= 1, "{source:?}");
        }
    }

    #[test]
    fn test_each_extra_repeat_of_view_is_reported() {
        let counts: Vec<usize> = (1..=3)
            .map(|times| diagnostic_count(&format!("{}class A {{}}", "view ".repeat(times))))
            .collect();
        assert_eq!(counts[0], 0, "{counts:?}");
        assert!(counts[0] < counts[1] && counts[1] < counts[2], "{counts:?}");
    }

    #[test]
    fn test_a_view_class_with_a_repeated_view_is_still_read() {
        for source in [
            "view view class A {}",
            "view\nview\nclass A {}",
            "view view view class A {}",
        ] {
            let result = parse(source);
            let decls = class_decls(&result);
            assert_eq!(result.module.len(), 1, "{source:?}");
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_view, "{source:?}");
            assert_eq!(&source[decls[0].name.1.clone()], "A", "{source:?}");
        }
    }

    // ---- Foreign classes and `is` ----

    const FOREIGN_SUPERCLASS_ERROR: &str = "foreign class can not have a superclass";

    #[test]
    fn test_a_foreign_class_with_a_superclass_is_reported() {
        for source in [
            "foreign class A is B {}",
            "foreign class A\nis B {}",
            "foreign class A\n\nis\nB {}",
            "foreign\nclass A is B {}",
            "foreign class A<T> is B<T> {}",
            "foreign class A is B<T> {}",
            "foreign class A is B {\n}",
            "foreign class A is B is C {}",
            "#a\nforeign class A is B {}",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec![FOREIGN_SUPERCLASS_ERROR],
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_no_foreign_class_keeps_a_superclass() {
        for source in [
            "foreign class A is B {}",
            "foreign class A\nis B {}",
            "foreign class A<T> is B<T> {}",
            "#a\nforeign class A is B {}",
            "foreign class A is B {}\nforeign class C is D {}",
        ] {
            let result = parse(source);
            assert!(
                class_decls(&result)
                    .iter()
                    .all(|class| !(class.is_foreign && class.parent.is_some())),
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_the_foreign_superclass_error_comes_before_any_check_of_the_name() {
        for source in [
            "foreign class A is {}",
            "foreign class A is",
            "foreign class A is\n",
            "foreign class A is 42 {}",
            "foreign class A is \"B\" {}",
            "foreign class A is class B {}",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec![FOREIGN_SUPERCLASS_ERROR],
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_the_label_of_the_foreign_superclass_error_is_inside_the_is_clause() {
        for (source, clause) in [
            ("foreign class A is B {}", "is B"),
            ("foreign class A\nis B {}", "is B"),
            ("foreign class A is\nB {}", "is\nB"),
            ("foreign class A<T> is B<T> {}", "is B<T>"),
            ("foreign class A is", "is"),
        ] {
            let result = parse(source);
            let label = result.diagnostics[0].labels[0].span.clone();
            let from = source.find(clause).expect("the source holds the clause");
            assert!(
                label.start >= from && label.end <= from + clause.len(),
                "{source:?}: {label:?}"
            );
        }
    }

    #[test]
    fn test_a_foreign_class_without_is_is_still_read() {
        for (source, args) in [
            ("foreign class A {}", 0),
            ("foreign class A\n{}", 0),
            ("foreign class A<T> {}", 1),
            ("foreign class A<K, V> {\n}", 2),
            ("#a\nforeign class A {}", 0),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_foreign, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
            assert_eq!(decls[0].type_args.len(), args, "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
        }
    }

    #[test]
    fn test_a_class_that_is_not_foreign_may_still_have_a_superclass() {
        for source in [
            "class A is B {}",
            "class A\nis B {}",
            "class A<T> is B<T> {}",
            "view class A is B {}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert!(!decls[0].is_foreign, "{source:?}");
            assert!(decls[0].parent.is_some(), "{source:?}");
        }
    }

    #[test]
    fn test_recovery_after_a_foreign_class_with_a_superclass() {
        // (is_view, is_foreign, has a superclass) of the classes that are read.
        for (source, expected) in [
            (
                "foreign class A is B {}\nclass C {}",
                vec![(false, false, false)],
            ),
            (
                "foreign class A is B {}\nclass C is D {}",
                vec![(false, false, true)],
            ),
            (
                "foreign class A is B {}\nforeign class C {}",
                vec![(false, true, false)],
            ),
            (
                "foreign class A is B {}\nview class C {}",
                vec![(true, false, false)],
            ),
            (
                "#a\nforeign class A is B {}\nclass C {}",
                vec![(false, false, false)],
            ),
            (
                "class A {}\nforeign class B is C {}\nclass D {}",
                vec![(false, false, false), (false, false, false)],
            ),
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec![FOREIGN_SUPERCLASS_ERROR],
                "{source:?}"
            );
            let decls = class_decls(&result);
            let found: Vec<_> = decls
                .iter()
                .map(|class| (class.is_view, class.is_foreign, class.parent.is_some()))
                .collect();
            assert_eq!(found, expected, "{source:?}");
            assert!(
                decls.iter().all(|class| class.attributes.is_empty()),
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_two_foreign_classes_with_superclasses_are_both_reported() {
        let result = parse("foreign class A is B {}\nforeign class C is D {}");
        assert_eq!(
            messages(&result),
            vec![FOREIGN_SUPERCLASS_ERROR, FOREIGN_SUPERCLASS_ERROR]
        );
        assert!(class_decls(&result).is_empty());
    }

    #[test]
    fn test_foreign_view_with_a_superclass_reports_both_problems() {
        let result = parse("foreign view class A is B {}");
        let found = messages(&result);
        assert!(found.contains(&FOREIGN_SUPERCLASS_ERROR), "{found:?}");
        assert!(found.contains(&"unexpected 'view' modifier"), "{found:?}");
    }

    // Every prefix and suffix of a source with foreign classes that have a
    // superclass is read without a panic, and every span lies inside the cut.
    #[test]
    fn test_every_cut_of_a_foreign_class_with_a_superclass_is_read_without_a_panic() {
        let source =
            "#a\nforeign class A<T> is B<T> {}\nclass C is D {}\nforeign\nclass E\nis F {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse(cut);
                module_texts(cut, &result);
            }
        }
    }

    // ---- Cuts ----

    // Every prefix and suffix of a source made of view classes is read without
    // a panic, and every statement span lies inside the cut.
    #[test]
    fn test_every_cut_of_a_view_class_source_is_read_without_a_panic() {
        let source =
            "#a\nview class A<T> is B<T> {}\nview foreign class C {}\nview view class D {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse(cut);
                module_texts(cut, &result);
            }
        }
    }
    // ---- The superclass is a path type ----

    /// The source text of each type that a `with` chain joins, left to right.
    fn with_texts<'a>(source: &'a str, ty: &Spanned<Type>) -> Vec<&'a str> {
        match &ty.0 {
            Type::With { left, binding } => {
                let mut texts = with_texts(source, left);
                texts.extend(with_texts(source, binding));
                texts
            }
            _ => vec![&source[ty.1.clone()]],
        }
    }

    #[test]
    fn test_a_superclass_may_be_a_dotted_path() {
        let result = parse("class A is geo.Base<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        let parent = parent_of(decls[0]);
        let segments: Vec<_> = parent.path.iter().map(|(_, span)| span.clone()).collect();
        assert_eq!(segments, vec![11..14, 15..19]);
        assert_eq!(arg_spans(parent.type_args), vec![20..21]);
        assert_eq!(decls[0].parent.as_ref().unwrap().1, 11..22);
    }

    #[test]
    fn test_a_superclass_that_is_not_a_path_is_reported() {
        for source in [
            "class A is ?B {}",
            "class A is &B {}",
            "class A is Func(B) {}",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["invalid superclass type"],
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
        }
    }

    #[test]
    fn test_a_superclass_can_be_followed_by_with_types() {
        for (source, texts) in [
            ("class A is B with C {}", vec!["B", "C"]),
            ("class A is B with C with D {}", vec!["B", "C", "D"]),
            ("class A is B<T> with C<U> {}", vec!["B<T>", "C<U>"]),
            ("class A is B\nwith C {}", vec!["B", "C"]),
            ("class A is geo.B with geo.C {}", vec!["geo.B", "geo.C"]),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert!(matches!(parent.0, Type::With { .. }), "{source:?}");
            assert_eq!(with_texts(source, parent), texts, "{source:?}");
            assert_eq!(parent.1, 11..source.find(" {").unwrap(), "{source:?}");
        }
    }

    #[test]
    fn test_a_with_after_a_superclass_needs_a_type() {
        let result = parse("class A is B with {}");
        assert_eq!(messages(&result), vec!["expected type after 'with'"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(parent_of(decls[0]).path[0].1, 11..12);
    }
    // ---- A missing superclass ----

    #[test]
    fn test_a_missing_superclass_is_one_error_at_the_brace() {
        for (source, label) in [
            ("class Dog is {}", 13..14),
            ("class Dog is  {}", 14..15),
            ("class Dog is\n{}", 13..14),
            ("class Dog is\n\n{}", 14..15),
            ("class Dog is // c\n{}", 18..19),
            ("class Dog<T> is {}", 16..17),
            ("class Dog<T: Comparable> is {}", 28..29),
            ("view class Dog is {}", 18..19),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), vec!["expected superclass"], "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            assert_eq!(result.module[0].1, 0..source.len(), "{source:?}");
        }
    }

    #[test]
    fn test_a_class_with_a_missing_superclass_keeps_its_header() {
        for (source, is_view, type_args) in [
            ("class Dog is {}", false, 0),
            ("class Dog<T> is {}", false, 1),
            ("class Dog<K, V> is {}", false, 2),
            ("view class Dog is {}", true, 0),
            ("view class Dog<T> is {}", true, 1),
        ] {
            let result = parse(source);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(&source[decls[0].name.1.clone()], "Dog", "{source:?}");
            assert_eq!(decls[0].is_view, is_view, "{source:?}");
            assert!(!decls[0].is_foreign, "{source:?}");
            assert_eq!(decls[0].type_args.len(), type_args, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
        }
    }

    #[test]
    fn test_every_class_with_a_missing_superclass_is_reported() {
        let result = parse("class Dog is {}\nclass B is {}");
        assert_eq!(
            messages(&result),
            vec!["expected superclass", "expected superclass"]
        );
        let labels: Vec<_> = result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.labels[0].span.clone())
            .collect();
        assert_eq!(labels, vec![13..14, 27..28]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert!(decls.iter().all(|class| class.parent.is_none()));
    }

    #[test]
    fn test_a_missing_superclass_does_not_affect_the_next_class() {
        let result = parse("class A is {}\nclass B is C {}");
        assert_eq!(messages(&result), vec!["expected superclass"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert!(decls[0].parent.is_none());
        assert_eq!(parent_of(decls[1]).path[0].1, 25..26);
    }

    #[test]
    fn test_a_token_that_can_not_start_a_type_after_is_is_reported() {
        for (source, label) in [
            ("class Dog is }", 13..14),
            ("class Dog is )", 13..14),
            ("class Dog is ,", 13..14),
            ("class Dog is <", 13..14),
            ("class Dog is >", 13..14),
            ("class Dog is :", 13..14),
            ("class Dog is .", 13..14),
            ("class Dog is =", 13..14),
            ("class Dog is ;", 13..14),
            ("class Dog is is B {}", 13..15),
            ("class Dog is with B {}", 13..17),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], "expected superclass", "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls[0].name.1, 6..9, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
        }
    }

    #[test]
    fn test_a_missing_superclass_before_another_class_keeps_both_classes() {
        let result = parse("class Dog is\nclass B {}");
        assert_eq!(messages(&result)[0], "expected superclass");
        assert_eq!(result.diagnostics[0].labels[0].span, 13..18);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(decls[1].name.1, 19..20);
        assert!(decls.iter().all(|class| class.parent.is_none()));
    }

    #[test]
    fn test_every_cut_of_a_class_with_a_missing_superclass_is_read_without_a_panic() {
        let source = "#a\nview class A<T> is {}\nclass B is\nclass C is D {}\nclass E is\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse(cut);
                module_texts(cut, &result);
            }
        }
    }
    // ---- A parenthesized superclass ----

    #[test]
    fn test_a_parenthesized_superclass_spans_only_the_path() {
        for (source, span) in [
            ("class A is B {}", 11..12),
            ("class A is (B) {}", 12..13),
            ("class A is (B<T>) {}", 12..16),
            ("class A is (geo.B) {}", 12..17),
            ("class A is (\nB) {}", 13..14),
            ("class A is (B)\n{}", 12..13),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert!(matches!(parent.0, Type::Path { .. }), "{source:?}");
            assert_eq!(parent.1, span, "{source:?}");
        }
    }

    #[test]
    fn test_the_span_of_a_parenthesized_superclass_ignores_spaces_and_nested_parentheses() {
        for (source, span) in [
            ("class A is ( B ) {}", 13..14),
            ("class A is (B\n) {}", 12..13),
            ("class A is ((B)) {}", 13..14),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert_eq!(parent.1, span, "{source:?}");
        }
    }

    #[test]
    fn test_a_parenthesized_superclass_before_with_keeps_only_the_path_on_its_left() {
        for (source, texts) in [
            ("class A is (B) with C {}", vec!["B", "C"]),
            ("class A is (B<T>) with C {}", vec!["B<T>", "C"]),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert_eq!(with_texts(source, parent), texts, "{source:?}");
        }
    }

    #[test]
    fn test_an_unclosed_parenthesis_around_a_superclass_is_reported() {
        let source = "class A is (B {}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected ')'"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        let parent = decls[0].parent.as_ref().expect("the path is kept");
        assert_eq!(&source[parent.1.clone()], "B");
    }

    #[test]
    fn test_a_parenthesized_superclass_that_is_not_a_path_is_reported() {
        for source in [
            "class A is () {}",
            "class A is (?B) {}",
            "class A is (&B) {}",
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["invalid superclass type"],
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
        }
    }
}
