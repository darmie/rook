use rook_common::{Span, Spanned, interner::Interner};
use rook_diagnostics::Diagnostic;

use crate::{
    ast::{Module, Stmt},
    lexer::{Docs, Lexeme, Token, lex},
};

pub mod ast;
mod declarations;
mod expressions;
mod lexer;
mod num;
mod type_expressions;

#[derive(Debug)]
pub struct ParserResult {
    pub module: Module,
    pub docs: Vec<Docs>,
    pub diagnostics: Vec<Diagnostic>,
    pub interner: Interner,
}

pub struct Parser {
    tokens: Vec<Lexeme>,
    curr_pos: usize,
    diagnostics: Vec<Diagnostic>,
    docs: Vec<Docs>,
    interner: Interner,
}

impl Parser {
    pub fn new(interner: Interner) -> Self {
        Self {
            tokens: Vec::new(),
            curr_pos: 0,
            diagnostics: Vec::new(),
            docs: Vec::new(),
            interner,
        }
    }
    pub fn parse(mut self, source: &str) -> ParserResult {
        let (lexemes, docs, errors) = lex(source);
        self.tokens = lexemes;
        self.docs = docs;
        self.diagnostics = errors;

        ParserResult {
            module: self.parse_statements(),
            docs: std::mem::take(&mut self.docs),
            diagnostics: self.diagnostics,
            interner: self.interner,
        }
    }

    pub fn is_at_end(&self) -> bool {
        self.curr_pos >= self.tokens.len()
    }

