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
            if self.is_at_end() {
                self.diagnostics.push(
                    Diagnostic::error("expected superclass").with_label(self.cur_span(), "here"),
                );
                return None;
            }
            match self.type_expression(false, true) {
                Some((t, pos)) => match t {
                    Type::Path { .. } => {
                        if let Some(with_binding) =
                            self.with_binding_expression((t.clone(), pos.clone()), pos.start)
                        {
                            Some(with_binding)
                        } else {
                            Some((t, pos))
                        }
                    }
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
                    self.diagnostics.push(
                        Diagnostic::error("expected superclass")
                            .with_label(self.cur_span(), "here"),
                    );
                    None
                }
            }
        } else {
            None
        };

        let mut members = vec![];
        let mut end = self.prev_span().end;
        self.skip_new_lines();
        if !self.check(&Token::LeftBrace) {
            self.diagnostics
                .push(Diagnostic::error("expected '{'").with_label(start..end, "here"));
        }
        if self.match_token(&Token::LeftBrace) {
            end = self.prev_span().end;
            self.skip_new_lines();

            match self.peek() {
                Some(Token::Class | Token::Function | Token::Protocol) => {
                    self.skip_new_lines();
                }
                _ => {
                    members = self.parse_members(is_foreign, false);
                }
            }
            if self.expect(&Token::RightBrace, "expected '}' after class body") {
                end = self.prev_span().end;
            } else {
                if !self.is_at_end() {
                    end = self.prev_span().end;
                } else {
                    end = self.cur_span().end;
                }
            }
        }
        self.expect_statement_end();
        Some((
            Stmt::Class(ast::ClassDecl {
                name: (class_sym, class_name_span),
                parent: superclass,
                is_foreign,
                is_view,
                members,
                type_args,
                attributes,
            }),
            start..end,
        ))
    }
}

