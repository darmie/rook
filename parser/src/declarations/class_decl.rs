use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{Parser, ast::{self, Attribute, Stmt, SuperClassDecl}, lexer::Token};

impl Parser {
    pub (crate) fn class_decl(
        &mut self,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
        is_foreign: bool,
    ) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
       
        if !self.check(&Token::Class){
            return None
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
            self.skip_new_lines();
            if !self.check(&Token::Ident) {
                let span = self.cur_span();
                self.diagnostics
                    .push(Diagnostic::error("expected superclass name").with_label(span, "here"));
                return None;
            }
            self.advance();

            let s_class_name = self.previous().text.clone();
            let s_class_name_span = self.previous().span.clone();
            let s_class_sym = self.interner.intern(&s_class_name);

            let s_type_args = if self.check(&Token::Lt) {
                self.parse_type_args()
            } else {
                Vec::new()
            };

            Some((
                SuperClassDecl {
                    name: (s_class_sym, s_class_name_span.clone()),
                    type_args: s_type_args,
                },
                s_class_name_span.start..self.prev_span().end,
            ))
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
    use crate::ast::Stmt;
    use crate::parser_tests::{
        arg_spans, assert_clean, class_decls, messages, module_texts, parent_of, parse,
        statement_kinds,
    };
    use rook_common::interner::Interner;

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
    fn test_foreign_class_with_superclass() {
        let result = parse("foreign class Handle is Resource {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].is_foreign);
        assert_eq!(
            decls[0].parent.as_ref().map(|(_, s)| s.clone()),
            Some(24..32)
        );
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
    fn test_missing_superclass_name() {
        // After a rejected `class`, the `Animal` is an expression statement and
        // the `{}` is an empty block statement.
        for (source, kinds) in [
            ("class Dog is {}", vec![]),
            ("class Dog is 42 {}", vec!["block"]),
            ("class Dog is \"A\" {}", vec!["block"]),
            ("class Dog is class Animal {}", vec!["expr", "block"]),
        ] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec!["expected superclass name"],
                "{source}"
            );
            assert_eq!(statement_kinds(&result), kinds, "{source}");
        }
        let result = parse("class Dog is {}");
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
    }

    #[test]
    fn test_missing_superclass_name_at_end_of_input() {
        let result = parse("class Dog is");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 12..12);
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
    fn test_recovery_after_a_missing_superclass_name() {
        let result = parse("class Dog is {}\nclass B {}");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(decls[0].name.1, 22..23);
    }

    // ---- Newline before `is` ----

    #[test]
    fn test_newline_before_is() {
        for source in [
            "class Dog\nis Animal {}",
            "class Dog\n\nis Animal {}",
            "class Dog<T>\nis Animal {}",
            "class Dog\nis\nAnimal\n{}",
            "foreign class Handle\nis Resource {}",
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
        assert_eq!(parent_of(decls[0]).name.1, 13..19);
        assert_eq!(result.module[0].1, 0..22);
    }

    #[test]
    fn test_newline_before_is_with_type_arguments() {
        let result = parse("class Dog<T>\nis Animal<T> {}");
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(arg_spans(&decls[0].type_args), vec![10..11]);
        let parent = parent_of(decls[0]);
        assert_eq!(parent.name.1, 16..22);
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
    fn test_missing_superclass_name_after_a_newline() {
        let result = parse("class Dog\nis {}");
        assert_eq!(messages(&result), vec!["expected superclass name"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 13..14);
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
}