    pub fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.curr_pos).map(|lexeme| &lexeme.token)
    }

    pub fn peek_lexeme(&self) -> Option<&Lexeme> {
        self.tokens.get(self.curr_pos)
    }

    pub fn peek_next(&self) -> Option<&Token> {
        if !self.is_at_end() {
            return self
                .tokens
                .get(self.curr_pos + 1)
                .map(|lexeme| &lexeme.token);
        }

        None
    }

    pub fn peek_next_lexeme(&self) -> Option<&Lexeme> {
        if !self.is_at_end() {
            return self.tokens.get(self.curr_pos + 1);
        }

        None
    }

    pub fn previous(&self) -> &Lexeme {
        &self.tokens[self.curr_pos - 1]
    }

    pub fn check(&self, tok: &Token) -> bool {
        self.peek() == Some(tok)
    }

    pub fn match_token(&mut self, tok: &Token) -> bool {
        if self.check(tok) {
            self.advance();
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, tok: &Token, error: &str) -> bool {
        if self.match_token(tok) {
            true
        } else {
            let span = self.cur_span();
            self.diagnostics
                .push(Diagnostic::error(error).with_label(span, "here"));
            false
        }
    }

    pub fn advance(&mut self) {
        self.curr_pos += 1;
    }

    pub fn skip_new_lines(&mut self) {
        while self.check(&Token::Newline) {
            self.advance();
        }
    }

    pub fn cur_span(&self) -> Span {
        if let Some(lexeme) = self.peek_lexeme() {
            lexeme.span.clone()
        } else if let Some(lexeme) = self.tokens.iter().rev().find(|t| t.token != Token::Newline) {
            lexeme.span.end..lexeme.span.end
        } else {
            0..0
        }
    }

    pub fn prev_span(&self) -> Span {
        if self.curr_pos > 0 {
            self.tokens[self.curr_pos - 1].span.clone()
        } else {
            0..0
        }
    }

    fn parse_statements(&mut self) -> ast::Module {
        let mut statements = ast::Module::new();

        self.skip_new_lines();

        // loop through all tokens until end
        while !self.is_at_end() {
            match self.declaration() {
                Some(stmt) => statements.push(stmt),
                None => {
                    // Error recovery: parser doesn't panic
                    self.advance();
                    self.skip_new_lines();
                }
            }
            self.skip_new_lines();
        }

        statements
    }

    fn expect_statement_end(&mut self) {
        if self.is_at_end() {
            return;
        }
        if self.check(&Token::Newline) || self.check(&Token::RightBrace) {
            if self.check(&Token::Newline) {
                self.advance();
            }
            return;
        }
        // `else` terminates the then-branch body of an if statement
        if self.check(&Token::Else) {
            return;
        }
        // Allow semicolons if we ever add them
        let span = self.cur_span();
        self.diagnostics
            .push(Diagnostic::error("expected newline after statement").with_label(span, "here"));
    }

    fn declaration(&mut self) -> Option<Spanned<Stmt>> {
        self.skip_new_lines();
        let start = self.cur_span().start;

        // A declaration could begin with an attribute
        let attributes = self.parse_attributes();

        match self.peek()? {
            Token::Class | Token::Foreign => self.class_decl(start, attributes),
            Token::Var => self.var_decl(start, attributes),
            _ => {
                let exp = self.parse_expression();
                if exp.is_some() && !attributes.is_empty() {
                    self.diagnostics.push(Diagnostic::warning("Attributes can only be specified before a class, method, field or function").with_label(attributes.last().unwrap().1.clone(), "here").with_note("This attribute will be dropped"));
                    return Some((Stmt::Expr(exp.unwrap()), self.prev_span()));
                } else if !attributes.is_empty() {
                    self.diagnostics.push(Diagnostic::error("Attributes can only be specified before a class, method, field or function").with_label(attributes.last().unwrap().1.clone(), "here"));
                } else if exp.is_some() {
                    return Some((Stmt::Expr(exp.unwrap()), self.prev_span()));
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod parser_tests {
    use crate::ast::{AttributeBody, AttributeLiteral, ClassDecl, Stmt, Type};

    use super::*;

    // ---- Helpers ----

    pub(crate) fn parse(source: &str) -> ParserResult {
        Parser::new(Interner::new()).parse(source)
    }

    pub(crate) fn class_decls(result: &ParserResult) -> Vec<&crate::ast::ClassDecl> {
        result
            .module
            .iter()
            .filter_map(|(stmt, _)| match stmt {
                Stmt::Class(decl) => Some(decl),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn messages(result: &ParserResult) -> Vec<&str> {
        result
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect()
    }

    pub(crate) fn assert_clean(result: &ParserResult) {
        assert!(
            result.diagnostics.is_empty(),
            "errors: {:?}",
            result.diagnostics
        );
    }

    pub(crate) fn parent_of(decl: &crate::ast::ClassDecl) -> &crate::ast::SuperClassDecl {
        &decl.parent.as_ref().expect("class has a superclass").0
    }

    pub(crate) fn arg_spans(args: &[Spanned<Type>]) -> Vec<Span> {
        args.iter().map(|(_, s)| s.clone()).collect()
    }

    pub(crate) fn module_texts<'a>(source: &'a str, result: &ParserResult) -> Vec<&'a str> {
        result
            .module
            .iter()
            .map(|(_, span)| &source[span.clone()])
            .collect()
    }

    /// What each statement of a module is: a class, a map, a block, another
    /// expression or anything else.
    pub(crate) fn statement_kinds(result: &ParserResult) -> Vec<&'static str> {
        result
            .module
            .iter()
            .map(|(stmt, _)| match stmt {
                Stmt::Class(_) => "class",
                Stmt::Block(_) => "block",
                Stmt::Expr((crate::ast::Expr::MapLiteral(_), _)) => "map",
                Stmt::Expr(_) => "expr",
                _ => "other",
            })
            .collect()
    }

    // ---- Empty and trivial modules ----

    #[test]
    fn test_empty_source() {
        let result = parse("");
        assert_clean(&result);
        assert!(result.module.is_empty());
    }

    #[test]
    fn test_blank_source() {
        let result = parse("  \n\n\t\n  ");
        assert_clean(&result);
        assert!(result.module.is_empty());
    }

    #[test]
    fn test_comments_only_source() {
        let result = parse("// a\n/* b */\n//! c\n/// d\n");
        assert_clean(&result);
        assert!(result.module.is_empty());
        assert_eq!(result.docs.len(), 4);
    }

    // ---- Documentation comments ----

    #[test]
    fn test_docs_are_collected() {
        let result = parse("//! about\n/// the class\nclass A {}");
        assert_clean(&result);
        assert_eq!(result.docs.len(), 2);
        assert!(matches!(result.docs[0].kind, crate::lexer::DocKind::Module));
        assert!(matches!(
            result.docs[1].kind,
            crate::lexer::DocKind::Declaration
        ));
        assert_eq!(crate::lexer::module_docs(&result.docs), "about");
    }

    // ---- Errors and recovery ----

    #[test]
    fn test_unsupported_top_level_tokens_do_not_hide_later_classes() {
        let result = parse("class A {}\nfoo bar baz\nclass B {}");
        assert_eq!(class_decls(&result).len(), 2);
    }

    #[test]
    fn test_lexer_diagnostics_come_first() {
        let result = parse("\"a\\qb\"\nclass {}");
        assert_eq!(
            messages(&result),
            vec!["unknown escape sequence '\\q'", "expected class name"]
        );
    }

    #[test]
    fn test_unterminated_string_is_reported_by_parse() {
        let result = parse("class A {} \"oops");
        assert!(
            messages(&result)
                .iter()
                .any(|m| m.contains("Unterminated string")),
            "{:?}",
            result.diagnostics
        );
    }

    #[test]
    fn test_parse_never_panics_on_truncated_or_cut_input() {
        let source =
            "var x = 1\nforeign class Map<K, V> {\n}\nclass Dog {\n}\nif (x) {}\n\"s %(x)\"\n";
        for end in 0..=source.len() {
            let _ = parse(&source[..end]);
        }
        for start in 0..=source.len() {
            let _ = parse(&source[start..]);
        }
    }

    // ---- Attributes and classes ----

    const ATTRIBUTE_NAME_ERROR: &str = "expected attribute name or key after `#`";
    const ATTRIBUTE_VALUE_ERROR: &str = "Invalid value type for attribute";
    const ATTRIBUTE_GROUP_ERROR: &str = "Expected ')' to close attribute group";
    const LIST_ERROR: &str = "Expected ']' to close list literal";
    const ORPHAN_ATTRIBUTE_ERROR: &str =
        "Attributes can only be specified before a class, method, field or function";

    fn attribute_names<'a>(source: &'a str, class: &ClassDecl) -> Vec<&'a str> {
        class
            .attributes
            .iter()
            .map(|(attribute, _)| &source[attribute.name.1.clone()])
            .collect()
    }

    fn name_text<'a>(source: &'a str, class: &ClassDecl) -> &'a str {
        &source[class.name.1.clone()]
    }

    fn type_arg_texts<'a>(source: &'a str, args: &[Spanned<Type>]) -> Vec<&'a str> {
        args.iter().map(|(_, span)| &source[span.clone()]).collect()
    }

    fn label_text<'a>(source: &'a str, result: &ParserResult, index: usize) -> &'a str {
        &source[result.diagnostics[index].labels[0].span.clone()]
    }

    /// Holds for any source, valid or not: every span is a slice of the source,
    /// statements do not overlap, and a class holds its name and attributes.
    fn assert_module_invariants(source: &str, result: &ParserResult) {
        for diagnostic in &result.diagnostics {
            for label in &diagnostic.labels {
                assert!(
                    label.span.start <= label.span.end && label.span.end <= source.len(),
                    "{source:?}: label {:?} is outside the source",
                    label.span
                );
            }
        }
        let mut previous_end = 0;
        for (stmt, span) in &result.module {
            assert!(
                span.start <= span.end && span.end <= source.len(),
                "{source:?}: statement span {span:?} is outside the source"
            );
            assert!(
                previous_end <= span.start,
                "{source:?}: statement spans overlap"
            );
            previous_end = span.end;

            let Stmt::Class(class) = stmt else { continue };
            assert!(
                span.start <= class.name.1.start && class.name.1.end <= span.end,
                "{source:?}: class name {:?} is outside {span:?}",
                class.name.1
            );
            let mut attribute_end = span.start;
            for (attribute, _) in &class.attributes {
                assert!(
                    attribute_end <= attribute.span.start && attribute.span.end <= span.end,
                    "{source:?}: attribute {:?} is outside {span:?} or out of order",
                    attribute.span
                );
                assert!(
                    source
                        .get(attribute.span.start..)
                        .is_some_and(|rest| rest.starts_with('#')),
                    "{source:?}: attribute {:?} does not start at a `#`",
                    attribute.span
                );
                attribute_end = attribute.span.end;
            }
        }
    }

    #[test]
    fn test_attribute_on_a_plain_class() {
        let source = "#a\nclass A {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(attribute_names(source, decls[0]), ["a"]);
        assert_eq!(name_text(source, decls[0]), "A");
        assert!(!decls[0].is_foreign);
        assert!(decls[0].parent.is_none());
        assert!(decls[0].type_args.is_empty());
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_attributes_on_a_generic_class() {
        let source = "#a\n#b = 1\nclass Map<K, V> {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(attribute_names(source, decls[0]), ["a", "b"]);
        assert_eq!(name_text(source, decls[0]), "Map");
        assert_eq!(type_arg_texts(source, &decls[0].type_args), ["K", "V"]);
        assert!(decls[0].parent.is_none());
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_attributes_on_a_class_with_a_superclass() {
        let source = "#a\n#b\nclass Dog is Animal {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(attribute_names(source, decls[0]), ["a", "b"]);
        assert_eq!(name_text(source, decls[0]), "Dog");
        let parent = parent_of(decls[0]);
        assert_eq!(&source[parent.name.1.clone()], "Animal");
        assert!(parent.type_args.is_empty());
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_attributes_on_a_generic_class_with_a_generic_superclass() {
        let source = "#a\nclass Box<K, V> is Container<V> {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(attribute_names(source, decls[0]), ["a"]);
        assert_eq!(type_arg_texts(source, &decls[0].type_args), ["K", "V"]);
        let parent = parent_of(decls[0]);
        assert_eq!(&source[parent.name.1.clone()], "Container");
        assert_eq!(type_arg_texts(source, &parent.type_args), ["V"]);
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_attributes_on_a_foreign_generic_class_with_a_superclass() {
        let source = "#link = \"c\"\n#align = 64\nforeign class Buffer<T> is Resource<T> {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        let decl = decls[0];
        assert!(decl.is_foreign);
        assert_eq!(name_text(source, decl), "Buffer");
        assert_eq!(type_arg_texts(source, &decl.type_args), ["T"]);
        let parent = parent_of(decl);
        assert_eq!(&source[parent.name.1.clone()], "Resource");
        assert_eq!(type_arg_texts(source, &parent.type_args), ["T"]);

        assert_eq!(attribute_names(source, decl), ["link", "align"]);
        let expected = [
            AttributeLiteral::Str("c".to_string()),
            AttributeLiteral::Integer(64),
        ];
        for ((attribute, _), expected) in decl.attributes.iter().zip(expected) {
            let AttributeBody::Value((literal, _)) = &attribute.body else {
                panic!("expected a value attribute, found {:?}", attribute.body);
            };
            assert_eq!(*literal, expected);
            assert!(!attribute.is_runtime);
        }
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_every_attribute_kind_before_one_class() {
        let source = "#flag\n#key = \"v\"\n#list = [1, [2, 3]]\n#group(a, b = 1)\n#!runtime\n\
            foreign class Box<T> is Base<T> {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        let decl = decls[0];
        assert_eq!(
            attribute_names(source, decl),
            ["flag", "key", "list", "group", "runtime"]
        );

        let bodies: Vec<&AttributeBody> = decl.attributes.iter().map(|(a, _)| &a.body).collect();
        assert_eq!(bodies[0], &AttributeBody::Flag);
        assert!(matches!(
            bodies[1],
            AttributeBody::Value((AttributeLiteral::Str(_), _))
        ));
        assert!(matches!(
            bodies[2],
            AttributeBody::Value((AttributeLiteral::List(items), _)) if items.len() == 2
        ));
        assert!(matches!(bodies[3], AttributeBody::Group(entries) if entries.len() == 2));
        assert_eq!(bodies[4], &AttributeBody::Flag);

        let runtime: Vec<bool> = decl.attributes.iter().map(|(a, _)| a.is_runtime).collect();
        assert_eq!(runtime, [false, false, false, false, true]);

        assert!(decl.is_foreign);
        assert_eq!(type_arg_texts(source, &decl.type_args), ["T"]);
        assert_eq!(type_arg_texts(source, &parent_of(decl).type_args), ["T"]);
        assert_eq!(module_texts(source, &result), [source]);
    }

    #[test]
    fn test_repeated_attributes_are_all_kept() {
        let source = "#a\n#a\n#a = 1\nclass A {}";
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            attribute_names(source, class_decls(&result)[0]),
            ["a", "a", "a"]
        );
    }

    #[test]
    fn test_blank_lines_and_comments_between_attributes_and_class() {
        for (source, names) in [
            ("#a\n\n\nclass A {}", vec!["a"]),
            ("#a\n// note\nclass A {}", vec!["a"]),
            ("#a\n/* block */\nclass A {}", vec!["a"]),
            ("#a\n/// about A\nclass A {}", vec!["a"]),
            ("#a\n\n// one\n\n#b\nclass A {}", vec!["a", "b"]),
            ("// top\n#a\n#b\n\nclass A {}", vec!["a", "b"]),
            ("#a\n/* one */ #b /* two */\nclass A {}", vec!["a", "b"]),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), names, "{source:?}");
        }
    }

    #[test]
    fn test_doc_comments_are_kept_apart_from_attributes() {
        for (source, docs) in [
            ("/// about A\n#a\nclass A {}", 1),
            ("#a\n/// about A\nclass A {}", 1),
            ("//! about the module\n/// about A\n#a\nclass A {}", 2),
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(result.docs.len(), docs, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), ["a"], "{source:?}");
        }
    }

    #[test]
    fn test_attributes_and_class_on_one_line() {
        for (source, names) in [
            ("#a class A {}", vec!["a"]),
            ("#a = 1 class A {}", vec!["a"]),
            ("#g(x) class A {}", vec!["g"]),
            ("#!r class A {}", vec!["r"]),
            ("#a #b class A {}", vec!["a", "b"]),
            ("#a #!b = [1] #c foreign class A {}", vec!["a", "b", "c"]),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), names, "{source:?}");
            assert_eq!(module_texts(source, &result), [source], "{source:?}");
        }
    }

    #[test]
    fn test_class_header_may_wrap_lines_after_attributes() {
        for source in [
            "#a\nclass A\n{\n}",
            "#a\nclass Dog\nis Animal<T>\n{\n}",
            "#a\nclass Map<\nK,\nV\n>\n{}",
            "#a\nclass Dog<T>\nis\nAnimal<\nT\n>\n{}",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), ["a"], "{source:?}");
            assert_eq!(module_texts(source, &result), [source], "{source:?}");
        }
    }

    #[test]
    fn test_windows_line_endings_between_attributes_and_classes() {
        let source = "#a\r\n#b = 1\r\nclass A {}\r\n#c\r\nclass B {}\r\n";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(attribute_names(source, decls[0]), ["a", "b"]);
        assert_eq!(attribute_names(source, decls[1]), ["c"]);
        assert_eq!(
            module_texts(source, &result),
            ["#a\r\n#b = 1\r\nclass A {}", "#c\r\nclass B {}"]
        );
    }

    #[test]
    fn test_non_ascii_attribute_text_before_a_class() {
        let source = "#doc = \"héllo 日本\"\nclass A {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(attribute_names(source, decls[0]), ["doc"]);
        assert_eq!(module_texts(source, &result), [source]);
        assert_module_invariants(source, &result);
    }

    #[test]
    fn test_class_span_starts_at_its_first_attribute() {
        for (source, expected) in [
            ("#a\nclass A {}", "#a\nclass A {}"),
            ("// c\n#a\n#b = 1\nclass A {}\n", "#a\n#b = 1\nclass A {}"),
            ("/// d\n#!a\nforeign class A {}", "#!a\nforeign class A {}"),
            ("\n\n#a\n\nclass A {}\n\n", "#a\n\nclass A {}"),
            ("#a class A {}", "#a class A {}"),
        ] {
            let result = parse(source);
            assert_clean(&result);
            assert_eq!(module_texts(source, &result), [expected], "{source:?}");
        }
    }

    const SEVERAL_CLASSES: &str = "#a\nclass A {}\n\
        class B<T> {}\n\
        #c\n#d = 1\nforeign class C<T> is B<T> {}\n\n\
        #!e\n#f(x, y = 2)\nclass D is C<Num> {}\n";

    #[test]
    fn test_each_class_keeps_its_own_attributes() {
        let source = SEVERAL_CLASSES;
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 4);

        let names: Vec<Vec<&str>> = decls.iter().map(|c| attribute_names(source, c)).collect();
        assert_eq!(
            names,
            vec![vec!["a"], vec![], vec!["c", "d"], vec!["e", "f"]]
        );

        let class_names: Vec<&str> = decls.iter().map(|c| name_text(source, c)).collect();
        assert_eq!(class_names, ["A", "B", "C", "D"]);
        let foreign: Vec<bool> = decls.iter().map(|c| c.is_foreign).collect();
        assert_eq!(foreign, [false, false, true, false]);
        assert_eq!(type_arg_texts(source, &decls[1].type_args), ["T"]);
        assert_eq!(
            type_arg_texts(source, &parent_of(decls[2]).type_args),
            ["T"]
        );
        assert_eq!(
            type_arg_texts(source, &parent_of(decls[3]).type_args),
            ["Num"]
        );

        let runtime: Vec<bool> = decls[3]
            .attributes
            .iter()
            .map(|(a, _)| a.is_runtime)
            .collect();
        assert_eq!(runtime, [true, false]);
    }

    #[test]
    fn test_class_spans_cover_their_attributes_and_nothing_else() {
        let source = SEVERAL_CLASSES;
        let result = parse(source);
        assert_clean(&result);
        assert_eq!(
            module_texts(source, &result),
            [
                "#a\nclass A {}",
                "class B<T> {}",
                "#c\n#d = 1\nforeign class C<T> is B<T> {}",
                "#!e\n#f(x, y = 2)\nclass D is C<Num> {}",
            ]
        );
        assert_module_invariants(source, &result);

        let spans: Vec<&Span> = result.module.iter().map(|(_, span)| span).collect();
        for pair in spans.windows(2) {
            let gap = &source[pair[0].end..pair[1].start];
            assert!(gap.chars().all(char::is_whitespace), "gap {gap:?}");
        }
    }

    #[test]
    fn test_attribute_spans_start_at_their_hash_inside_a_class() {
        let source = SEVERAL_CLASSES;
        let result = parse(source);
        assert_clean(&result);
        let mut starts: Vec<&str> = Vec::new();
        for decl in class_decls(&result) {
            for (attribute, _) in &decl.attributes {
                starts.push(&source[attribute.span.clone()]);
            }
        }
        assert_eq!(starts, ["#a", "#c", "#d = 1", "#!e", "#f(x, y = 2)"]);
    }

    #[test]
    fn test_an_attribute_belongs_to_the_class_after_it() {
        let source = "class A {}\n#b\nclass B {}";
        let result = parse(source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert!(decls[0].attributes.is_empty());
        assert_eq!(attribute_names(source, decls[1]), ["b"]);
    }

    #[test]
    fn test_two_attributed_classes_on_one_line_are_both_kept() {
        let source = "#a\nclass A {} #b\nclass B {}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected newline after statement"]);
        assert_eq!(label_text(source, &result, 0), "#");
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert_eq!(attribute_names(source, decls[0]), ["a"]);
        assert_eq!(attribute_names(source, decls[1]), ["b"]);
    }

    #[test]
    fn test_many_attributed_classes() {
        let source: String = (0..500)
            .map(|i| format!("#id = {i}\n#flag\nclass C{i} {{}}\n"))
            .collect();
        let result = parse(&source);
        assert_clean(&result);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 500);
        assert!(decls.iter().all(|c| c.attributes.len() == 2));
        assert_module_invariants(&source, &result);
    }

    #[test]
    fn test_a_broken_attribute_does_not_hide_the_class() {
        for (source, message) in [
            ("#\nclass A {}", ATTRIBUTE_NAME_ERROR),
            ("#a\n#\nclass A {}", ATTRIBUTE_NAME_ERROR),
            ("#a =\nclass A {}", ATTRIBUTE_VALUE_ERROR),
            ("#g(a b)\nclass A {}", ATTRIBUTE_GROUP_ERROR),
            ("#g(a b)\nclass A<T> is B<T> {}", ATTRIBUTE_GROUP_ERROR),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], message, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(name_text(source, decls[0]), "A", "{source:?}");
            assert_module_invariants(source, &result);
        }
    }

    #[test]
    fn test_a_broken_attribute_is_not_given_to_another_class() {
        let source = "#g(a b)\nclass A {}\n#c\nclass B {}";
        let result = parse(source);
        assert_eq!(messages(&result)[0], ATTRIBUTE_GROUP_ERROR);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert!(!attribute_names(source, decls[0]).contains(&"g"));
        assert_eq!(attribute_names(source, decls[1]), ["c"]);
    }

    #[test]
    fn test_class_header_errors_keep_the_attributes_of_a_class_that_survives() {
        for (source, message, label) in [
            ("#a\nclass A {", "expected '}' after class body", ""),
            ("#a\nclass A<K {}", "expected '>'", "{"),
            ("#a\nclass A<K V> {}", "expected '>'", "V"),
            ("#a\nclass A<> {}", "expected type argument", ">"),
            ("#a\nclass A is B<T {}", "expected '>'", "{"),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], message, "{source:?}");
            assert_eq!(label_text(source, &result, 0), label, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), ["a"], "{source:?}");
            assert_module_invariants(source, &result);
        }
    }

    #[test]
    fn test_unclosed_attributed_class_reports_the_end_of_input() {
        let source = "#a\nclass A {";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected '}' after class body"]);
        let span = &result.diagnostics[0].labels[0].span;
        assert_eq!(*span, source.len()..source.len());
    }

    #[test]
    fn test_class_header_errors_that_drop_the_class_do_not_leak_attributes() {
        for (source, message, label) in [
            ("#a\nclass {}\nclass B {}", "expected class name", "{"),
            (
                "#a\nclass A is {}\nclass B {}",
                "expected superclass name",
                "{",
            ),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result)[0], message, "{source:?}");
            assert_eq!(label_text(source, &result, 0), label, "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(name_text(source, decls[0]), "B", "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_class_error_labels_point_past_the_attributes() {
        let source = "#link = \"c\"\n#align = 64\nclass {}";
        let result = parse(source);
        assert_eq!(messages(&result), vec!["expected class name"]);
        let span = &result.diagnostics[0].labels[0].span;
        assert_eq!(span.start, source.find('{').unwrap());
        assert_eq!(label_text(source, &result, 0), "{");
    }

    // The stray `b` left by the broken group takes the attributes, so the
    // orphan diagnostic points back at `g(a`, before the group diagnostic.
    #[test]
    fn test_diagnostics_across_attributes_and_classes_come_in_parse_order() {
        let source = "#\nclass {}\n#g(a b)\nclass C<K {}";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            vec![
                ATTRIBUTE_NAME_ERROR,
                "expected class name",
                ATTRIBUTE_GROUP_ERROR,
                ORPHAN_ATTRIBUTE_ERROR,
                "expected '>'",
            ]
        );
        let labels: Vec<&str> = (0..5).map(|i| label_text(source, &result, i)).collect();
        assert_eq!(labels, ["class", "{", "b", "g(a", "{"]);

        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert_eq!(name_text(source, decls[0]), "C");
        assert_eq!(type_arg_texts(source, &decls[0].type_args), ["K"]);
    }

    #[test]
    fn test_attributes_before_a_non_declaration_do_not_reach_a_later_class() {
        // A number is an expression statement and a `{` starts a block or a
        // map, so each stays in the module before the class.
        for (source, kinds) in [
            ("#a\n5\nclass A {}", vec!["expr", "class"]),
            ("#a\n}\nclass A {}", vec!["class"]),
            ("#a\n{\nclass A {}", vec!["block", "class"]),
        ] {
            let result = parse(source);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
            assert_eq!(statement_kinds(&result), kinds, "{source:?}");
            assert_eq!(
                module_texts(source, &result).last(),
                Some(&"class A {}"),
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_attributes_after_the_last_class_do_not_reach_it() {
        for source in [
            "class A {}\n#a",
            "class A {}\n#a\n#b = 1\n\n",
            "class A {}\n#g(x)\n#!r\n",
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
            assert_eq!(module_texts(source, &result), ["class A {}"], "{source:?}");
        }
    }

    #[test]
    fn test_attributes_alone_make_no_class() {
        for source in ["#a", "#a\n#b\n", "#a = 1\n\n#!b\n", "#g(x, y = 2)"] {
            let result = parse(source);
            assert!(class_decls(&result).is_empty(), "{source:?}");
            assert!(result.module.is_empty(), "{source:?}");
        }
    }

    const VALID_ATTRIBUTES: [(&str, usize); 7] = [
        ("", 0),
        ("#a\n", 1),
        ("#a = 1\n", 1),
        ("#g(x, y = [1, 2])\n", 1),
        ("#!r\n", 1),
        ("#a #b\n", 2),
        ("#a\n#!b = \"s\"\n#c\n", 3),
    ];
    const BROKEN_ATTRIBUTES: [&str; 3] = ["#\n", "#a =\n", "#g(a b)\n"];
    const VALID_CLASSES: [&str; 6] = [
        "class A {}",
        "foreign class A<T> is B<T> {}",
        "class A<K, V> {}",
        "class A is B {}",
        "class A\n{\n}",
        "class A\nis B\n{\n}",
    ];
    const BROKEN_CLASSES: [&str; 6] = [
        "class {}",
        "class A {",
        "class A<K {}",
        "class A<> {}",
        "class A is {}",
        "class A is B<> {}",
    ];

    /// Every attribute run followed by every class header. The count is the
    /// number of attributes a clean parse must give the class, or `None` when
    /// the text has an error.
    fn attributed_declarations() -> Vec<(String, Option<usize>)> {
        let mut all = Vec::new();
        for (attributes, count) in VALID_ATTRIBUTES {
            for class in VALID_CLASSES {
                all.push((format!("{attributes}{class}"), Some(count)));
            }
            for class in BROKEN_CLASSES {
                all.push((format!("{attributes}{class}"), None));
            }
        }
        for attributes in BROKEN_ATTRIBUTES {
            for class in VALID_CLASSES.iter().chain(BROKEN_CLASSES.iter()) {
                all.push((format!("{attributes}{class}"), None));
            }
        }
        all
    }

    #[test]
    fn test_every_pair_of_attributed_declarations() {
        let declarations = attributed_declarations();
        assert_eq!(declarations.len(), 120);
        for (first, first_count) in &declarations {
            for (second, second_count) in &declarations {
                for separator in ["\n", "\n\n"] {
                    let source = format!("{first}{separator}{second}");
                    let result = parse(&source);
                    assert_module_invariants(&source, &result);
                    let (Some(first_count), Some(second_count)) = (first_count, second_count)
                    else {
                        assert!(!result.diagnostics.is_empty(), "{source:?}");
                        continue;
                    };
                    assert_clean(&result);
                    let decls = class_decls(&result);
                    assert_eq!(decls.len(), 2, "{source:?}");
                    assert_eq!(decls[0].attributes.len(), *first_count, "{source:?}");
                    assert_eq!(decls[1].attributes.len(), *second_count, "{source:?}");
                    assert_eq!(
                        module_texts(&source, &result),
                        [first.as_str(), second.as_str()],
                        "{source:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_an_attributed_class_is_found_after_any_declaration() {
        for (declaration, _) in attributed_declarations() {
            let source = format!("{declaration}\n#z\nclass Z {{}}");
            let result = parse(&source);
            assert_module_invariants(&source, &result);
            let decls = class_decls(&result);
            let last = decls
                .last()
                .unwrap_or_else(|| panic!("{source:?}: no class was parsed"));
            assert_eq!(name_text(&source, last), "Z", "{source:?}");
            assert_eq!(attribute_names(&source, last), ["z"], "{source:?}");
        }
    }

    /// Runs the module invariants on every concatenation of up to `depth` pieces.
    fn check_all_module_sources(pieces: &[&str], depth: usize) {
        fn walk(pieces: &[&str], source: &mut String, depth: usize) {
            assert_module_invariants(source, &parse(source));
            if depth == 0 {
                return;
            }
            for piece in pieces {
                let length = source.len();
                source.push_str(piece);
                walk(pieces, source, depth - 1);
                source.truncate(length);
            }
        }

        walk(pieces, &mut String::new(), depth);
    }

    #[test]
    fn test_parse_never_panics_on_attribute_and_class_token_soup() {
        check_all_module_sources(
            &[
                "#", "#!", "a", " = ", "1", "(", ")", ",", "\n", "class ", "foreign ", "A", " is ",
                "<", ">", "{", "}",
            ],
            4,
        );
    }

    const RICH_MODULE: &str = "/// about\n#doc(brief = \"sum é\", tags = [a, [b]])\n\
        #!rt = 0x1F\n#plain\n#key = \"日本\"\n\
        foreign class Map<K, V> is Base<K> {}\n\n\
        #a\nclass Dog\nis Animal<T>\n{\n}\n";

    #[test]
    fn test_every_prefix_of_an_attributed_module_keeps_its_invariants() {
        assert_clean(&parse(RICH_MODULE));
        for end in 0..=RICH_MODULE.len() {
            if let Some(prefix) = RICH_MODULE.get(..end) {
                assert_module_invariants(prefix, &parse(prefix));
            }
        }
    }

    #[test]
    fn test_every_suffix_of_an_attributed_module_keeps_its_invariants() {
        for start in 0..=RICH_MODULE.len() {
            if let Some(suffix) = RICH_MODULE.get(start..) {
                assert_module_invariants(suffix, &parse(suffix));
            }
        }
    }

    // ---- Dropped and surviving attributes ----
    //
    // An attribute run reaches a class only when the token after the run starts
    // a class. Any other token drops the whole run. The parser reports the drop
    // unless the run ends the input or the next token can start a member or a
    // statement: an identifier, `func`, `volatile`, `take` or `mut`.

    fn body_shape(body: &AttributeBody) -> String {
        match body {
            AttributeBody::Flag => "flag".to_string(),
            AttributeBody::Value((AttributeLiteral::List(items), _)) => {
                format!("list({})", items.len())
            }
            AttributeBody::Value(_) => "value".to_string(),
            AttributeBody::Group(entries) => format!("group({})", entries.len()),
        }
    }

    /// Expects `message` first and exactly one class named `A`, and returns
    /// the attribute names that class received.
    fn attribute_names_of_the_only_class<'a>(source: &'a str, message: &str) -> Vec<&'a str> {
        let result = parse(source);
        assert_eq!(messages(&result)[0], message, "{source:?}");
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1, "{source:?}");
        assert_eq!(name_text(source, decls[0]), "A", "{source:?}");
        attribute_names(source, decls[0])
    }

    #[test]
    fn test_attributes_before_a_non_declaration_are_dropped_with_a_diagnostic() {
        for source in [
            "#a\n5\nclass A {}",
            "#a\n}\nclass A {}",
            "#a\n\"s\"\nclass A {}",
            "#a\n)\nclass A {}",
            "#a\n<\nclass A {}",
            "#a\nis\nclass A {}",
            "#a\nelse\nclass A {}",
            "#a\n[1]\nclass A {}",
            "#a\n#!b\n5\nclass A {}",
            "#g(x)\n5\nclass A {}",
            "#a 5 class A {}",
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
        }
    }

    // A `{` starts a block or a map, which is an expression, so the run has
    // no owner and the expression stays in the module.
    #[test]
    fn test_attributes_before_a_block_or_map_are_dropped_with_a_diagnostic() {
        for (source, kind) in [
            ("#a\n{}\nclass A {}", "block"),
            ("#a {} class A {}", "block"),
            ("#a\n{ x }\nclass A {}", "block"),
            ("#a\n{\"x\": 1}\nclass A {}", "map"),
            ("#a\n{x: 1}\nclass A {}", "map"),
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
            assert_eq!(statement_kinds(&result), [kind, "class"], "{source:?}");
        }
    }

    // Neither an identifier nor a member keyword owns the run, so the run is
    // dropped with a diagnostic and the class after it keeps no attributes.
    #[test]
    fn test_attributes_before_an_identifier_or_member_keyword_are_dropped_with_a_diagnostic() {
        for source in [
            "#a\nfoo\nclass A {}",
            "#a\nmut x\nclass A {}",
            "#a\ntake\nclass A {}",
            "#a\nvolatile\nclass A {}",
            "#a\nfunc f\nclass A {}",
            "#a x\nclass A {}",
            "#g(a) x\nclass A {}",
            "#a\n#b = 1 x\nclass A {}",
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
        }
    }

    #[test]
    fn test_attributes_before_a_non_declaration_at_the_end_of_input_get_a_diagnostic() {
        for source in ["#a\n5", "#a\n\n\n5", "#g(x, y = 2)\n5"] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            assert_eq!(module_texts(source, &result), ["5"], "{source:?}");
        }
    }

    // A run with no declaration or statement after it gets no diagnostic.
    #[test]
    fn test_attributes_at_the_end_of_input_are_dropped_without_a_diagnostic() {
        for source in ["#a", "#a\n#b\n", "#g(x, y = 2)", "#a\n= 1"] {
            let result = parse(source);
            assert_clean(&result);
            assert!(result.module.is_empty(), "{source:?}");
        }

        let result = parse("class A {}\n#a");
        assert_clean(&result);
        assert_eq!(class_decls(&result).len(), 1);
    }

    // An identifier is a statement and `mut` is not, but neither owns the run.
    #[test]
    fn test_attributes_before_an_identifier_or_keyword_at_the_end_of_input_get_a_diagnostic() {
        for (source, texts) in [("#a\nfoo", vec!["foo"]), ("#a\nmut", vec![])] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            assert_eq!(module_texts(source, &result), texts, "{source:?}");
        }
    }

    #[test]
    fn test_text_after_an_attribute_drops_the_run_with_a_diagnostic() {
        for source in [
            "#b = 1 \"s\"\nclass A {}",
            "#b = 1, 2\nclass A {}",
            "#a = [1] 2\nclass A {}",
            "#a\n#b = 1 2\nclass A {}",
        ] {
            let result = parse(source);
            assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR], "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert!(decls[0].attributes.is_empty(), "{source:?}");
        }
    }

    // The label covers the last attribute of the run, without its `#`.
    #[test]
    fn test_the_orphan_diagnostic_points_at_the_last_attribute() {
        for (source, label) in [
            ("#a\n5", "a"),
            ("#!b\n5", "b"),
            ("#a\n#b\n5", "b"),
            ("#a\n#!b\n5", "b"),
            ("#a = 1\n\n5", "1"),
            ("#a = \"s\"\n5", "\"s\""),
            ("#a = [1, 2]\n5", "[1, 2]"),
            ("#g(x)\n5", "g(x)"),
            ("#g(x, y = 2)\n5", "g(x, y = 2)"),
            ("#a\n#b = 1 2\nclass A {}", "1"),
        ] {
            let result = parse(source);
            let labels: Vec<_> = result
                .diagnostics
                .iter()
                .map(|d| &source[d.labels[0].span.clone()])
                .collect();
            assert_eq!(labels, [label], "{source:?}");
        }
    }

    #[test]
    fn test_each_dropped_run_gets_its_own_diagnostic() {
        let source = "#a\n5\n#b\n6\nclass A {}";
        let result = parse(source);
        assert_eq!(
            messages(&result),
            [ORPHAN_ATTRIBUTE_ERROR, ORPHAN_ATTRIBUTE_ERROR]
        );
        let labels: Vec<_> = result
            .diagnostics
            .iter()
            .map(|d| &source[d.labels[0].span.clone()])
            .collect();
        assert_eq!(labels, ["a", "b"]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 1);
        assert!(decls[0].attributes.is_empty());
    }

    #[test]
    fn test_a_dropped_run_does_not_affect_later_classes() {
        let source = "#a\n#b = 1 2\nclass A {}\n#c\nclass B {}";
        let result = parse(source);
        assert_eq!(messages(&result), [ORPHAN_ATTRIBUTE_ERROR]);
        let decls = class_decls(&result);
        assert_eq!(decls.len(), 2);
        assert!(decls[0].attributes.is_empty());
        assert_eq!(attribute_names(source, decls[1]), ["c"]);
    }

    #[test]
    fn test_a_newline_may_separate_an_attribute_name_from_its_value_or_group() {
        for (source, shape) in [
            ("#a\n= 1\nclass A {}", "value"),
            ("#a\n\n\n= 1\nclass A {}", "value"),
            ("#a\n(x)\nclass A {}", "group(1)"),
            ("#a\n(x, y = 1)\nclass A {}", "group(2)"),
        ] {
            let result = parse(source);
            assert_clean(&result);
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(attribute_names(source, decls[0]), ["a"], "{source:?}");
            assert_eq!(
                body_shape(&decls[0].attributes[0].0.body),
                shape,
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_an_equals_sign_on_the_next_line_still_needs_a_value() {
        let source = "#a\n=\nclass A {}";
        assert_eq!(
            attribute_names_of_the_only_class(source, ATTRIBUTE_VALUE_ERROR),
            ["a"]
        );
    }

    #[test]
    fn test_earlier_attributes_survive_an_error_that_leaves_a_class_next() {
        for (source, message, names) in [
            ("#a\n#\nclass A {}", ATTRIBUTE_NAME_ERROR, vec!["a"]),
            (
                "#a\n#\n#c\nclass A {}",
                ATTRIBUTE_NAME_ERROR,
                vec!["a", "c"],
            ),
            ("#\n#c\nclass A {}", ATTRIBUTE_NAME_ERROR, vec!["c"]),
            (
                "#a\n#b =\nclass A {}",
                ATTRIBUTE_VALUE_ERROR,
                vec!["a", "b"],
            ),
            (
                "#a\n#g(a = )\nclass A {}",
                ATTRIBUTE_VALUE_ERROR,
                vec!["a", "g"],
            ),
            (
                "#a\n#b = (\nclass A {}",
                ATTRIBUTE_VALUE_ERROR,
                vec!["a", "b"],
            ),
            ("#a\n#b = [1\nclass A {}", LIST_ERROR, vec!["a", "b"]),
            (
                "#a\n#g(a = 1\nclass A {}",
                ATTRIBUTE_GROUP_ERROR,
                vec!["a", "g"],
            ),
            ("#a\n#g(\nclass A {}", ATTRIBUTE_GROUP_ERROR, vec!["a", "g"]),
            (
                "#a\n#g(a\nclass A {}",
                ATTRIBUTE_GROUP_ERROR,
                vec!["a", "g"],
            ),
        ] {
            assert_eq!(
                attribute_names_of_the_only_class(source, message),
                names,
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_earlier_attributes_are_dropped_by_an_error_that_leaves_another_token_next() {
        for (source, message) in [
            ("#a\n#g(a b)\nclass A {}", ATTRIBUTE_GROUP_ERROR),
            ("#a\n#g(= 1)\nclass A {}", ATTRIBUTE_GROUP_ERROR),
            ("#a\n#b\n#g(a b)\nclass A {}", ATTRIBUTE_GROUP_ERROR),
            ("#a\n#1\nclass A {}", ATTRIBUTE_NAME_ERROR),
            ("#a\n#=\nclass A {}", ATTRIBUTE_NAME_ERROR),
            ("#a\n#b = \"%(x)\"\nclass A {}", ATTRIBUTE_VALUE_ERROR),
        ] {
            assert!(
                attribute_names_of_the_only_class(source, message).is_empty(),
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_attributes_after_a_dropped_run_still_reach_the_class() {
        for source in ["#a\n#g(a b)\n#c\nclass A {}", "#g(a b)\n#c\nclass A {}"] {
            assert_eq!(
                attribute_names_of_the_only_class(source, ATTRIBUTE_GROUP_ERROR),
                ["c"],
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_a_broken_attribute_that_survives_keeps_only_what_was_parsed() {
        for (source, shape) in [
            ("#b =\nclass A {}", "flag"),
            ("#b = (\nclass A {}", "group(0)"),
            ("#b = [1\nclass A {}", "list(1)"),
            ("#g(a = )\nclass A {}", "group(0)"),
            ("#g(a = 1\nclass A {}", "group(1)"),
            ("#g(\nclass A {}", "group(0)"),
            ("#g(a\nclass A {}", "group(1)"),
        ] {
            let result = parse(source);
            assert!(!result.diagnostics.is_empty(), "{source:?}");
            let decls = class_decls(&result);
            assert_eq!(decls.len(), 1, "{source:?}");
            assert_eq!(decls[0].attributes.len(), 1, "{source:?}");
            assert_eq!(
                body_shape(&decls[0].attributes[0].0.body),
                shape,
                "{source:?}"
            );
        }
    }

    #[test]
    fn test_a_class_keyword_as_an_attribute_value_swallows_the_next_class() {
        for source in ["#b = class\nclass A {}", "#a\n#b = class\nclass A {}"] {
            let result = parse(source);
            assert_eq!(
                messages(&result),
                vec![ATTRIBUTE_VALUE_ERROR, "expected class name"],
                "{source:?}"
            );
            assert_eq!(statement_kinds(&result), ["expr", "block"], "{source:?}");
            assert_eq!(module_texts(source, &result)[0], "A", "{source:?}");
        }

        // The `A` and the `{}` after the swallowed word are an expression
        // statement and an empty block statement.
        let source = "#a\n#b = foreign\nclass A {}";
        let result = parse(source);
        assert_eq!(messages(&result)[0], ATTRIBUTE_VALUE_ERROR);
        assert_eq!(statement_kinds(&result), ["expr", "block"]);
        assert_eq!(module_texts(source, &result)[0], "A");
    }

    // A class that ends at a missing `{` or `}` ends after the newlines the
    // parser skipped looking for it.
    #[test]
    fn test_an_attributed_class_span_includes_the_newlines_skipped_before_a_missing_brace() {
        for (source, expected) in [
            (
                "#a\nclass A\nclass B {}",
                vec!["#a\nclass A\n", "class B {}"],
            ),
            (
                "#a\nclass A\n\n\nclass B {}",
                vec!["#a\nclass A\n\n\n", "class B {}"],
            ),
            (
                "#a\nclass A {\n\n#b\nclass B {}",
                vec!["#a\nclass A {\n\n", "#b\nclass B {}"],
            ),
            ("#a\nclass A\n", vec!["#a\nclass A\n"]),
        ] {
            let result = parse(source);
            assert_eq!(module_texts(source, &result), expected, "{source:?}");
        }
    }
}