#[cfg(test)]
mod class_decl_test {
    use crate::ast::{Member, Method, MethodOps, MethodSig, Parameter, Stmt, Type};
    use crate::parser_tests::{
        arg_spans, assert_clean, class_decls, messages, module_texts, parent_of, parse, parse_with,
        statement_kinds,
    };
    use crate::{Parser, ParserResult};
    use rook_common::{Span, Spanned, SymbolId, interner::Interner};
    use rook_diagnostics::Severity;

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
        assert_eq!(*span, 9..23);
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
        assert!(class.members.is_empty());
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
        let mut interner = Interner::new();
        // The `{}` after a rejected name is an empty block statement.
        for (source, kinds) in [
            ("class {}", vec![]),
            ("class 42 {}", vec!["block"]),
            ("class \"A\" {}", vec!["block"]),
            ("class class {}", vec!["block"]),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source}");
            assert_eq!(statement_kinds(&result), kinds, "{source}");
            interner = result.interner;
        }
        let result = parse_with(interner, "class {}");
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
        let mut interner = Interner::new();
        for source in [
            "class Person {",
            "class Person {\n",
            "class Person {\n    \n",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec!["expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, 14..14, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_missing_open_brace() {
        let result = parse("class A");
        assert_eq!(messages(&result)[0], "expected '{'");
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
        let mut interner = Interner::new();
        for source in [
            "class Dog is\nAnimal {}",
            "class Dog is Animal\n{}",
            "class Dog is Animal {\n}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert!(class_decls(&result)[0].parent.is_some(), "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for (source, first) in [
            ("class Dog is 42 {}", "invalid type expression"),
            ("class Dog is \"A\" {}", "invalid type expression"),
            ("class Dog is class Animal {}", "expected superclass"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], first, "{source}");
            assert!(
                messages(&result).contains(&"expected superclass"),
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls[0].name.1, 6..9, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_missing_superclass_at_end_of_input() {
        let result = parse("class Dog is");
        assert_eq!(messages(&result), vec!["expected superclass"]);
        assert_eq!(result.diagnostics[0].labels[0].span, 12..12);
        assert!(class_decls(&result).is_empty());
    }

    #[test]
    fn test_superclass_must_come_before_the_brace() {
        let result = parse("class Dog { is Animal }");
        assert_eq!(
            messages(&result)[0],
            "expected member name, operator or subscript"
        );
        assert!(class_decls(&result)[0].parent.is_none());
    }

    #[test]
    fn test_only_one_superclass() {
        let result = parse("class Dog is Animal is Pet {}");
        assert_eq!(messages(&result)[0], "expected '{'");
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
        assert_eq!(messages(&result)[0], "expected '{'");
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
        let mut interner = Interner::new();
        for source in [
            "class Dog\nis Animal {}",
            "class Dog\n\nis Animal {}",
            "class Dog<T>\nis Animal {}",
            "class Dog\nis\nAnimal\n{}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].parent.is_some(), "{source:?}");
            interner = result.interner;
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
        assert_eq!(messages(&result)[0], "expected '{'");
    }

    #[test]
    fn test_name_followed_by_a_newline_and_another_class() {
        let result = parse("class A\nclass B {}");
        assert_eq!(messages(&result)[0], "expected '{'");
        assert_eq!(result.diagnostics[0].labels[0].span, 0..8);
        assert_eq!(class_decls(&result).len(), 2);
    }

    // ---- Spans of classes that end in an error ----

    // A class that ends at a missing `{` ends after the newlines the parser
    // skipped looking for it.
    #[test]
    fn test_class_span_includes_the_newlines_skipped_before_a_missing_brace() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("class A\nclass B {}", vec!["class A\n", "class B {}"]),
            (
                "class A\n\n\nclass B {}",
                vec!["class A\n\n\n", "class B {}"],
            ),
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
        ] {
            let result = parse_with(interner, source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // A class that ends at a missing `}` ends at its `{` or its last member.
    // The newlines after it are not part of the class.
    #[test]
    fn test_class_span_ends_at_its_last_token_before_a_missing_close_brace() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("class A {\nclass B {}", vec!["class A {\n", "class B {}"]),
            ("class A {\n", vec!["class A {"]),
            ("class A {\n\n", vec!["class A {"]),
            (
                "class A {\n  var _x: Num\n",
                vec!["class A {\n  var _x: Num"],
            ),
            (
                "class A {\n  var _x: Num\n\n",
                vec!["class A {\n  var _x: Num"],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_class_span_stops_at_its_last_token_when_no_newline_was_skipped() {
        let mut interner = Interner::new();
        for (source, expected) in [
            ("class A {", vec!["class A {"]),
            ("class A<K {}", vec!["class A<K {}"]),
            (
                "class A {} x\nclass B {}",
                vec!["class A {}", "x", "class B {}"],
            ),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- View classes ----

    /// `(is_view, is_foreign)` of every class in a parse, in order.
    fn flags(result: &ParserResult) -> Vec<(bool, bool)> {
        class_decls(result)
            .iter()
            .map(|class| (class.is_view, class.is_foreign))
            .collect()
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
        let mut interner = Interner::new();
        for source in ["class A {}", "foreign class A {}", "#a\nclass A {}"] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert!(!class_decls(&result)[0].is_view, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_may_be_followed_by_newlines_and_comments() {
        let mut interner = Interner::new();
        for source in [
            "view\nclass A {}",
            "view\n\n\nclass A {}",
            "view /* c */ class A {}",
            "view // c\nclass A {}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(flags(&result), vec![(true, false)], "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_class_with_type_arguments_and_a_superclass() {
        let mut interner = Interner::new();
        for (source, args, has_parent) in [
            ("view class A<T> {}", 1, false),
            ("view class A<K, V> {}", 2, false),
            ("view class A<T: Comparable> {}", 1, false),
            ("view class A is B {}", 0, true),
            ("view class A<T> is B<T> {}", 1, true),
            ("view class A<T>\nis B<T>\n{\n}", 1, true),
            ("view class A is\nB {}", 0, true),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_view, "{source:?}");
            assert_eq!(decls[0].type_args.len(), args, "{source:?}");
            assert_eq!(decls[0].parent.is_some(), has_parent, "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_span_of_a_view_class_starts_at_view() {
        let mut interner = Interner::new();
        for (source, text) in [
            ("view class A {}", "view class A {}"),
            ("view class A {}\n", "view class A {}"),
            ("\n\nview class A {}", "view class A {}"),
            ("view\nclass A\n{}", "view\nclass A\n{}"),
            ("view class A<T> is B<T> {}", "view class A<T> is B<T> {}"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), vec![text], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_view_class_keeps_its_attributes() {
        let mut interner = Interner::new();
        for (source, names) in [
            ("#a\nview class A {}", vec!["a"]),
            ("#a\n#b\nview class A {}", vec!["a", "b"]),
            ("#a\n\nview\nclass A {}", vec!["a"]),
        ] {
            let result = parse_with(interner, source);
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
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_applies_only_to_the_class_after_it() {
        let mut interner = Interner::new();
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
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(flags(&result), expected, "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_a_view_class_without_a_name_is_reported() {
        let mut interner = Interner::new();
        for (source, kinds) in [
            ("view class {}", vec![]),
            ("view class 42 {}", vec!["block"]),
            ("view class view {}", vec!["block"]),
            ("view class class {}", vec!["block"]),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source}");
            assert_eq!(statement_kinds(&result), kinds, "{source}");
            interner = result.interner;
        }
        let result = parse_with(interner, "view class {}");
        assert_eq!(result.diagnostics[0].labels[0].span, 11..12);
        let result = parse_with(result.interner, "view class");
        assert_eq!(result.diagnostics[0].labels[0].span, 10..10);
    }

    #[test]
    fn test_view_is_not_a_class_name() {
        let mut interner = Interner::new();
        for (source, message, span) in [
            ("class view {}", "expected class name", 6..10),
            ("foreign class view {}", "expected class name", 14..18),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec![message], "{source}");
            assert_eq!(result.diagnostics[0].labels[0].span, span, "{source}");
            assert!(class_decls(&result).is_empty(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_is_not_a_superclass_name() {
        let result = parse("class A is view {}");
        assert!(messages(&result).contains(&"expected superclass"));
        assert_eq!(result.diagnostics[0].labels[0].span, 11..15);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].parent.is_none());
    }

    #[test]
    fn test_an_unclosed_view_class_is_still_a_view_class() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("view class A {", 14..14),
            ("view class A {\n", 14..14),
            ("view class A is B {", 19..19),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec!["expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, span, "{source:?}");
            assert!(class_decls(&result)[0].is_view, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_view_class_without_a_brace_is_still_a_view_class() {
        let mut interner = Interner::new();
        for source in ["view class A", "view class A is B"] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "expected '{'", "{source:?}");
            assert!(class_decls(&result)[0].is_view, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_recovery_after_a_bad_view_class_header() {
        let mut interner = Interner::new();
        for (source, name, expected) in [
            ("view class {}\nview class B {}", 25..26, (true, false)),
            ("view class {}\nclass B {}", 20..21, (false, false)),
            ("view class {}\nforeign class B {}", 28..29, (false, true)),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec!["expected class name"], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(decls[0].name.1, name, "{source:?}");
            assert_eq!(
                (decls[0].is_view, decls[0].is_foreign),
                expected,
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_with_no_class_after_it_reads_no_class() {
        let mut interner = Interner::new();
        for source in ["view", "view\n", "view\n\n", "view view"] {
            let result = parse_with(interner, source);
            assert!(class_decls(&result).is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Combined with other modifiers ----

    #[test]
    fn test_view_before_foreign_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "view foreign class A {}",
            "view\nforeign\nclass A {}",
            "view foreign class A is B {}",
        ] {
            let result = parse_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_foreign_before_view_is_reported() {
        let mut interner = Interner::new();
        for source in ["foreign view class A {}", "foreign\nview\nclass A {}"] {
            let result = parse_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_view_with_unsafe_or_volatile_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "view unsafe class A {}",
            "unsafe view class A {}",
            "view volatile class A {}",
            "volatile view class A {}",
            "view\nunsafe\nclass A {}",
        ] {
            let result = parse_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_repeated_view_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "view view class A {}",
            "view\nview\nclass A {}",
            "view view view class A {}",
        ] {
            let result = parse_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_each_extra_repeat_of_view_is_reported() {
        let mut interner = Interner::new();
        let mut counts = Vec::new();
        for times in 1..=3 {
            let source = format!("{}class A {{}}", "view ".repeat(times));
            let result = parse_with(interner, &source);
            counts.push(result.diagnostics.len());
            interner = result.interner;
        }
        assert_eq!(counts[0], 0, "{counts:?}");
        assert!(counts[0] < counts[1] && counts[1] < counts[2], "{counts:?}");
    }

    #[test]
    fn test_a_view_class_with_a_repeated_view_is_still_read() {
        let mut interner = Interner::new();
        for source in [
            "view view class A {}",
            "view\nview\nclass A {}",
            "view view view class A {}",
        ] {
            let result = parse_with(interner, source);
            let decls = class_decls(&result);
            assert_eq!(result.module.len(), 1, "{source:?}");
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_view, "{source:?}");
            assert_eq!(&source[decls[0].name.1.clone()], "A", "{source:?}");
            interner = result.interner;
        }
    }

    // ---- Foreign classes and `is` ----

    const FOREIGN_SUPERCLASS_ERROR: &str = "foreign class can not have a superclass";

    #[test]
    fn test_a_foreign_class_with_a_superclass_is_reported() {
        let mut interner = Interner::new();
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
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec![FOREIGN_SUPERCLASS_ERROR],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_no_foreign_class_keeps_a_superclass() {
        let mut interner = Interner::new();
        for source in [
            "foreign class A is B {}",
            "foreign class A\nis B {}",
            "foreign class A<T> is B<T> {}",
            "#a\nforeign class A is B {}",
            "foreign class A is B {}\nforeign class C is D {}",
        ] {
            let result = parse_with(interner, source);
            assert!(
                class_decls(&result)
                    .iter()
                    .all(|class| !(class.is_foreign && class.parent.is_some())),
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_foreign_superclass_error_comes_before_any_check_of_the_name() {
        let mut interner = Interner::new();
        for source in [
            "foreign class A is {}",
            "foreign class A is",
            "foreign class A is\n",
            "foreign class A is 42 {}",
            "foreign class A is \"B\" {}",
            "foreign class A is class B {}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec![FOREIGN_SUPERCLASS_ERROR],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_label_of_the_foreign_superclass_error_is_inside_the_is_clause() {
        let mut interner = Interner::new();
        for (source, clause) in [
            ("foreign class A is B {}", "is B"),
            ("foreign class A\nis B {}", "is B"),
            ("foreign class A is\nB {}", "is\nB"),
            ("foreign class A<T> is B<T> {}", "is B<T>"),
            ("foreign class A is", "is"),
        ] {
            let result = parse_with(interner, source);
            let label = result.diagnostics[0].labels[0].span.clone();
            let from = source.find(clause).expect("the source holds the clause");
            assert!(
                label.start >= from && label.end <= from + clause.len(),
                "{source:?}: {label:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_class_without_is_is_still_read() {
        let mut interner = Interner::new();
        for (source, args) in [
            ("foreign class A {}", 0),
            ("foreign class A\n{}", 0),
            ("foreign class A<T> {}", 1),
            ("foreign class A<K, V> {\n}", 2),
            ("#a\nforeign class A {}", 0),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].is_foreign, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
            assert_eq!(decls[0].type_args.len(), args, "{source:?}");
            assert_eq!(module_texts(source, &result), vec![source], "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_class_that_is_not_foreign_may_still_have_a_superclass() {
        let mut interner = Interner::new();
        for source in [
            "class A is B {}",
            "class A\nis B {}",
            "class A<T> is B<T> {}",
            "view class A is B {}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert!(!decls[0].is_foreign, "{source:?}");
            assert!(decls[0].parent.is_some(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_recovery_after_a_foreign_class_with_a_superclass() {
        let mut interner = Interner::new();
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
            let result = parse_with(interner, source);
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
            interner = result.interner;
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
        let mut interner = Interner::new();
        let source =
            "#a\nforeign class A<T> is B<T> {}\nclass C is D {}\nforeign\nclass E\nis F {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_with(interner, cut);
                module_texts(cut, &result);
                interner = result.interner;
            }
        }
    }

    // ---- Cuts ----

    // Every prefix and suffix of a source made of view classes is read without
    // a panic, and every statement span lies inside the cut.
    #[test]
    fn test_every_cut_of_a_view_class_source_is_read_without_a_panic() {
        let mut interner = Interner::new();
        let source =
            "#a\nview class A<T> is B<T> {}\nview foreign class C {}\nview view class D {}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_with(interner, cut);
                module_texts(cut, &result);
                interner = result.interner;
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
        let mut interner = Interner::new();
        for source in [
            "class A is ?B {}",
            "class A is &B {}",
            "class A is Func(B) {}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec!["invalid superclass type"],
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_superclass_can_be_followed_by_with_types() {
        let mut interner = Interner::new();
        for (source, texts) in [
            ("class A is B with C {}", vec!["B", "C"]),
            ("class A is B with C with D {}", vec!["B", "C", "D"]),
            ("class A is B<T> with C<U> {}", vec!["B<T>", "C<U>"]),
            ("class A is B\nwith C {}", vec!["B", "C"]),
            ("class A is geo.B with geo.C {}", vec!["geo.B", "geo.C"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert!(matches!(parent.0, Type::With { .. }), "{source:?}");
            assert_eq!(with_texts(source, parent), texts, "{source:?}");
            assert_eq!(parent.1, 11..source.find(" {").unwrap(), "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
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
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec!["expected superclass"], "{source:?}");
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            assert_eq!(result.module[0].1, 0..source.len(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_class_with_a_missing_superclass_keeps_its_header() {
        let mut interner = Interner::new();
        for (source, is_view, type_args) in [
            ("class Dog is {}", false, 0),
            ("class Dog<T> is {}", false, 1),
            ("class Dog<K, V> is {}", false, 2),
            ("view class Dog is {}", true, 0),
            ("view class Dog<T> is {}", true, 1),
        ] {
            let result = parse_with(interner, source);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(&source[decls[0].name.1.clone()], "Dog", "{source:?}");
            assert_eq!(decls[0].is_view, is_view, "{source:?}");
            assert!(!decls[0].is_foreign, "{source:?}");
            assert_eq!(decls[0].type_args.len(), type_args, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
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
            let result = parse_with(interner, source);
            assert!(
                messages(&result).contains(&"expected superclass"),
                "{source:?}"
            );
            assert_eq!(result.diagnostics[0].labels[0].span, label, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls[0].name.1, 6..9, "{source:?}");
            assert!(decls[0].parent.is_none(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_missing_superclass_before_another_class_keeps_both_classes() {
        let result = parse("class Dog is\nclass B {}");
        assert!(messages(&result).contains(&"expected superclass"));
        assert_eq!(result.diagnostics[0].labels[0].span, 13..18);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].name.1, 6..9);
        assert_eq!(decls[1].name.1, 19..20);
        assert!(decls.iter().all(|class| class.parent.is_none()));
    }

    #[test]
    fn test_every_cut_of_a_class_with_a_missing_superclass_is_read_without_a_panic() {
        let mut interner = Interner::new();
        let source = "#a\nview class A<T> is {}\nclass B is\nclass C is D {}\nclass E is\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_with(interner, cut);
                module_texts(cut, &result);
                interner = result.interner;
            }
        }
    }
    // ---- A parenthesized superclass ----

    #[test]
    fn test_a_parenthesized_superclass_spans_only_the_path() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("class A is B {}", 11..12),
            ("class A is (B) {}", 12..13),
            ("class A is (B<T>) {}", 12..16),
            ("class A is (geo.B) {}", 12..17),
            ("class A is (\nB) {}", 13..14),
            ("class A is (B)\n{}", 12..13),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert!(matches!(parent.0, Type::Path { .. }), "{source:?}");
            assert_eq!(parent.1, span, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_span_of_a_parenthesized_superclass_ignores_spaces_and_nested_parentheses() {
        let mut interner = Interner::new();
        for (source, span) in [
            ("class A is ( B ) {}", 13..14),
            ("class A is (B\n) {}", 12..13),
            ("class A is ((B)) {}", 13..14),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert_eq!(parent.1, span, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_parenthesized_superclass_before_with_keeps_only_the_path_on_its_left() {
        let mut interner = Interner::new();
        for (source, texts) in [
            ("class A is (B) with C {}", vec!["B", "C"]),
            ("class A is (B<T>) with C {}", vec!["B<T>", "C"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            let parent = decls[0].parent.as_ref().expect(source);
            assert_eq!(with_texts(source, parent), texts, "{source:?}");
            interner = result.interner;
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
        let mut interner = Interner::new();
        for source in [
            "class A is () {}",
            "class A is (?B) {}",
            "class A is (&B) {}",
        ] {
            let result = parse_with(interner, source);
            assert!(
                messages(&result).contains(&"invalid superclass type"),
                "{source}"
            );
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source}");
            assert!(decls[0].parent.is_none(), "{source}");
            interner = result.interner;
        }
    }

    // ---- Field members ----

    /// The members of the first class of a parse.
    fn members_of(result: &ParserResult) -> &[Spanned<Member>] {
        &class_decls(result)[0].members
    }

    /// A field member taken apart.
    struct Field {
        name: SymbolId,
        mutable: bool,
        type_span: Option<Span>,
        init_span: Option<Span>,
        attributes: usize,
        is_static: bool,
        is_volatile: bool,
        span: Span,
    }

    fn field_of(member: &Spanned<Member>) -> Field {
        match &member.0 {
            Member::Field {
                name,
                mutable,
                type_hint,
                initializer,
                attributes,
                is_static,
                is_volatile,
            } => Field {
                name: *name,
                mutable: *mutable,
                type_span: type_hint.as_ref().map(|t| t.1.clone()),
                init_span: initializer.as_ref().map(|e| e.1.clone()),
                attributes: attributes.len(),
                is_static: *is_static,
                is_volatile: *is_volatile,
                span: member.1.clone(),
            },
            Member::Method(_) => panic!("expected a field, found a method"),
        }
    }

    fn fields_of(result: &ParserResult) -> Vec<Field> {
        members_of(result).iter().map(field_of).collect()
    }

    fn text<'a>(source: &'a str, span: &Span) -> &'a str {
        &source[span.clone()]
    }

    /// Parses in a worker thread, so that a parser that never returns fails
    /// the test and does not hang the run.
    fn parse_within(interner: Interner, source: &str) -> ParserResult {
        let (sender, receiver) = std::sync::mpsc::channel();
        let owned = source.to_string();
        std::thread::spawn(move || {
            let _ = sender.send(parse_with(interner, &owned));
        });
        receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("the parser did not finish on {source:?}"))
    }

    #[test]
    fn test_a_class_reads_a_var_field() {
        let source = "class A {\n  var _x: Num\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 1);
        let field = &fields[0];
        assert_eq!(field.name, result.interner.intern("_x"));
        assert!(field.mutable);
        assert_eq!(text(source, field.type_span.as_ref().unwrap()), "Num");
        assert!(field.init_span.is_none());
        assert_eq!(field.attributes, 0);
    }

    #[test]
    fn test_let_declares_an_immutable_field() {
        let source = "class A {\n  let _id: U32\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, result.interner.intern("_id"));
        assert!(!fields[0].mutable);
        assert_eq!(text(source, fields[0].type_span.as_ref().unwrap()), "U32");
    }

    #[test]
    fn test_a_field_reads_any_type_expression() {
        let mut interner = Interner::new();
        for ty in ["Num", "List<Num>", "?Num", "geo.Point", "Func(Num): Num"] {
            let source = format!("class A {{\n  var _x: {ty}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let fields = fields_of(&result);
            assert_eq!(fields.len(), 1, "{ty}");
            assert_eq!(
                text(&source, fields[0].type_span.as_ref().unwrap()),
                ty,
                "{ty}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_field_reads_its_initializer() {
        let mut interner = Interner::new();
        for init in ["4.5", "1", "\"a\"", "[1, 2]", "other"] {
            for keyword in ["var", "let"] {
                let source = format!("class A {{\n  {keyword} _x: Num = {init}\n}}");
                let result = parse_with(interner, &source);
                assert_clean(&result);
                let fields = fields_of(&result);
                assert_eq!(fields.len(), 1, "{source:?}");
                let field = &fields[0];
                assert_eq!(field.mutable, keyword == "var", "{source:?}");
                assert_eq!(
                    text(&source, field.init_span.as_ref().unwrap()),
                    init,
                    "{source:?}"
                );
                assert_eq!(
                    text(&source, field.type_span.as_ref().unwrap()),
                    "Num",
                    "{source:?}"
                );
                interner = result.interner;
            }
        }
    }

    #[test]
    fn test_a_field_span_covers_its_declaration_and_nothing_else() {
        let mut interner = Interner::new();
        for (source, declaration) in [
            ("class A {\n  var _x: Num\n}", "var _x: Num"),
            ("class A {\n  let _x: Num = 1\n}", "let _x: Num = 1"),
            ("class A {\n  static var _x: Num\n}", "static var _x: Num"),
            (
                "class A {\n  volatile var _x: Num\n}",
                "volatile var _x: Num",
            ),
            (
                "class A {\n  static volatile var _x: Num\n}",
                "static volatile var _x: Num",
            ),
            (
                "class A {\n  var _x: List<Num> = other\n}",
                "var _x: List<Num> = other",
            ),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let fields = fields_of(&result);
            assert_eq!(fields.len(), 1, "{source:?}");
            assert_eq!(text(source, &fields[0].span), declaration, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_the_parts_of_a_field_lie_inside_its_span_in_order() {
        let source = "class A {\n  var _x: Num = 4.5\n}";
        let result = parse(source);
        assert_clean(&result);
        let field = &fields_of(&result)[0];
        let ty = field.type_span.as_ref().unwrap();
        let init = field.init_span.as_ref().unwrap();
        assert!(field.span.start <= ty.start && ty.end <= init.start);
        assert!(init.end <= field.span.end);
    }

    #[test]
    fn test_fields_are_read_in_source_order() {
        let source = "class A {\n  var _a: Num\n  let _b: Str\n  var _c: Bool = 1\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        let names: Vec<SymbolId> = ["_a", "_b", "_c"]
            .iter()
            .map(|n| result.interner.intern(n))
            .collect();
        assert_eq!(fields.iter().map(|f| f.name).collect::<Vec<_>>(), names);
        assert_eq!(
            fields.iter().map(|f| f.mutable).collect::<Vec<_>>(),
            vec![true, false, true]
        );
        assert_eq!(
            fields
                .iter()
                .map(|f| text(source, &f.span))
                .collect::<Vec<_>>(),
            vec!["var _a: Num", "let _b: Str", "var _c: Bool = 1"]
        );
    }

    #[test]
    fn test_blank_lines_and_comments_between_fields_are_skipped() {
        let source =
            "class A {\n  // first\n  var _a: Num // trailing\n\n\n  // second\n  var _b: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(
            fields
                .iter()
                .map(|f| text(source, &f.span))
                .collect::<Vec<_>>(),
            vec!["var _a: Num", "var _b: Num"]
        );
    }

    #[test]
    fn test_fields_may_share_a_line() {
        let mut interner = Interner::new();
        for source in [
            "class A { var _x: Num  var _y: Num }",
            "class A {\n  var _x: Num  var _y: Num\n}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let fields = fields_of(&result);
            assert_eq!(
                fields
                    .iter()
                    .map(|f| text(source, &f.span))
                    .collect::<Vec<_>>(),
                vec!["var _x: Num", "var _y: Num"],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_semicolon_may_end_a_field() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  var _x: Num;\n  var _y: Num\n}",
            "class A { var _x: Num; var _y: Num }",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let fields = fields_of(&result);
            assert_eq!(
                fields
                    .iter()
                    .map(|f| text(source, &f.span))
                    .collect::<Vec<_>>(),
                vec!["var _x: Num", "var _y: Num"],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_static_and_volatile_fields_are_read() {
        let mut interner = Interner::new();
        for (source, mutable) in [
            ("class A {\n  static var _x: Num\n}", true),
            ("class A {\n  static let _x: Num\n}", false),
            ("class A {\n  volatile var _x: Num\n}", true),
            ("class A {\n  volatile let _x: Num\n}", false),
            ("class A {\n  static volatile var _x: Num\n}", true),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let fields = fields_of(&result);
            assert_eq!(fields.len(), 1, "{source:?}");
            assert_eq!(fields[0].mutable, mutable, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_static_field_may_start_with_two_underscores() {
        let source = "class A {\n  static var __count: Num\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, result.interner.intern("__count"));
    }

    #[test]
    fn test_a_repeated_field_modifier_is_reported_and_the_field_kept() {
        let mut interner = Interner::new();
        for (source, message) in [
            (
                "class A {\n  static static var _x: Num\n}",
                "unexpected 'static'",
            ),
            (
                "class A {\n  volatile volatile var _x: Num\n}",
                "unexpected 'volatile'",
            ),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result), vec![message], "{source:?}");
            assert_eq!(fields_of(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_before_a_field_belong_to_it() {
        let mut interner = Interner::new();
        let source = "class A {\n  #a\n  var _x: Num\n  var _y: Num\n}";
        let mut result = parse_with(interner, source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(
            fields.iter().map(|f| f.attributes).collect::<Vec<_>>(),
            vec![1, 0]
        );
        let a = result.interner.intern("a");
        let Member::Field { attributes, .. } = &members_of(&result)[0].0 else {
            panic!("expected a field");
        };
        assert_eq!(attributes[0].0.name.0, a);
        interner = result.interner;

        let result = parse_with(interner, "class A {\n  #a\n  #b = 1\n  var _x: Num\n}");
        assert_clean(&result);
        assert_eq!(fields_of(&result)[0].attributes, 2);
    }

    #[test]
    fn test_the_span_of_an_attributed_field_starts_at_the_field_or_its_attribute() {
        let source = "class A {\n  #a\n  var _x: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let span = &fields_of(&result)[0].span;
        let shown = text(source, span);
        assert!(shown.ends_with("var _x: Num"), "{shown:?}");
        assert!(
            shown.starts_with('#') || shown.starts_with("var"),
            "{shown:?}"
        );
    }

    #[test]
    fn test_a_class_with_fields_is_one_statement_ending_at_its_brace() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  var _x: Num\n}",
            "class A {\n  var _x: Num\n  let _y: Num\n}",
            "class A {\n  var _x: Num = 1\n}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(statement_kinds(&result), vec!["class"], "{source:?}");
            assert_eq!(result.module[0].1, 0..source.len(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_unclosed_class_keeps_its_fields() {
        let result = parse("class A {\n  var _x: Num\n  var _y: Num\n");
        assert_eq!(messages(&result), vec!["expected '}' after class body"]);
        assert_eq!(fields_of(&result).len(), 2);
        assert_eq!(statement_kinds(&result), vec!["class"]);
    }

    #[test]
    fn test_each_class_keeps_its_own_fields() {
        let source = "class A {\n  var _a: Num\n}\nclass B {\n  let _b: Str\n  var _c: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        let shown = |class: &crate::ast::ClassDecl| -> Vec<&str> {
            class
                .members
                .iter()
                .map(|member| text(source, &member.1))
                .collect()
        };
        assert_eq!(shown(decls[0]), vec!["var _a: Num"]);
        assert_eq!(shown(decls[1]), vec!["let _b: Str", "var _c: Num"]);
    }

    #[test]
    fn test_equal_field_names_share_a_symbol() {
        let source = "class A {\n  var _x: Num\n}\nclass B {\n  var _x: Num\n  let _x: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let names: Vec<SymbolId> = class_decls(&result)
            .iter()
            .flat_map(|class| class.members.iter().map(|m| field_of(m).name))
            .collect();
        assert_eq!(names.len(), 3);
        assert!(names.iter().all(|name| *name == names[0]));
    }

    #[test]
    fn test_a_class_header_is_unchanged_by_its_fields() {
        let mut interner = Interner::new();
        for (source, is_view, is_foreign, type_args, has_parent) in [
            ("view class A {\n  var _x: Num\n}", true, false, 0, false),
            ("foreign class A {\n  var _x: Num\n}", false, true, 0, false),
            ("class A<T> {\n  var _x: T\n}", false, false, 1, false),
            ("class A<K, V> {\n  var _x: K\n}", false, false, 2, false),
            ("class A is B {\n  var _x: Num\n}", false, false, 0, true),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(decls[0].is_view, is_view, "{source:?}");
            assert_eq!(decls[0].is_foreign, is_foreign, "{source:?}");
            assert_eq!(decls[0].type_args.len(), type_args, "{source:?}");
            assert_eq!(decls[0].parent.is_some(), has_parent, "{source:?}");
            assert_eq!(decls[0].members.len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_class_declares_volatile_fields_with_plain_names() {
        let source =
            "foreign class Uart {\n  volatile var data: U32\n  volatile var status: U32\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name, result.interner.intern("data"));
        assert_eq!(fields[1].name, result.interner.intern("status"));
        assert!(class_decls(&result)[0].is_foreign);
    }

    #[test]
    fn test_a_field_without_a_name_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  var\n}",
            "class A {\n  let\n}",
            "class A {\n  var 1: Num\n}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "expected field name", "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_field_without_a_name_does_not_stop_the_next_field() {
        let source = "class A {\n  var _x: Num\n  var\n  var _y: Num\n}";
        let mut result = parse(source);
        assert_eq!(messages(&result), vec!["expected field name"]);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name, result.interner.intern("_x"));
        assert_eq!(fields[1].name, result.interner.intern("_y"));
        assert_eq!(statement_kinds(&result), vec!["class"]);
    }

    #[test]
    fn test_a_missing_initializer_is_reported_and_the_field_is_kept() {
        let source = "class A {\n  var _x: Num =\n  var _y: Num\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected expression after '='"]);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 2);
        assert!(fields[0].init_span.is_none());
        assert_eq!(text(source, fields[0].type_span.as_ref().unwrap()), "Num");
        assert_eq!(text(source, &fields[1].span), "var _y: Num");
    }

    #[test]
    fn test_a_colon_without_a_type_is_reported() {
        let mut interner = Interner::new();
        for source in ["class A {\n  var _x:\n}", "class A {\n  var _x: = 1\n}"] {
            let result = parse_with(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            let fields = fields_of(&result);
            assert_eq!(fields.len(), 1, "{source:?}");
            assert!(fields[0].type_span.is_none(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_field_may_leave_out_its_type() {
        let source = "class A {\n  var _x\n  var _y = 1\n}";
        let result = parse(source);
        assert_clean(&result);
        let fields = fields_of(&result);
        assert_eq!(fields.len(), 2);
        assert!(fields.iter().all(|f| f.type_span.is_none()));
        assert!(fields[0].init_span.is_none());
        assert_eq!(text(source, fields[1].init_span.as_ref().unwrap()), "1");
    }

    #[test]
    fn test_a_stray_token_in_a_class_body_does_not_hang_the_parser() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  x\n}",
            "class A {\n  1\n}",
            "class A {\n  static x\n}",
            "class A {\n  volatile\n}",
            "class A {\n  static\n}",
            "class A {\n  #a\n  x\n}",
            "class A {\n  var _x: Num\n  x\n  var _y: Num\n}",
        ] {
            let result = parse_within(interner, source);
            module_texts(source, &result);
            assert!(!class_decls(&result).is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_class_with_fields_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "#a\nview class A<T> is B {\n  #b\n  static var __n: Num = 1\n  volatile let _x: ?Num\n  var _y: List<T>  var _z\n  var\n}\nclass C {\n  let _w: Num = 2;\n}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_within(interner, cut);
                module_texts(cut, &result);
                interner = result.interner;
            }
        }
    }

    // ---- Method members ----

    /// The method of a member that must be one.
    fn method_of(member: &Spanned<Member>) -> &Method {
        match &member.0 {
            Member::Method(method) => method,
            Member::Field { .. } => panic!("expected a method, found a field"),
        }
    }

    /// The methods of the first class of a parse, in source order.
    fn methods_of(result: &ParserResult) -> Vec<&Method> {
        members_of(result)
            .iter()
            .filter_map(|member| match &member.0 {
                Member::Method(method) => Some(method),
                Member::Field { .. } => None,
            })
            .collect()
    }

    /// The parameters a signature declares.
    fn params_of(signature: &MethodSig) -> &[Spanned<Parameter>] {
        match signature {
            MethodSig::Named { params, .. } | MethodSig::Construct { params, .. } => params,
            MethodSig::Setter { param, .. } => std::slice::from_ref(param),
            _ => &[],
        }
    }

    /// The name a signature declares.
    fn name_of(signature: &MethodSig) -> Option<SymbolId> {
        match signature {
            MethodSig::Named { name, .. }
            | MethodSig::Getter(name)
            | MethodSig::Setter { name, .. }
            | MethodSig::Construct { name, .. } => Some(*name),
            _ => None,
        }
    }

    /// The shape of a signature.
    fn shape_of(signature: &MethodSig) -> &'static str {
        match signature {
            MethodSig::Named { .. } => "named",
            MethodSig::Getter(_) => "getter",
            MethodSig::Setter { .. } => "setter",
            MethodSig::Construct { .. } => "construct",
            MethodSig::Subscript(_) => "subscript",
            MethodSig::SubscriptSetter { .. } => "subscript setter",
            MethodSig::Operator { .. } => "operator",
            _ => "other",
        }
    }

    /// What each member of a class is: a field or the shape of its method.
    fn member_kinds(members: &[Spanned<Member>]) -> Vec<&'static str> {
        members
            .iter()
            .map(|member| match &member.0 {
                Member::Field { .. } => "field",
                Member::Method(method) => shape_of(&method.signature.0),
            })
            .collect()
    }

    /// The source text of each member.
    fn member_texts<'a>(source: &'a str, members: &[Spanned<Member>]) -> Vec<&'a str> {
        members
            .iter()
            .map(|member| text(source, &member.1))
            .collect()
    }

    /// Parses in a worker thread, so that a parser that panics or never
    /// returns fails the test with its own message.
    fn parse_caught(interner: Interner, source: &str) -> ParserResult {
        let (sender, receiver) = std::sync::mpsc::channel();
        let owned = source.to_string();
        std::thread::spawn(move || {
            let outcome = std::panic::catch_unwind(move || parse_with(interner, &owned));
            let _ = sender.send(outcome.map_err(|_| ()));
        });
        match receiver.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Ok(result)) => result,
            Ok(Err(())) => panic!("the parser panicked on {source:?}"),
            Err(_) => panic!("the parser did not finish on {source:?}"),
        }
    }

    #[test]
    fn test_a_class_reads_a_method_with_no_parameters() {
        let source = "class A {\n  f() {}\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let f = result.interner.intern("f");
        let members = members_of(&result);
        assert_eq!(members.len(), 1);
        let method = method_of(&members[0]);
        assert_eq!(
            method.signature.0,
            MethodSig::Named {
                name: f,
                params: vec![]
            }
        );
        assert_eq!(text(source, &method.signature.1), "f()");
        assert_eq!(text(source, &members[0].1), "f() {}");
        assert!(method.body.is_empty());
        assert!(method.ret.is_none());
        assert!(method.type_args.is_empty());
        assert!(method.attributes.is_empty());
        assert!(!method.is_static && !method.is_foreign && !method.mutable && !method.take);
    }

    #[test]
    fn test_a_method_reads_its_parameters() {
        let source = "class A {\n  f(a: Num, b: Str) {}\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let a = result.interner.intern("a");
        let b = result.interner.intern("b");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let method = methods[0];
        let params = params_of(&method.signature.0);
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].0.name.0, a);
        assert_eq!(params[1].0.name.0, b);
        assert_eq!(text(source, &params[0].1), "a: Num");
        assert_eq!(text(source, &params[1].1), "b: Str");
        let first = params[0].0.param_type.as_ref().unwrap();
        let second = params[1].0.param_type.as_ref().unwrap();
        assert_eq!(text(source, &first.1), "Num");
        assert_eq!(text(source, &second.1), "Str");
        assert_eq!(text(source, &method.signature.1), "f(a: Num, b: Str)");
    }

    #[test]
    fn test_a_method_parameter_without_a_type_is_a_warning() {
        let source = "class A {\n  f(a, b: Num) {}\n}";
        let result = parse(source);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let diagnostic = &result.diagnostics[0];
        assert!(matches!(diagnostic.severity, Severity::Warning));
        assert_eq!(diagnostic.message, "parameter does not define a type");
        assert_eq!(text(source, &diagnostic.labels[0].span), "a");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let params = params_of(&methods[0].signature.0);
        assert_eq!(params.len(), 2);
        assert!(params[0].0.param_type.is_none());
        assert!(params[1].0.param_type.is_some());
    }

    #[test]
    fn test_a_method_header_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for (method, count) in [
            ("f(\n    a: Num,\n    b: Num\n  ) {}", 2),
            ("f(a: Num,\n    b: Num) {}", 2),
            ("f (a: Num) {}", 1),
            ("f()\n  {}", 0),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            assert_eq!(text(&source, &members[0].1), method);
            let params = params_of(&method_of(&members[0]).signature.0);
            assert_eq!(params.len(), count, "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_method_reads_its_type_arguments() {
        let mut interner = Interner::new();
        for (method, args) in [
            ("f<T>(a: T) {}", vec!["T"]),
            ("f<A, B>() {}", vec!["A", "B"]),
            ("f<T: Num>(a: T) {}", vec!["T: Num"]),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let methods = methods_of(&result);
            assert_eq!(methods.len(), 1, "{method:?}");
            let texts: Vec<_> = methods[0]
                .type_args
                .iter()
                .map(|arg| text(&source, &arg.1))
                .collect();
            assert_eq!(texts, args, "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_method_reads_the_statements_of_its_body() {
        let mut interner = Interner::new();
        for (method, count) in [
            ("f() {}", 0),
            ("f() {\n\n  }", 0),
            ("f() { var x = 1 }", 1),
            ("f(a: Num) { a }", 1),
            ("f() {\n    var x = 1\n    var y = 2\n  }", 2),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            assert_eq!(text(&source, &members[0].1), method);
            assert_eq!(method_of(&members[0]).body.len(), count, "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_class_inside_a_method_body_is_reported() {
        let source = "class A {\n  f() { class B {} }\n}";
        let result = parse(source);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let diagnostic = &result.diagnostics[0];
        assert!(
            diagnostic
                .message
                .ends_with("is not allowed in bare func body"),
            "{}",
            diagnostic.message
        );
        assert_eq!(text(source, &diagnostic.labels[0].span), "class B {}");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].body.len(), 1);
    }

    #[test]
    fn test_a_getter_is_read() {
        let source = "class A {\n  name { 1 }\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let name = result.interner.intern("name");
        let members = members_of(&result);
        assert_eq!(members.len(), 1);
        let method = method_of(&members[0]);
        assert_eq!(method.signature.0, MethodSig::Getter(name));
        assert_eq!(text(source, &method.signature.1), "name");
        assert_eq!(text(source, &members[0].1), "name { 1 }");
        assert_eq!(method.body.len(), 1);
    }

    #[test]
    fn test_a_setter_is_read() {
        let mut interner = Interner::new();
        for (method, header) in [
            ("name=(v: Str) {}", "name=(v: Str)"),
            ("name = (v: Str) {}", "name = (v: Str)"),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let mut result = parse_with(interner, &source);
            assert_clean(&result);
            let name = result.interner.intern("name");
            let v = result.interner.intern("v");
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            let signature = &method_of(&members[0]).signature;
            assert_eq!(shape_of(&signature.0), "setter", "{method:?}");
            assert_eq!(name_of(&signature.0), Some(name), "{method:?}");
            let params = params_of(&signature.0);
            assert_eq!(params[0].0.name.0, v, "{method:?}");
            assert_eq!(
                text(&source, &params[0].0.param_type.as_ref().unwrap().1),
                "Str"
            );
            assert_eq!(text(&source, &signature.1), header);
            assert_eq!(text(&source, &members[0].1), method);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_setter_with_extra_parameters_reports_each_extra_one() {
        let source = "class A {\n  name=(a: Num, b: Num, c: Num) {}\n}";
        let mut result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["unexpected 'b'", "unexpected 'c'"],
            "{:?}",
            result.diagnostics
        );
        let labels: Vec<_> = result
            .diagnostics
            .iter()
            .map(|diagnostic| text(source, &diagnostic.labels[0].span))
            .collect();
        assert_eq!(labels, vec!["b: Num", "c: Num"]);
        let a = result.interner.intern("a");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let params = params_of(&methods[0].signature.0);
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].0.name.0, a);
    }

    #[test]
    fn test_mut_and_take_are_read_before_the_method_name() {
        let mut interner = Interner::new();
        for (method, mutable, take) in [
            ("mut f() {}", true, false),
            ("take f() {}", false, true),
            ("mut name { 1 }", true, false),
            ("take name { 1 }", false, true),
            ("mut name=(v: Num) {}", true, false),
            ("mut\n  f() {}", true, false),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            assert_eq!(text(&source, &members[0].1), method);
            let method_flags = method_of(&members[0]);
            assert_eq!(method_flags.mutable, mutable, "{method:?}");
            assert_eq!(method_flags.take, take, "{method:?}");
            assert!(
                !method_flags.is_static && !method_flags.is_foreign,
                "{method:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_method_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (method, modifiers) in [
            ("mut take f() {}", "mut take"),
            ("take mut f() {}", "take mut"),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_eq!(result.diagnostics.len(), 1, "{method:?}");
            assert_eq!(
                text(&source, &result.diagnostics[0].labels[0].span),
                modifiers
            );
            assert_eq!(methods_of(&result).len(), 1, "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_repeated_mut_or_take_is_reported_once() {
        let mut interner = Interner::new();
        for (method, message, modifiers) in [
            ("mut mut f() {}", "unexpected 'mut'", "mut mut"),
            ("take take f() {}", "unexpected 'take'", "take take"),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_eq!(messages(&result), vec![message], "{method:?}");
            assert_eq!(
                text(&source, &result.diagnostics[0].labels[0].span),
                modifiers
            );
            assert_eq!(methods_of(&result).len(), 1, "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_methods_are_read_in_source_order() {
        let source = "class A {\n  f() {}\n  g { 1 }\n  h=(v: Num) {}\n  k(a: Num) {}\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let names: Vec<_> = ["f", "g", "h", "k"]
            .iter()
            .map(|name| result.interner.intern(name))
            .collect();
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            vec!["named", "getter", "setter", "named"]
        );
        let read: Vec<_> = members
            .iter()
            .map(|member| name_of(&method_of(member).signature.0).unwrap())
            .collect();
        assert_eq!(read, names);
        assert_eq!(
            member_texts(source, members),
            vec!["f() {}", "g { 1 }", "h=(v: Num) {}", "k(a: Num) {}"]
        );
    }

    #[test]
    fn test_method_names_may_start_with_underscores() {
        let source = "class A {\n  _f() {}\n  __g() {}\n  _h { 1 }\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let names: Vec<_> = ["_f", "__g", "_h"]
            .iter()
            .map(|name| result.interner.intern(name))
            .collect();
        let read: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| name_of(&method.signature.0).unwrap())
            .collect();
        assert_eq!(read, names);
    }

    #[test]
    fn test_members_with_the_same_name_are_all_kept() {
        let source = "class A {\n  name=(v: Num) {}\n  name { 1 }\n  f() {}\n  f() {}\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let name = result.interner.intern("name");
        let f = result.interner.intern("f");
        let methods = methods_of(&result);
        let shapes: Vec<_> = methods
            .iter()
            .map(|method| shape_of(&method.signature.0))
            .collect();
        assert_eq!(shapes, vec!["setter", "getter", "named", "named"]);
        let read: Vec<_> = methods
            .iter()
            .map(|method| name_of(&method.signature.0).unwrap())
            .collect();
        assert_eq!(read, vec![name, name, f, f]);
    }

    #[test]
    fn test_fields_and_methods_keep_their_order() {
        let source = "class A {\n  var _x: Num\n  f() {}\n  var _y: Num\n  g { 1 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            vec!["field", "named", "field", "getter"]
        );
        assert_eq!(
            member_texts(source, members),
            vec!["var _x: Num", "f() {}", "var _y: Num", "g { 1 }"]
        );
    }

    #[test]
    fn test_method_spans_end_at_the_closing_brace() {
        let source = "class A {\n  f() {}\n\n  // c\n  g() {}\n}";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            member_texts(source, members_of(&result)),
            vec!["f() {}", "g() {}"]
        );
    }

    #[test]
    fn test_each_class_keeps_its_own_methods() {
        let source = "class A {\n  f() {}\n}\nclass B {\n  g() {}\n}";
        let mut result = parse(source);
        assert_clean(&result);
        let f = result.interner.intern("f");
        let g = result.interner.intern("g");
        let classes = class_decls(&result);
        assert_eq!(classes.len(), 2);
        let read: Vec<_> = classes
            .iter()
            .map(|class| {
                assert_eq!(class.members.len(), 1);
                name_of(&method_of(&class.members[0]).signature.0).unwrap()
            })
            .collect();
        assert_eq!(read, vec![f, g]);
    }

    #[test]
    fn test_a_class_header_does_not_change_how_its_methods_are_read() {
        let mut interner = Interner::new();
        for header in [
            "class A is B",
            "class A<T>",
            "view class A",
            "class A<T> is B<T>",
        ] {
            let source = format!("{header} {{\n  f() {{}}\n  g {{ 1 }}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            assert_eq!(
                member_texts(&source, members_of(&result)),
                vec!["f() {}", "g { 1 }"],
                "{header:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_constructor_is_read() {
        let source = "class A {\n  construct new(x: Num, y: Num) {}\n  f() {}\n}";
        let mut result = parse(source);
        let new = result.interner.intern("new");
        let x = result.interner.intern("x");
        let y = result.interner.intern("y");
        let f = result.interner.intern("f");
        let members = members_of(&result);
        assert_eq!(member_kinds(members), vec!["construct", "named"]);
        let constructor = method_of(&members[0]);
        assert_eq!(name_of(&constructor.signature.0), Some(new));
        let params: Vec<_> = params_of(&constructor.signature.0)
            .iter()
            .map(|param| param.0.name.0)
            .collect();
        assert_eq!(params, vec![x, y]);
        assert_eq!(
            text(source, &constructor.signature.1),
            "construct new(x: Num, y: Num)"
        );
        assert_eq!(
            text(source, &members[0].1),
            "construct new(x: Num, y: Num) {}"
        );
        assert!(!constructor.is_static && !constructor.is_foreign);
        assert_eq!(name_of(&method_of(&members[1]).signature.0), Some(f));
    }

    #[test]
    fn test_an_unclosed_method_body_is_reported_and_the_method_kept() {
        let source = "class A {\n  f() {";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["expected '}'", "expected '}' after class body"]
        );
        assert_eq!(member_texts(source, members_of(&result)), vec!["f() {"]);
    }

    #[test]
    fn test_an_unclosed_parameter_list_is_reported_and_the_method_kept() {
        let source = "class A {\n  f(a: Num {}\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected ')'"]);
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "{");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(params_of(&methods[0].signature.0).len(), 1);
    }

    #[test]
    fn test_a_modifier_with_no_method_name_is_reported() {
        let mut interner = Interner::new();
        for member in ["mut {}", "take {}"] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_with(interner, &source);
            assert_eq!(
                messages(&result)[0],
                "expected member name, operator or subscript",
                "{member:?}"
            );
            assert_eq!(class_decls(&result).len(), 1, "{member:?}");
            assert!(members_of(&result).is_empty(), "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_method_with_a_body_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  foreign f() {}\n}",
            "foreign class A {\n  f() {}\n}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "unexpected '{'", "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    // The tests below pin behavior the method parser is meant to have and
    // does not have yet.

    #[test]
    fn test_a_static_method_is_read() {
        let mut interner = Interner::new();
        for method in [
            "static f() {}",
            "static name { 1 }",
            "static name=(v: Num) {}",
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            assert!(method_of(&members[0]).is_static, "{method:?}");
            assert_eq!(text(&source, &members[0].1), method);
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_before_a_method_belong_to_it() {
        let mut interner = Interner::new();
        for (method, count, tail) in [
            ("#a\n  f() {}", 1, "f() {}"),
            ("#a\n  #b\n  f() {}", 2, "f() {}"),
            ("#a\n  name { 1 }", 1, "name { 1 }"),
            ("#a\n  mut f() {}", 1, "mut f() {}"),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            assert_eq!(method_of(&members[0]).attributes.len(), count, "{method:?}");
            assert!(text(&source, &members[0].1).ends_with(tail), "{method:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_do_not_move_between_methods() {
        let source = "class A {\n  f() {}\n  #a\n  g() {}\n  h() {}\n}";
        let result = parse(source);
        assert_clean(&result);
        let counts: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| method.attributes.len())
            .collect();
        assert_eq!(counts, vec![0, 1, 0]);
    }

    #[test]
    fn test_a_method_reads_its_return_type() {
        let mut interner = Interner::new();
        for (method, shape, ret) in [
            ("f(a: Num): Num { a }", "named", "Num"),
            ("f(): List<Num> {}", "named", "List<Num>"),
            ("f(): ?Num {}", "named", "?Num"),
            ("name: Num { 1 }", "getter", "Num"),
        ] {
            let source = format!("class A {{\n  {method}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{method:?}");
            let read = method_of(&members[0]);
            assert_eq!(shape_of(&read.signature.0), shape, "{method:?}");
            assert_eq!(
                text(&source, &read.ret.as_ref().unwrap().1),
                ret,
                "{method:?}"
            );
            assert_eq!(text(&source, &members[0].1), method);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_method_has_no_body() {
        let mut interner = Interner::new();
        for (source, method) in [
            ("class A {\n  foreign f()\n}", "foreign f()"),
            (
                "class A {\n  foreign read(n: USize): USize\n}",
                "foreign read(n: USize): USize",
            ),
            ("foreign class A {\n  f()\n}", "f()"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{source:?}");
            assert!(method_of(&members[0]).is_foreign, "{source:?}");
            assert_eq!(text(source, &members[0].1), method, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_constructor_is_not_reported_as_having_a_modifier() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  construct new() {}\n}",
            "class A {\n  construct new(x: Num) {}\n}",
            "class A {\n  construct fromPolar(r: Num, t: Num) {}\n}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            assert_eq!(members_of(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_setter_without_a_parameter_is_reported() {
        let mut interner = Interner::new();
        for source in ["class A {\n  name=() {}\n}", "class A {\n  name=()\n}"] {
            let result = parse_caught(interner, source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_methods_may_share_a_line() {
        let source = "class A {\n  f() {} g() {}\n}";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            member_texts(source, members_of(&result)),
            vec!["f() {}", "g() {}"]
        );
    }

    #[test]
    fn test_a_method_without_a_body_is_reported_without_losing_what_follows() {
        let mut interner = Interner::new();
        let source = "class A {\n  f()\n}";
        let result = parse_caught(interner, source);
        assert!(!result.diagnostics.is_empty());
        assert!(
            !messages(&result).contains(&"expected '}' after class body"),
            "{:?}",
            messages(&result)
        );
        interner = result.interner;

        let source = "class A {\n  f()\n  g() {}\n}";
        let mut result = parse_caught(interner, source);
        assert!(!result.diagnostics.is_empty());
        let g = result.interner.intern("g");
        let kept: Vec<_> = methods_of(&result)
            .iter()
            .filter_map(|method| name_of(&method.signature.0))
            .collect();
        assert!(kept.contains(&g), "{kept:?}");
    }

    #[test]
    fn test_every_cut_of_a_class_with_methods_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "#a\nview class A<T> is B {\n  var _x: Num\n  f(a: Num): Num { a }\n  static g<U>(b: U) {}\n  mut name=(v: Str) {}\n  take name { 1 }\n  construct new() {}\n  foreign h()\n}\nclass C {\n  k() {}\n}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_caught(interner, cut);
                module_texts(cut, &result);
                for class in class_decls(&result) {
                    for member in &class.members {
                        text(cut, &member.1);
                        if let Member::Method(method) = &member.0 {
                            text(cut, &method.signature.1);
                        }
                    }
                }
                interner = result.interner;
            }
        }
    }

    // ---- mut and take on getters and setters ----

    /// Reads `member` as the only member of a class. The class must read
    /// without a diagnostic, and the member must have the given shape and
    /// flags and span all of `member`.
    fn read_accessor(
        interner: Interner,
        member: &str,
        shape: &str,
        mutable: bool,
        take: bool,
    ) -> (String, ParserResult) {
        let source = format!("class A {{\n  {member}\n}}");
        let result = parse_with(interner, &source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(members.len(), 1, "{member:?}");
        let method = method_of(&members[0]);
        assert_eq!(shape_of(&method.signature.0), shape, "{member:?}");
        assert_eq!(method.mutable, mutable, "{member:?}");
        assert_eq!(method.take, take, "{member:?}");
        assert!(!method.is_static && !method.is_foreign, "{member:?}");
        assert_eq!(text(&source, &members[0].1), member);
        (source, result)
    }

    /// Reads a class holding `member`, which carries two modifiers that
    /// conflict or repeat. The parser must report them once, with a label over
    /// both, and keep the method.
    fn read_conflicting_modifiers(
        interner: Interner,
        member: &str,
        shape: &str,
        message: &str,
        label: &str,
    ) -> ParserResult {
        let source = format!("class A {{\n  {member}\n}}");
        let result = parse_with(interner, &source);
        assert_eq!(messages(&result), vec![message], "{member:?}");
        assert_eq!(
            text(&source, &result.diagnostics[0].labels[0].span),
            label,
            "{member:?}"
        );
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1, "{member:?}");
        assert_eq!(shape_of(&methods[0].signature.0), shape, "{member:?}");
        result
    }

    /// A setter with a second and third parameter: each extra one is reported
    /// and only the first is kept.
    fn read_setter_with_extra_parameters(modifier: &str, mutable: bool, take: bool) {
        let source = format!("class A {{\n  {modifier} name=(a: Num, b: Num, c: Num) {{}}\n}}");
        let mut result = parse(&source);
        assert_eq!(
            messages(&result),
            vec!["unexpected 'b'", "unexpected 'c'"],
            "{modifier:?}: {:?}",
            result.diagnostics
        );
        let labels: Vec<_> = result
            .diagnostics
            .iter()
            .map(|diagnostic| text(&source, &diagnostic.labels[0].span))
            .collect();
        assert_eq!(labels, vec!["b: Num", "c: Num"], "{modifier:?}");
        let a = result.interner.intern("a");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1, "{modifier:?}");
        assert_eq!(methods[0].mutable, mutable, "{modifier:?}");
        assert_eq!(methods[0].take, take, "{modifier:?}");
        let params = params_of(&methods[0].signature.0);
        assert_eq!(params.len(), 1, "{modifier:?}");
        assert_eq!(params[0].0.name.0, a, "{modifier:?}");
    }

    #[test]
    fn test_a_mut_getter_is_read() {
        let mut interner = Interner::new();
        for member in ["mut name { 1 }", "mut name {\n    1\n  }"] {
            let (source, mut result) = read_accessor(interner, member, "getter", true, false);
            let name = result.interner.intern("name");
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(method.signature.0, MethodSig::Getter(name), "{member:?}");
            assert_eq!(text(&source, &method.signature.1), "name", "{member:?}");
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_getter_is_read() {
        let mut interner = Interner::new();
        for member in ["take name { 1 }", "take name {\n    1\n  }"] {
            let (source, mut result) = read_accessor(interner, member, "getter", false, true);
            let name = result.interner.intern("name");
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(method.signature.0, MethodSig::Getter(name), "{member:?}");
            assert_eq!(text(&source, &method.signature.1), "name", "{member:?}");
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_mut_setter_is_read() {
        let mut interner = Interner::new();
        for (member, header, body) in [
            ("mut name=(v: Num) {}", "name=(v: Num)", 0),
            ("mut name = (v: Num) {}", "name = (v: Num)", 0),
            ("mut name=(v: Num) {\n    v\n  }", "name=(v: Num)", 1),
        ] {
            let (source, mut result) = read_accessor(interner, member, "setter", true, false);
            let name = result.interner.intern("name");
            let v = result.interner.intern("v");
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(name_of(&method.signature.0), Some(name), "{member:?}");
            let params = params_of(&method.signature.0);
            assert_eq!(params.len(), 1, "{member:?}");
            assert_eq!(params[0].0.name.0, v, "{member:?}");
            assert_eq!(
                text(&source, &params[0].0.param_type.as_ref().unwrap().1),
                "Num",
                "{member:?}"
            );
            assert!(
                text(&source, &method.signature.1).ends_with(header),
                "{member:?}"
            );
            assert_eq!(method.body.len(), body, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_setter_is_read() {
        let mut interner = Interner::new();
        for (member, header, body) in [
            ("take name=(v: Num) {}", "name=(v: Num)", 0),
            ("take name = (v: Num) {}", "name = (v: Num)", 0),
            ("take name=(v: Num) {\n    v\n  }", "name=(v: Num)", 1),
        ] {
            let (source, mut result) = read_accessor(interner, member, "setter", false, true);
            let name = result.interner.intern("name");
            let v = result.interner.intern("v");
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(name_of(&method.signature.0), Some(name), "{member:?}");
            let params = params_of(&method.signature.0);
            assert_eq!(params.len(), 1, "{member:?}");
            assert_eq!(params[0].0.name.0, v, "{member:?}");
            assert_eq!(
                text(&source, &params[0].0.param_type.as_ref().unwrap().1),
                "Num",
                "{member:?}"
            );
            assert!(
                text(&source, &method.signature.1).ends_with(header),
                "{member:?}"
            );
            assert_eq!(method.body.len(), body, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_mut_modifier_on_the_line_before_a_getter_is_read() {
        read_accessor(Interner::new(), "mut\n  name { 1 }", "getter", true, false);
    }

    #[test]
    fn test_a_take_modifier_on_the_line_before_a_getter_is_read() {
        read_accessor(Interner::new(), "take\n  name { 1 }", "getter", false, true);
    }

    #[test]
    fn test_a_mut_modifier_on_the_line_before_a_setter_is_read() {
        read_accessor(
            Interner::new(),
            "mut\n  name=(v: Num) {}",
            "setter",
            true,
            false,
        );
    }

    #[test]
    fn test_a_take_modifier_on_the_line_before_a_setter_is_read() {
        read_accessor(
            Interner::new(),
            "take\n  name=(v: Num) {}",
            "setter",
            false,
            true,
        );
    }

    #[test]
    fn test_a_getter_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (member, message, label) in [
            ("mut take name { 1 }", "unexpected 'mut'", "mut take"),
            ("take mut name { 1 }", "unexpected 'take'", "take mut"),
        ] {
            interner =
                read_conflicting_modifiers(interner, member, "getter", message, label).interner;
        }
    }

    #[test]
    fn test_a_setter_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (member, message, label) in [
            ("mut take name=(v: Num) {}", "unexpected 'mut'", "mut take"),
            ("take mut name=(v: Num) {}", "unexpected 'take'", "take mut"),
        ] {
            interner =
                read_conflicting_modifiers(interner, member, "setter", message, label).interner;
        }
    }

    #[test]
    fn test_a_repeated_mut_on_a_getter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "mut mut name { 1 }",
            "getter",
            "unexpected 'mut'",
            "mut mut",
        );
        let method = methods_of(&result)[0];
        assert!(method.mutable && !method.take);
    }

    #[test]
    fn test_a_repeated_take_on_a_getter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "take take name { 1 }",
            "getter",
            "unexpected 'take'",
            "take take",
        );
        let method = methods_of(&result)[0];
        assert!(method.take && !method.mutable);
    }

    #[test]
    fn test_a_repeated_mut_on_a_setter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "mut mut name=(v: Num) {}",
            "setter",
            "unexpected 'mut'",
            "mut mut",
        );
        let method = methods_of(&result)[0];
        assert!(method.mutable && !method.take);
    }

    #[test]
    fn test_a_repeated_take_on_a_setter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "take take name=(v: Num) {}",
            "setter",
            "unexpected 'take'",
            "take take",
        );
        let method = methods_of(&result)[0];
        assert!(method.take && !method.mutable);
    }

    #[test]
    fn test_a_mut_setter_with_extra_parameters_reports_each_extra_one() {
        read_setter_with_extra_parameters("mut", true, false);
    }

    #[test]
    fn test_a_take_setter_with_extra_parameters_reports_each_extra_one() {
        read_setter_with_extra_parameters("take", false, true);
    }

    #[test]
    fn test_a_getter_and_a_setter_with_the_same_name_keep_their_own_modifiers() {
        let mut interner = Interner::new();
        for (members, flags) in [
            (
                "mut name { 1 }\n  take name=(v: Num) {}",
                [(true, false), (false, true)],
            ),
            (
                "take name { 1 }\n  mut name=(v: Num) {}",
                [(false, true), (true, false)],
            ),
        ] {
            let source = format!("class A {{\n  {members}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let read = members_of(&result);
            assert_eq!(member_kinds(read), ["getter", "setter"], "{members:?}");
            let texts = member_texts(&source, read);
            let expected: Vec<_> = members.split("\n  ").collect();
            assert_eq!(texts, expected, "{members:?}");
            let read_flags: Vec<_> = read
                .iter()
                .map(|member| {
                    let method = method_of(member);
                    (method.mutable, method.take)
                })
                .collect();
            assert_eq!(read_flags, flags, "{members:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_modifier_before_an_accessor_with_no_name_does_not_hang_the_parser() {
        let mut interner = Interner::new();
        for member in ["mut", "take", "take { 1 }", "mut =(v: Num) {}"] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_caught(interner, &source);
            assert_eq!(class_decls(&result).len(), 1, "{member:?}");
            assert!(!result.diagnostics.is_empty(), "{member:?}");
            interner = result.interner;
        }
    }

    // ---- Subscripts and subscript setters ----

    /// The index parameters of a subscript or a subscript setter.
    fn index_params_of(signature: &MethodSig) -> &[Spanned<Parameter>] {
        match signature {
            MethodSig::Subscript(params) | MethodSig::SubscriptSetter { params, .. } => params,
            _ => panic!("expected a subscript, found {signature:?}"),
        }
    }

    /// The value parameters of a subscript setter.
    fn value_params_of(signature: &MethodSig) -> &[Spanned<Parameter>] {
        match signature {
            MethodSig::SubscriptSetter { value_params, .. } => value_params,
            _ => panic!("expected a subscript setter, found {signature:?}"),
        }
    }

    /// The source text of each parameter.
    fn param_texts<'a>(source: &'a str, params: &[Spanned<Parameter>]) -> Vec<&'a str> {
        params.iter().map(|param| text(source, &param.1)).collect()
    }

    #[test]
    fn test_a_subscript_is_read() {
        let (source, mut result) = read_accessor(
            Interner::new(),
            "[i: Num]: T { 1 }",
            "subscript",
            false,
            false,
        );
        let i = result.interner.intern("i");
        let method = method_of(&members_of(&result)[0]);
        let params = index_params_of(&method.signature.0);
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].0.name.0, i);
        let hint = params[0].0.param_type.as_ref().unwrap();
        assert_eq!(text(&source, &hint.1), "Num");
        assert_eq!(text(&source, &method.signature.1), "[i: Num]");
        assert_eq!(text(&source, &method.ret.as_ref().unwrap().1), "T");
        assert_eq!(method.body.len(), 1);
    }

    #[test]
    fn test_a_subscript_reads_every_index_parameter() {
        let mut interner = Interner::new();
        for (member, header, expected) in [
            ("[i: Num]: T { 1 }", "[i: Num]", vec!["i: Num"]),
            (
                "[i: Num, j: Str]: T { 1 }",
                "[i: Num, j: Str]",
                vec!["i: Num", "j: Str"],
            ),
            (
                "[i: Num, j: Str, k: Bool]: T { 1 }",
                "[i: Num, j: Str, k: Bool]",
                vec!["i: Num", "j: Str", "k: Bool"],
            ),
        ] {
            let (source, result) = read_accessor(interner, member, "subscript", false, false);
            let method = method_of(&members_of(&result)[0]);
            let params = index_params_of(&method.signature.0);
            assert_eq!(param_texts(&source, params), expected, "{member:?}");
            assert_eq!(text(&source, &method.signature.1), header, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_reads_its_return_type() {
        let mut interner = Interner::new();
        for (member, ret) in [
            ("[i: Num]: T { 1 }", "T"),
            ("[i: Num]: List<T> { 1 }", "List<T>"),
            ("[i: Num]: ?T { 1 }", "?T"),
            ("[i: Num]:\n  T { 1 }", "T"),
        ] {
            let (source, result) = read_accessor(interner, member, "subscript", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(
                text(&source, &method.ret.as_ref().unwrap().1),
                ret,
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_without_a_return_type_has_none() {
        let (_, result) =
            read_accessor(Interner::new(), "[i: Num] { 1 }", "subscript", false, false);
        assert!(method_of(&members_of(&result)[0]).ret.is_none());
    }

    #[test]
    fn test_a_subscript_reads_the_statements_of_its_body() {
        let mut interner = Interner::new();
        for (member, count) in [
            ("[i: Num]: T {}", 0),
            ("[i: Num]: T { 1 }", 1),
            ("[i: Num]: T {\n    a\n    b\n  }", 2),
        ] {
            let (_, result) = read_accessor(interner, member, "subscript", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(method.body.len(), count, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_header_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for member in [
            "[\n    i: Num\n  ]: T { 1 }",
            "[i: Num,\n    j: Num]: T { 1 }",
            "[i: Num]:\n  T { 1 }",
            "[i: Num]\n  { 1 }",
        ] {
            let (_, result) = read_accessor(interner, member, "subscript", false, false);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_signature_ends_at_its_last_token() {
        let mut interner = Interner::new();
        for member in ["[i: Num]\n  { 1 }", "[i: Num]\n\n  { 1 }"] {
            let (source, result) = read_accessor(interner, member, "subscript", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(text(&source, &method.signature.1), "[i: Num]", "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_parameter_without_a_type_is_a_warning() {
        let source = "class A {\n  [i, j: Num]: T { 1 }\n}";
        let result = parse(source);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let diagnostic = &result.diagnostics[0];
        assert!(matches!(diagnostic.severity, Severity::Warning));
        assert_eq!(diagnostic.message, "parameter does not define a type");
        assert_eq!(text(source, &diagnostic.labels[0].span), "i");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let params = index_params_of(&methods[0].signature.0);
        assert_eq!(params.len(), 2);
        assert!(params[0].0.param_type.is_none());
        assert!(params[1].0.param_type.is_some());
    }

    #[test]
    fn test_a_subscript_may_pin_its_result_to_its_parameters() {
        let mut interner = Interner::new();
        for member in [
            "[i: &Num]: &T from(i) { 1 }",
            "[i: &Num, j: &Num]: &T from(i, j) { 1 }",
        ] {
            let (_, result) = read_accessor(interner, member, "subscript", false, false);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_pin_must_name_a_parameter() {
        let source = "class A {\n  [i: &Num]: &T from(zz) { 1 }\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["unknown parameter"]);
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "zz");
        assert_eq!(methods_of(&result).len(), 1);
    }

    #[test]
    fn test_a_mut_subscript_is_read() {
        let mut interner = Interner::new();
        for member in ["mut [i: Num]: T { 1 }", "mut [i: Num]: T {\n    1\n  }"] {
            let (source, result) = read_accessor(interner, member, "subscript", true, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(index_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert!(
                text(&source, &method.signature.1).ends_with("[i: Num]"),
                "{member:?}"
            );
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_subscript_is_read() {
        let mut interner = Interner::new();
        for member in ["take [i: Num]: T { 1 }", "take [i: Num]: T {\n    1\n  }"] {
            let (source, result) = read_accessor(interner, member, "subscript", false, true);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(index_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert!(
                text(&source, &method.signature.1).ends_with("[i: Num]"),
                "{member:?}"
            );
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_mut_modifier_on_the_line_before_a_subscript_is_read() {
        read_accessor(
            Interner::new(),
            "mut\n  [i: Num]: T { 1 }",
            "subscript",
            true,
            false,
        );
    }

    #[test]
    fn test_a_take_modifier_on_the_line_before_a_subscript_is_read() {
        read_accessor(
            Interner::new(),
            "take\n  [i: Num]: T { 1 }",
            "subscript",
            false,
            true,
        );
    }

    #[test]
    fn test_a_subscript_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (member, message, label) in [
            ("mut take [i: Num]: T { 1 }", "unexpected 'mut'", "mut take"),
            (
                "take mut [i: Num]: T { 1 }",
                "unexpected 'take'",
                "take mut",
            ),
        ] {
            interner =
                read_conflicting_modifiers(interner, member, "subscript", message, label).interner;
        }
    }

    #[test]
    fn test_a_repeated_mut_on_a_subscript_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "mut mut [i: Num]: T { 1 }",
            "subscript",
            "unexpected 'mut'",
            "mut mut",
        );
        let method = methods_of(&result)[0];
        assert!(method.mutable && !method.take);
    }

    #[test]
    fn test_a_repeated_take_on_a_subscript_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "take take [i: Num]: T { 1 }",
            "subscript",
            "unexpected 'take'",
            "take take",
        );
        let method = methods_of(&result)[0];
        assert!(method.take && !method.mutable);
    }

    #[test]
    fn test_attributes_before_a_subscript_belong_to_it() {
        let mut interner = Interner::new();
        for (member, count, tail) in [
            ("#a\n  [i: Num]: T { 1 }", 1, "[i: Num]: T { 1 }"),
            ("#a\n  #b\n  [i: Num]: T { 1 }", 2, "[i: Num]: T { 1 }"),
            ("#a\n  mut [i: Num]: T { 1 }", 1, "mut [i: Num]: T { 1 }"),
        ] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{member:?}");
            assert_eq!(method_of(&members[0]).attributes.len(), count, "{member:?}");
            assert!(text(&source, &members[0].1).ends_with(tail), "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_subscript_has_no_body() {
        let mut interner = Interner::new();
        for (source, member) in [
            ("class A {\n  foreign [i: Num]: T\n}", "foreign [i: Num]: T"),
            ("foreign class A {\n  [i: Num]: T\n}", "[i: Num]: T"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{source:?}");
            let method = method_of(&members[0]);
            assert_eq!(shape_of(&method.signature.0), "subscript", "{source:?}");
            assert!(method.is_foreign && method.body.is_empty(), "{source:?}");
            assert_eq!(text(source, &members[0].1), member, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_subscript_with_a_body_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  foreign [i: Num]: T { 1 }\n}",
            "foreign class A {\n  [i: Num]: T { 1 }\n}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "unexpected '{'", "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_without_a_body_is_reported_without_losing_what_follows() {
        let source = "class A {\n  [i: Num]: T\n}";
        let result = parse_caught(Interner::new(), source);
        assert!(!result.diagnostics.is_empty());
        assert!(
            !messages(&result).contains(&"expected '}' after class body"),
            "{:?}",
            messages(&result)
        );

        let source = "class A {\n  [i: Num]: T\n  f() {}\n}";
        let mut result = parse_caught(result.interner, source);
        assert!(!result.diagnostics.is_empty());
        let f = result.interner.intern("f");
        let kept: Vec<_> = methods_of(&result)
            .iter()
            .filter_map(|method| name_of(&method.signature.0))
            .collect();
        assert!(kept.contains(&f), "{kept:?}");
    }

    #[test]
    fn test_a_subscript_may_share_a_line_with_the_next_member() {
        let source = "class A {\n  [i: Num]: T { 1 } f() {}\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(member_kinds(members), ["subscript", "named"]);
        assert_eq!(
            member_texts(source, members),
            ["[i: Num]: T { 1 }", "f() {}"]
        );
    }

    #[test]
    fn test_subscripts_are_read_among_other_members_in_source_order() {
        let source = "class A {\n  f() {}\n  [i: Num]: T { 1 }\n  g { 2 }\n  var _x: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            ["named", "subscript", "getter", "field"]
        );
        assert_eq!(
            member_texts(source, members),
            ["f() {}", "[i: Num]: T { 1 }", "g { 2 }", "var _x: Num"]
        );
    }

    #[test]
    fn test_subscripts_with_different_arity_are_all_kept() {
        let source = "class A {\n  [i: Num]: T { 1 }\n  [i: Num, j: Num]: T { 2 }\n  [i: Num, j: Num, k: Num]: T { 3 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            ["subscript", "subscript", "subscript"]
        );
        let arity: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| index_params_of(&method.signature.0).len())
            .collect();
        assert_eq!(arity, [1, 2, 3]);
    }

    #[test]
    fn test_subscripts_with_the_same_index_are_all_kept() {
        let source = "class A {\n  [i: Num]: T { 1 }\n  [i: Num]: T { 2 }\n}";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            member_kinds(members_of(&result)),
            ["subscript", "subscript"]
        );
        assert_eq!(
            member_texts(source, members_of(&result)),
            ["[i: Num]: T { 1 }", "[i: Num]: T { 2 }"]
        );
    }

    #[test]
    fn test_an_unclosed_subscript_parameter_list_is_reported_and_the_subscript_kept() {
        let source = "class A {\n  [i: Num {}\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected ']'"]);
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "{");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(index_params_of(&methods[0].signature.0).len(), 1);
    }

    #[test]
    fn test_a_subscript_parameter_without_a_comma_before_it_is_reported() {
        let source = "class A {\n  [i: Num j: Num]: T { 1 }\n}";
        let result = parse(source);
        assert_eq!(messages(&result)[0], "expected ']'");
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "j");
    }

    #[test]
    fn test_an_unclosed_subscript_body_is_reported_and_the_subscript_kept() {
        let source = "class A {\n  [i: Num]: T {";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["expected '}'", "expected '}' after class body"]
        );
        assert_eq!(
            member_texts(source, members_of(&result)),
            vec!["[i: Num]: T {"]
        );
    }

    #[test]
    fn test_a_closing_bracket_with_no_opening_bracket_is_reported() {
        let source = "class A {\n  ]: T { 1 }\n}";
        let result = parse(source);
        assert_eq!(
            messages(&result)[0],
            "expected member name, operator or subscript"
        );
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "]");
    }

    #[test]
    fn test_a_subscript_cut_off_at_the_end_of_the_source_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  [",
            "class A {\n  [i",
            "class A {\n  [i:",
            "class A {\n  [i: Num",
            "class A {\n  [i: Num]",
            "class A {\n  [i: Num]:",
            "class A {\n  [i: Num]: T",
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            module_texts(source, &result);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_is_read() {
        let (source, mut result) = read_accessor(
            Interner::new(),
            "[i: Num]=(v: T) {}",
            "subscript setter",
            false,
            false,
        );
        let i = result.interner.intern("i");
        let v = result.interner.intern("v");
        let method = method_of(&members_of(&result)[0]);
        let index = index_params_of(&method.signature.0);
        assert_eq!(index.len(), 1);
        assert_eq!(index[0].0.name.0, i);
        assert_eq!(text(&source, &index[0].1), "i: Num");
        let value = value_params_of(&method.signature.0);
        assert_eq!(value.len(), 1);
        assert_eq!(value[0].0.name.0, v);
        assert_eq!(text(&source, &value[0].1), "v: T");
        assert_eq!(text(&source, &method.signature.1), "[i: Num]=(v: T)");
        assert!(method.ret.is_none());
        assert!(method.body.is_empty());
    }

    #[test]
    fn test_a_subscript_setter_reads_every_index_parameter() {
        let mut interner = Interner::new();
        for (member, header, expected) in [
            ("[i: Num]=(v: T) {}", "[i: Num]=(v: T)", vec!["i: Num"]),
            (
                "[i: Num, j: Str]=(v: T) {}",
                "[i: Num, j: Str]=(v: T)",
                vec!["i: Num", "j: Str"],
            ),
            (
                "[i: Num, j: Str, k: Bool]=(v: T) {}",
                "[i: Num, j: Str, k: Bool]=(v: T)",
                vec!["i: Num", "j: Str", "k: Bool"],
            ),
        ] {
            let (source, result) =
                read_accessor(interner, member, "subscript setter", false, false);
            let method = method_of(&members_of(&result)[0]);
            let index = index_params_of(&method.signature.0);
            assert_eq!(param_texts(&source, index), expected, "{member:?}");
            let value = value_params_of(&method.signature.0);
            assert_eq!(param_texts(&source, value), ["v: T"], "{member:?}");
            assert_eq!(text(&source, &method.signature.1), header, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_reads_the_statements_of_its_body() {
        let mut interner = Interner::new();
        for (member, count) in [
            ("[i: Num]=(v: T) {}", 0),
            ("[i: Num]=(v: T) { 1 }", 1),
            ("[i: Num]=(v: T) {\n    a\n    b\n  }", 2),
        ] {
            let (_, result) = read_accessor(interner, member, "subscript setter", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(method.body.len(), count, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_header_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for member in [
            "[i: Num] = (v: T) {}",
            "[i: Num]=\n  (v: T) {}",
            "[i: Num]\n  =(v: T) {}",
            "[i: Num]=(\n    v: T\n  ) {}",
            "[\n    i: Num\n  ]=(v: T) {}",
        ] {
            let (_, result) = read_accessor(interner, member, "subscript setter", false, false);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_signature_ends_at_its_last_token() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  [i: Num]=(v: T)\n  {}\n}",
            "class A {\n  [i: Num]=(v: T)\n\n  {}\n}",
            "foreign class A {\n  [i: Num]=(v: T)\n}",
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(
                text(source, &method.signature.1),
                "[i: Num]=(v: T)",
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_value_parameter_without_a_type_is_a_warning() {
        let source = "class A {\n  [i: Num]=(v) {}\n}";
        let result = parse(source);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let diagnostic = &result.diagnostics[0];
        assert!(matches!(diagnostic.severity, Severity::Warning));
        assert_eq!(diagnostic.message, "parameter does not define a type");
        assert_eq!(text(source, &diagnostic.labels[0].span), "v");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let value = value_params_of(&methods[0].signature.0);
        assert_eq!(value.len(), 1);
        assert!(value[0].0.param_type.is_none());
    }

    #[test]
    fn test_a_subscript_setter_without_a_value_parameter_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  [i: Num]=() {}\n}",
            "class A {\n  [i: Num]=()\n}",
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_with_a_return_type_is_reported() {
        let source = "class A {\n  [i: Num]=(v: T): T {}\n}";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["unexpected return type for subscript"]
        );
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(shape_of(&methods[0].signature.0), "subscript setter");
    }

    #[test]
    fn test_a_mut_subscript_setter_is_read() {
        let mut interner = Interner::new();
        for member in [
            "mut [i: Num]=(v: T) {}",
            "mut [i: Num] = (v: T) {}",
            "mut [i: Num]=(v: T) {\n    v\n  }",
        ] {
            let (source, result) = read_accessor(interner, member, "subscript setter", true, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(index_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert_eq!(value_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert!(text(&source, &method.signature.1).starts_with("mut [i: Num]"));
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_subscript_setter_is_read() {
        let mut interner = Interner::new();
        for member in [
            "take [i: Num]=(v: T) {}",
            "take [i: Num] = (v: T) {}",
            "take [i: Num]=(v: T) {\n    v\n  }",
        ] {
            let (source, result) = read_accessor(interner, member, "subscript setter", false, true);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(index_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert_eq!(value_params_of(&method.signature.0).len(), 1, "{member:?}");
            assert!(text(&source, &method.signature.1).starts_with("take [i: Num]"));
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_mut_modifier_on_the_line_before_a_subscript_setter_is_read() {
        read_accessor(
            Interner::new(),
            "mut\n  [i: Num]=(v: T) {}",
            "subscript setter",
            true,
            false,
        );
    }

    #[test]
    fn test_a_take_modifier_on_the_line_before_a_subscript_setter_is_read() {
        read_accessor(
            Interner::new(),
            "take\n  [i: Num]=(v: T) {}",
            "subscript setter",
            false,
            true,
        );
    }

    #[test]
    fn test_a_subscript_setter_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (member, message, label) in [
            (
                "mut take [i: Num]=(v: T) {}",
                "unexpected 'mut'",
                "mut take",
            ),
            (
                "take mut [i: Num]=(v: T) {}",
                "unexpected 'take'",
                "take mut",
            ),
        ] {
            interner =
                read_conflicting_modifiers(interner, member, "subscript setter", message, label)
                    .interner;
        }
    }

    #[test]
    fn test_a_repeated_mut_on_a_subscript_setter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "mut mut [i: Num]=(v: T) {}",
            "subscript setter",
            "unexpected 'mut'",
            "mut mut",
        );
        let method = methods_of(&result)[0];
        assert!(method.mutable && !method.take);
    }

    #[test]
    fn test_a_repeated_take_on_a_subscript_setter_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "take take [i: Num]=(v: T) {}",
            "subscript setter",
            "unexpected 'take'",
            "take take",
        );
        let method = methods_of(&result)[0];
        assert!(method.take && !method.mutable);
    }

    #[test]
    fn test_attributes_before_a_subscript_setter_belong_to_it() {
        let mut interner = Interner::new();
        for (member, count, tail) in [
            ("#a\n  [i: Num]=(v: T) {}", 1, "[i: Num]=(v: T) {}"),
            ("#a\n  #b\n  [i: Num]=(v: T) {}", 2, "[i: Num]=(v: T) {}"),
            ("#a\n  mut [i: Num]=(v: T) {}", 1, "mut [i: Num]=(v: T) {}"),
        ] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{member:?}");
            assert_eq!(method_of(&members[0]).attributes.len(), count, "{member:?}");
            assert!(text(&source, &members[0].1).ends_with(tail), "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_do_not_move_between_subscripts_and_their_setters() {
        let source =
            "class A {\n  [i: Num]: T { 1 }\n  #a\n  [i: Num]=(v: T) {}\n  [j: Num]: T { 2 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let counts: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| method.attributes.len())
            .collect();
        assert_eq!(counts, [0, 1, 0]);
    }

    #[test]
    fn test_a_foreign_subscript_setter_has_no_body() {
        let mut interner = Interner::new();
        for (source, member) in [
            (
                "class A {\n  foreign [i: Num]=(v: T)\n}",
                "foreign [i: Num]=(v: T)",
            ),
            ("foreign class A {\n  [i: Num]=(v: T)\n}", "[i: Num]=(v: T)"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{source:?}");
            let method = method_of(&members[0]);
            assert_eq!(
                shape_of(&method.signature.0),
                "subscript setter",
                "{source:?}"
            );
            assert!(method.is_foreign && method.body.is_empty(), "{source:?}");
            assert_eq!(text(source, &members[0].1), member, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_subscript_setter_with_a_body_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  foreign [i: Num]=(v: T) {}\n}",
            "foreign class A {\n  [i: Num]=(v: T) {}\n}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "unexpected '{'", "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_without_a_body_is_reported_without_losing_what_follows() {
        let source = "class A {\n  [i: Num]=(v: T)\n}";
        let result = parse_caught(Interner::new(), source);
        assert!(!result.diagnostics.is_empty());
        assert!(
            !messages(&result).contains(&"expected '}' after class body"),
            "{:?}",
            messages(&result)
        );

        let source = "class A {\n  [i: Num]=(v: T)\n  f() {}\n}";
        let mut result = parse_caught(result.interner, source);
        assert!(!result.diagnostics.is_empty());
        let f = result.interner.intern("f");
        let kept: Vec<_> = methods_of(&result)
            .iter()
            .filter_map(|method| name_of(&method.signature.0))
            .collect();
        assert!(kept.contains(&f), "{kept:?}");
    }

    #[test]
    fn test_a_subscript_setter_may_share_a_line_with_the_next_member() {
        let source = "class A {\n  [i: Num]=(v: T) {} f() {}\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(member_kinds(members), ["subscript setter", "named"]);
        assert_eq!(
            member_texts(source, members),
            ["[i: Num]=(v: T) {}", "f() {}"]
        );
    }

    #[test]
    fn test_subscript_setters_are_read_among_other_members_in_source_order() {
        let source = "class A {\n  f() {}\n  [i: Num]=(v: T) {}\n  g=(v: T) {}\n  var _x: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            ["named", "subscript setter", "setter", "field"]
        );
        assert_eq!(
            member_texts(source, members),
            ["f() {}", "[i: Num]=(v: T) {}", "g=(v: T) {}", "var _x: Num"]
        );
    }

    #[test]
    fn test_a_subscript_and_its_setter_are_both_kept_with_their_own_modifiers() {
        let mut interner = Interner::new();
        for (members, flags) in [
            (
                "mut [i: Num]: T { 1 }\n  take [i: Num]=(v: T) {}",
                [(true, false), (false, true)],
            ),
            (
                "take [i: Num]: T { 1 }\n  mut [i: Num]=(v: T) {}",
                [(false, true), (true, false)],
            ),
        ] {
            let source = format!("class A {{\n  {members}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let read = members_of(&result);
            assert_eq!(
                member_kinds(read),
                ["subscript", "subscript setter"],
                "{members:?}"
            );
            let expected: Vec<_> = members.split("\n  ").collect();
            assert_eq!(member_texts(&source, read), expected, "{members:?}");
            let read_flags: Vec<_> = read
                .iter()
                .map(|member| {
                    let method = method_of(member);
                    (method.mutable, method.take)
                })
                .collect();
            assert_eq!(read_flags, flags, "{members:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_each_class_keeps_its_own_subscripts_and_setters() {
        let source = "class A {\n  [i: Num]=(v: T) {}\n}\nclass B {\n  [j: Num]=(v: T) {}\n  [j: Num]: T { 1 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let classes = class_decls(&result);
        assert_eq!(classes.len(), 2);
        assert_eq!(member_kinds(&classes[0].members), ["subscript setter"]);
        assert_eq!(
            member_kinds(&classes[1].members),
            ["subscript setter", "subscript"]
        );
        assert_eq!(
            member_texts(source, &classes[1].members),
            ["[j: Num]=(v: T) {}", "[j: Num]: T { 1 }"]
        );
    }

    #[test]
    fn test_a_subscript_setter_without_an_open_parenthesis_is_reported() {
        let mut interner = Interner::new();
        for (source, label) in [
            ("class A {\n  [i: Num]=v: T) {}\n}", "v"),
            ("class A {\n  [i: Num]=[v: T] {}\n}", "["),
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(
                messages(&result)[0],
                "expected '(' for subscript setter",
                "{source:?}"
            );
            assert_eq!(
                text(source, &result.diagnostics[0].labels[0].span),
                label,
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_subscript_setter_without_a_close_parenthesis_is_reported_and_kept() {
        let source = "class A {\n  [i: Num]=(v: T {}\n}";
        let result = parse(source);
        assert_eq!(messages(&result)[0], "expected ')'");
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "{");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(shape_of(&methods[0].signature.0), "subscript setter");
        assert_eq!(value_params_of(&methods[0].signature.0).len(), 1);
    }

    #[test]
    fn test_a_subscript_setter_without_a_close_bracket_is_reported_and_kept() {
        let source = "class A {\n  [i: Num=(v: T) {}\n}";
        let result = parse(source);
        assert_eq!(messages(&result)[0], "expected ']'");
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "=");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(shape_of(&methods[0].signature.0), "subscript setter");
    }

    #[test]
    fn test_an_unclosed_subscript_setter_body_is_reported_and_the_setter_kept() {
        let source = "class A {\n  [i: Num]=(v: T) {";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["expected '}'", "expected '}' after class body"]
        );
        assert_eq!(
            member_texts(source, members_of(&result)),
            vec!["[i: Num]=(v: T) {"]
        );
    }

    #[test]
    fn test_a_subscript_setter_cut_off_at_the_end_of_the_source_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  [i: Num]=",
            "class A {\n  [i: Num]=(",
            "class A {\n  [i: Num]=(v",
            "class A {\n  [i: Num]=(v:",
            "class A {\n  [i: Num]=(v: T",
            "class A {\n  [i: Num]=(v: T)",
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            module_texts(source, &result);
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_class_with_subscripts_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "#a\nclass A<T> {\n  [i: Num]: T { 1 }\n  mut [i: Num, j: Num]=(v: T) {}\n  take [i: &Num]: &T from(i) { i }\n  #b\n  foreign [i: Str]: T\n  foreign [i: Str]=(v: T)\n  [\n    k: Num\n  ]: T {}\n}\nclass B {\n  [i: Num]=(v: T) {}\n}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_caught(interner, cut);
                module_texts(cut, &result);
                for class in class_decls(&result) {
                    for member in &class.members {
                        text(cut, &member.1);
                        if let Member::Method(method) = &member.0 {
                            text(cut, &method.signature.1);
                        }
                    }
                }
                interner = result.interner;
            }
        }
    }

    // ---- Operators ----

    /// The operator and the parameters of an operator signature.
    fn operator_of(signature: &MethodSig) -> (&MethodOps, &[Spanned<Parameter>]) {
        match signature {
            MethodSig::Operator { op, params } => (op, params),
            _ => panic!("expected an operator, found {signature:?}"),
        }
    }

    /// The binary operators the reference lists, except `==`.
    fn binary_operators() -> Vec<(&'static str, MethodOps)> {
        vec![
            ("+", MethodOps::Plus),
            ("-", MethodOps::Minus),
            ("*", MethodOps::Star),
            ("/", MethodOps::Slash),
            ("%", MethodOps::Percent),
            ("&", MethodOps::BitAnd),
            ("|", MethodOps::BitOr),
            ("^", MethodOps::BitXor),
            ("<<", MethodOps::Shl),
            (">>", MethodOps::Shr),
            ("<", MethodOps::Lt),
            ("<=", MethodOps::LtEq),
            (">", MethodOps::Gt),
            (">=", MethodOps::GtEq),
            ("!=", MethodOps::BangEq),
            ("..", MethodOps::DotDot),
            ("...", MethodOps::TripleDot),
        ]
    }

    #[test]
    fn test_a_binary_operator_is_read() {
        let (source, mut result) = read_accessor(
            Interner::new(),
            "+(o: Num): Num { 1 }",
            "operator",
            false,
            false,
        );
        let o = result.interner.intern("o");
        let method = method_of(&members_of(&result)[0]);
        let (op, params) = operator_of(&method.signature.0);
        assert_eq!(*op, MethodOps::Plus);
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].0.name.0, o);
        assert_eq!(text(&source, &params[0].1), "o: Num");
        assert_eq!(text(&source, &method.signature.1), "+(o: Num)");
        assert_eq!(text(&source, &method.ret.as_ref().unwrap().1), "Num");
        assert_eq!(method.body.len(), 1);
    }

    #[test]
    fn test_every_binary_operator_is_read() {
        let mut interner = Interner::new();
        for (token, expected) in binary_operators() {
            let member = format!("{token}(o: Num): Num {{ 1 }}");
            let (source, result) = read_accessor(interner, &member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            let (op, params) = operator_of(&method.signature.0);
            assert_eq!(*op, expected, "{member:?}");
            assert_eq!(params.len(), 1, "{member:?}");
            assert_eq!(
                text(&source, &method.signature.1),
                format!("{token}(o: Num)"),
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_equality_operator_is_read() {
        let (source, result) = read_accessor(
            Interner::new(),
            "==(o: Num): Bool { 1 }",
            "operator",
            false,
            false,
        );
        let method = method_of(&members_of(&result)[0]);
        let (op, params) = operator_of(&method.signature.0);
        assert_eq!(*op, MethodOps::EqEq);
        assert_eq!(params.len(), 1);
        assert_eq!(text(&source, &method.signature.1), "==(o: Num)");
    }

    #[test]
    fn test_every_unary_operator_is_read() {
        let mut interner = Interner::new();
        for (token, expected) in [
            ("-", MethodOps::Neg),
            ("!", MethodOps::Bang),
            ("~", MethodOps::Tilde),
        ] {
            let member = format!("{token}{{ 1 }}");
            let (source, result) = read_accessor(interner, &member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            let (op, params) = operator_of(&method.signature.0);
            assert_eq!(*op, expected, "{member:?}");
            assert!(params.is_empty(), "{member:?}");
            assert_eq!(text(&source, &method.signature.1), token, "{member:?}");
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_unary_operator_reads_its_return_type() {
        let mut interner = Interner::new();
        for (member, ret) in [
            ("-: T { 1 }", "T"),
            ("!: Bool { 1 }", "Bool"),
            ("~: List<T> { 1 }", "List<T>"),
        ] {
            let (source, result) = read_accessor(interner, member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            let (_, params) = operator_of(&method.signature.0);
            assert!(params.is_empty(), "{member:?}");
            assert_eq!(
                text(&source, &method.ret.as_ref().unwrap().1),
                ret,
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_minus_is_binary_with_a_parameter_list_and_unary_without_one() {
        let source = "class A {\n  +(o: Num) { 1 }\n  -(o: Num) { 2 }\n  -{ 3 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let ops: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| operator_of(&method.signature.0).0.clone())
            .collect();
        assert_eq!(ops, [MethodOps::Plus, MethodOps::Minus, MethodOps::Neg]);
    }

    #[test]
    fn test_an_operator_without_a_return_type_has_none() {
        let mut interner = Interner::new();
        for member in ["+(o: Num) { 1 }", "-{ 1 }"] {
            let (_, result) = read_accessor(interner, member, "operator", false, false);
            assert!(
                method_of(&members_of(&result)[0]).ret.is_none(),
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_reads_its_return_type() {
        let mut interner = Interner::new();
        for (member, ret) in [
            ("+(o: Num): Num { 1 }", "Num"),
            ("+(o: Num): List<T> { 1 }", "List<T>"),
            ("+(o: Num): ?T { 1 }", "?T"),
            ("+(o: Num):\n  T { 1 }", "T"),
        ] {
            let (source, result) = read_accessor(interner, member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(
                text(&source, &method.ret.as_ref().unwrap().1),
                ret,
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_reads_the_statements_of_its_body() {
        let mut interner = Interner::new();
        for (member, count) in [
            ("+(o: Num) {}", 0),
            ("+(o: Num) { 1 }", 1),
            ("+(o: Num) {\n    a\n    b\n  }", 2),
            ("-{}", 0),
            ("-{\n    a\n    b\n  }", 2),
        ] {
            let (_, result) = read_accessor(interner, member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(method.body.len(), count, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_header_may_wrap_over_lines() {
        let mut interner = Interner::new();
        for member in [
            "+ (o: Num): Num { 1 }",
            "+\n  (o: Num): Num { 1 }",
            "+(\n    o: Num\n  ): Num { 1 }",
            "+(o: Num)\n  { 1 }",
            "-\n  { 1 }",
        ] {
            let (_, result) = read_accessor(interner, member, "operator", false, false);
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_signature_ends_at_its_last_token() {
        let mut interner = Interner::new();
        for member in ["+(o: Num)\n  { 1 }", "+(o: Num)\n\n  { 1 }"] {
            let (source, result) = read_accessor(interner, member, "operator", false, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(
                text(&source, &method.signature.1),
                "+(o: Num)",
                "{member:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_parameter_without_a_type_is_a_warning() {
        let source = "class A {\n  +(o) { 1 }\n}";
        let result = parse(source);
        assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
        let diagnostic = &result.diagnostics[0];
        assert!(matches!(diagnostic.severity, Severity::Warning));
        assert_eq!(diagnostic.message, "parameter does not define a type");
        assert_eq!(text(source, &diagnostic.labels[0].span), "o");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        let (_, params) = operator_of(&methods[0].signature.0);
        assert_eq!(params.len(), 1);
        assert!(params[0].0.param_type.is_none());
    }

    #[test]
    fn test_a_binary_operator_without_a_parameter_is_reported() {
        let source = "class A {\n  +() { 1 }\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["empty parameter"]);
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(shape_of(&methods[0].signature.0), "operator");
    }

    #[test]
    fn test_a_binary_operator_with_two_parameters_is_reported() {
        let source = "class A {\n  +(a: Num, b: Num) { 1 }\n}";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec!["invalid number of parameters for operator method"]
        );
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(shape_of(&methods[0].signature.0), "operator");
    }

    #[test]
    fn test_an_operator_that_is_only_unary_takes_no_parameter_list() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  !(o: Num) { 1 }\n}",
            "class A {\n  ~(o: Num) { 1 }\n}",
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_token_that_is_not_an_overloadable_operator_is_reported() {
        let mut interner = Interner::new();
        for (member, token) in [
            ("&&(o: Num) { 1 }", "&&"),
            ("||(o: Num) { 1 }", "||"),
            ("=(o: Num) { 1 }", "="),
            ("?(o: Num) { 1 }", "?"),
        ] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_caught(interner, &source);
            assert_eq!(
                messages(&result)[0],
                "expected member name, operator or subscript",
                "{member:?}"
            );
            assert_eq!(
                text(&source, &result.diagnostics[0].labels[0].span),
                token,
                "{member:?}"
            );
            assert_eq!(class_decls(&result).len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_may_pin_its_result_to_its_parameter() {
        read_accessor(
            Interner::new(),
            "+(o: &Num): &Num from(o) { 1 }",
            "operator",
            false,
            false,
        );
    }

    #[test]
    fn test_an_operator_pin_must_name_a_parameter() {
        let source = "class A {\n  +(o: &Num): &Num from(zz) { 1 }\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["unknown parameter"]);
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "zz");
        assert_eq!(methods_of(&result).len(), 1);
    }

    #[test]
    fn test_a_mut_operator_is_read() {
        let mut interner = Interner::new();
        for (member, expected) in [
            ("mut +(o: Num) { 1 }", MethodOps::Plus),
            ("mut +(o: Num) {\n    1\n  }", MethodOps::Plus),
            ("mut -{ 1 }", MethodOps::Neg),
        ] {
            let (_, result) = read_accessor(interner, member, "operator", true, false);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(*operator_of(&method.signature.0).0, expected, "{member:?}");
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_operator_is_read() {
        let mut interner = Interner::new();
        for (member, expected) in [
            ("take +(o: Num) { 1 }", MethodOps::Plus),
            ("take +(o: Num) {\n    1\n  }", MethodOps::Plus),
            ("take !{ 1 }", MethodOps::Bang),
        ] {
            let (_, result) = read_accessor(interner, member, "operator", false, true);
            let method = method_of(&members_of(&result)[0]);
            assert_eq!(*operator_of(&method.signature.0).0, expected, "{member:?}");
            assert_eq!(method.body.len(), 1, "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_mut_modifier_on_the_line_before_an_operator_is_read() {
        let mut interner = Interner::new();
        for member in ["mut\n  +(o: Num) { 1 }", "mut\n  -{ 1 }"] {
            let (_, result) = read_accessor(interner, member, "operator", true, false);
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_take_modifier_on_the_line_before_an_operator_is_read() {
        let mut interner = Interner::new();
        for member in ["take\n  +(o: Num) { 1 }", "take\n  -{ 1 }"] {
            let (_, result) = read_accessor(interner, member, "operator", false, true);
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_with_both_mut_and_take_is_reported_once() {
        let mut interner = Interner::new();
        for (member, message, label) in [
            ("mut take +(o: Num) { 1 }", "unexpected 'mut'", "mut take"),
            ("take mut +(o: Num) { 1 }", "unexpected 'take'", "take mut"),
            ("mut take -{ 1 }", "unexpected 'mut'", "mut take"),
        ] {
            interner =
                read_conflicting_modifiers(interner, member, "operator", message, label).interner;
        }
    }

    #[test]
    fn test_a_repeated_mut_on_an_operator_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "mut mut +(o: Num) { 1 }",
            "operator",
            "unexpected 'mut'",
            "mut mut",
        );
        let method = methods_of(&result)[0];
        assert!(method.mutable && !method.take);
    }

    #[test]
    fn test_a_repeated_take_on_an_operator_is_reported_once() {
        let result = read_conflicting_modifiers(
            Interner::new(),
            "take take +(o: Num) { 1 }",
            "operator",
            "unexpected 'take'",
            "take take",
        );
        let method = methods_of(&result)[0];
        assert!(method.take && !method.mutable);
    }

    #[test]
    fn test_attributes_before_an_operator_belong_to_it() {
        let mut interner = Interner::new();
        for (member, count, tail) in [
            ("#a\n  +(o: Num) { 1 }", 1, "+(o: Num) { 1 }"),
            ("#a\n  #b\n  -{ 1 }", 2, "-{ 1 }"),
            ("#a\n  mut +(o: Num) { 1 }", 1, "mut +(o: Num) { 1 }"),
        ] {
            let source = format!("class A {{\n  {member}\n}}");
            let result = parse_with(interner, &source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{member:?}");
            assert_eq!(method_of(&members[0]).attributes.len(), count, "{member:?}");
            assert!(text(&source, &members[0].1).ends_with(tail), "{member:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_attributes_do_not_move_between_operators() {
        let source = "class A {\n  +(o: Num) { 1 }\n  #a\n  -{ 2 }\n  <(o: Num) { 3 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let counts: Vec<_> = methods_of(&result)
            .iter()
            .map(|method| method.attributes.len())
            .collect();
        assert_eq!(counts, [0, 1, 0]);
    }

    #[test]
    fn test_a_foreign_operator_has_no_body() {
        let mut interner = Interner::new();
        for (source, member) in [
            (
                "class A {\n  foreign +(o: Num): Num\n}",
                "foreign +(o: Num): Num",
            ),
            ("class A {\n  foreign -: T\n}", "foreign -: T"),
            ("foreign class A {\n  +(o: Num): Num\n}", "+(o: Num): Num"),
            ("foreign class A {\n  !: Bool\n}", "!: Bool"),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(members.len(), 1, "{source:?}");
            let method = method_of(&members[0]);
            assert_eq!(shape_of(&method.signature.0), "operator", "{source:?}");
            assert!(method.is_foreign && method.body.is_empty(), "{source:?}");
            assert_eq!(text(source, &members[0].1), member, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_a_foreign_operator_with_a_body_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  foreign +(o: Num): Num { 1 }\n}",
            "foreign class A {\n  +(o: Num): Num { 1 }\n}",
        ] {
            let result = parse_with(interner, source);
            assert_eq!(messages(&result)[0], "unexpected '{'", "{source:?}");
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_without_a_body_is_reported_without_losing_what_follows() {
        let source = "class A {\n  +(o: Num): Num\n}";
        let result = parse_caught(Interner::new(), source);
        assert!(!result.diagnostics.is_empty());
        assert!(
            !messages(&result).contains(&"expected '}' after class body"),
            "{:?}",
            messages(&result)
        );

        let source = "class A {\n  +(o: Num): Num\n  f() {}\n}";
        let mut result = parse_caught(result.interner, source);
        assert!(!result.diagnostics.is_empty());
        let f = result.interner.intern("f");
        let kept: Vec<_> = methods_of(&result)
            .iter()
            .filter_map(|method| name_of(&method.signature.0))
            .collect();
        assert!(kept.contains(&f), "{kept:?}");
    }

    #[test]
    fn test_an_operator_may_share_a_line_with_the_next_member() {
        let mut interner = Interner::new();
        for (source, texts) in [
            (
                "class A {\n  +(o: Num) { 1 } f() {}\n}",
                ["+(o: Num) { 1 }", "f() {}"],
            ),
            ("class A {\n  -{ 1 } f() {}\n}", ["-{ 1 }", "f() {}"]),
        ] {
            let result = parse_with(interner, source);
            assert_clean(&result);
            let members = members_of(&result);
            assert_eq!(member_kinds(members), ["operator", "named"], "{source:?}");
            assert_eq!(member_texts(source, members), texts, "{source:?}");
            interner = result.interner;
        }
    }

    #[test]
    fn test_operators_are_read_among_other_members_in_source_order() {
        let source =
            "class A {\n  f() {}\n  +(o: Num) { 1 }\n  g { 2 }\n  -{ 3 }\n  var _x: Num\n}";
        let result = parse(source);
        assert_clean(&result);
        let members = members_of(&result);
        assert_eq!(
            member_kinds(members),
            ["named", "operator", "getter", "operator", "field"]
        );
        assert_eq!(
            member_texts(source, members),
            [
                "f() {}",
                "+(o: Num) { 1 }",
                "g { 2 }",
                "-{ 3 }",
                "var _x: Num"
            ]
        );
    }

    #[test]
    fn test_an_operator_may_be_overloaded_on_the_type_of_its_parameter() {
        let source = "class A {\n  +(o: Num) { 1 }\n  +(o: Str) { 2 }\n}";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(member_kinds(members_of(&result)), ["operator", "operator"]);
        assert_eq!(
            member_texts(source, members_of(&result)),
            ["+(o: Num) { 1 }", "+(o: Str) { 2 }"]
        );
    }

    #[test]
    fn test_each_class_keeps_its_own_operators() {
        let source = "class A {\n  +(o: Num) { 1 }\n}\nclass B {\n  -{ 2 }\n  <(o: Num) { 3 }\n}";
        let result = parse(source);
        assert_clean(&result);
        let classes = class_decls(&result);
        assert_eq!(classes.len(), 2);
        assert_eq!(member_kinds(&classes[0].members), ["operator"]);
        assert_eq!(member_kinds(&classes[1].members), ["operator", "operator"]);
        assert_eq!(
            member_texts(source, &classes[1].members),
            ["-{ 2 }", "<(o: Num) { 3 }"]
        );
    }

    #[test]
    fn test_an_unclosed_operator_parameter_list_is_reported_and_the_operator_kept() {
        let source = "class A {\n  +(o: Num {}\n}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected ')'"]);
        assert_eq!(text(source, &result.diagnostics[0].labels[0].span), "{");
        let methods = methods_of(&result);
        assert_eq!(methods.len(), 1);
        assert_eq!(operator_of(&methods[0].signature.0).1.len(), 1);
    }

    #[test]
    fn test_an_unclosed_operator_body_is_reported_and_the_operator_kept() {
        let mut interner = Interner::new();
        for (source, member) in [
            ("class A {\n  +(o: Num) {", "+(o: Num) {"),
            ("class A {\n  -{", "-{"),
        ] {
            let result = parse_with(interner, source);
            assert_eq!(
                messages(&result),
                vec!["expected '}'", "expected '}' after class body"],
                "{source:?}"
            );
            assert_eq!(
                member_texts(source, members_of(&result)),
                vec![member],
                "{source:?}"
            );
            interner = result.interner;
        }
    }

    #[test]
    fn test_an_operator_cut_off_at_the_end_of_the_source_is_reported() {
        let mut interner = Interner::new();
        for source in [
            "class A {\n  +",
            "class A {\n  +(",
            "class A {\n  +(o",
            "class A {\n  +(o:",
            "class A {\n  +(o: Num",
            "class A {\n  +(o: Num)",
            "class A {\n  +(o: Num):",
            "class A {\n  +(o: Num): T",
            "class A {\n  -",
            "class A {\n  <",
            "class A {\n  ...",
        ] {
            let result = parse_caught(interner, source);
            assert_eq!(class_decls(&result).len(), 1, "{source:?}");
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            module_texts(source, &result);
            interner = result.interner;
        }
    }

    #[test]
    fn test_every_cut_of_a_class_with_operators_is_read_without_a_panic_or_a_hang() {
        let mut interner = Interner::new();
        let source = "#a\nclass A<T> {\n  +(o: Num): Num { 1 }\n  mut -(o: Num) {}\n  take !{ 1 }\n  #b\n  foreign ~: T\n  foreign <<(o: Num): Num\n  -: T {}\n  +(\n    o: Num\n  ): Num {}\n}\nclass B {\n  ...(o: Num) {}\n}\n";
        for at in 0..=source.len() {
            if !source.is_char_boundary(at) {
                continue;
            }
            for cut in [&source[..at], &source[at..]] {
                let result = parse_caught(interner, cut);
                module_texts(cut, &result);
                for class in class_decls(&result) {
                    for member in &class.members {
                        text(cut, &member.1);
                        if let Member::Method(method) = &member.0 {
                            text(cut, &method.signature.1);
                        }
                    }
                }
                interner = result.interner;
            }
        }
    }
}
