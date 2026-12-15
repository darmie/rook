use std::char;

use logos::Logos;

use rook_common::Span;
use rook_diagnostics::Diagnostic;

/// Token types
#[derive(Logos, Debug, Clone, PartialEq)]
#[logos(skip r"[ \t\r]+")]
pub enum Token {
    #[token("(")]
    LeftParen,
    #[token(")")]
    RightParen,
    #[token("[")]
    LeftBracket,
    #[token("]")]
    RightBracket,
    #[token("{")]
    LeftBrace,
    #[token("}")]
    RightBrace,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    #[token(";")]
    Semicolon,
    #[token("#")]
    Hash,
    #[token("#!")]
    HashBang,
    #[token("?")]
    Question,

    #[token("...")]
    DotDotDot,
    #[token("..")]
    DotDot,
    #[token(".")]
    Dot,
    // -- Compound assignment operators
    #[token("<<=")]
    LtLtEq,
    #[token(">>=")]
    GtGtEq,
    #[token("+=")]
    PlusEq,
    #[token("-=")]
    MinusEq,
    #[token("*=")]
    StarEq,
    #[token("/=")]
    SlashEq,
    #[token("%=")]
    PercentEq,
    #[token("&=")]
    AmpEq,
    #[token("|=")]
    PipeEq,
    #[token("^=")]
    CaretEq,

    // -- Comparison operators
    #[token("<<")]
    LtLt,
    #[token(">>")]
    GtGt,
    #[token("==")]
    EqEq,
    #[token("!=")]
    BangEq,
    #[token("<=")]
    LtEq,
    #[token(">=")]
    GtEq,
    #[token("&&")]
    AmpAmp,
    #[token("||")]
    PipePipe,

    // -- Arithmetic operators
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("%")]
    Percent,
    #[token("<")]
    Lt,
    #[token(">")]
    Gt,
    #[token("=")]
    Eq,
    #[token("!")]
    Bang,
    #[token("~")]
    Tilde,
    #[token("&")]
    Amp,
    #[token("|")]
    Pipe,
    #[token("^")]
    Caret,

    // -- Keywords
    #[token("as")]
    As,
    #[token("break")]
    Break,
    #[token("class")]
    Class,
    #[token("construct")]
    Construct,
    #[token("continue")]
    Continue,
    #[token("else")]
    Else,
    #[token("false")]
    False,
    #[token("for")]
    For,
    #[token("foreign")]
    Foreign,
    #[token("volatile")]
    Volatile,
    #[token("unsafe")]
    Unsafe,
    #[token("if")]
    If,
    #[token("import")]
    Import,
    #[token("in")]
    In,
    #[token("is")]
    Is,
    #[token("null")]
    Null,
    #[token("return")]
    Return,
    #[token("static")]
    Static,
    #[token("super")]
    Super,
    #[token("this")]
    This,
    #[token("true")]
    True,
    #[token("var")]
    Var,
    #[token("while")]
    While,

    #[token("func")]
    Function,

    // -- Literals
    /// Number: integer, float, hex, scientific notation.
    #[allow(clippy::duplicated_attributes)]
    #[regex(r"0[xX][0-9a-fA-F]+", priority = 3)]
    #[regex(r"[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?", priority = 2)]
    Number,

    // -- Identifiers
    /// Static field: `__name`
    #[regex(r"__[a-zA-Z_][a-zA-Z0-9_]*", priority = 4)]
    StaticField,

    /// Instance field: `_name` (single underscore + at least one more char)
    #[regex(r"_[a-zA-Z][a-zA-Z0-9_]*", priority = 3)]
    Field,

    /// Identifier (also matches keywords, but logos prioritizes exact tokens).
    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*")]
    Ident,

    // -- Newlines -----------------------------------------------------------
    #[token("\n")]
    Newline,

    // -- Tokens produced by custom lexing (not by logos directly) ------------
    /// String literal (simple, no interpolation).
    StringLit,

    /// Start of an interpolation segment: the string part before `%(`.
    InterpolationStart,

    /// End of an interpolation segment: the string part after `)`.
    InterpolationEnd,

    /// Middle of interpolation: string part between `)` and next `%(`.
    InterpolationMid,

    /// Raw string `"""..."""`.
    RawString,

    /// Line comment (skipped, not emitted).
    LineComment,

    /// Block comment (skipped, not emitted).
    BlockComment,

    /// An error token for unrecognized input.
    Error,
}

/// A lexeme is a token with its span and the original text.
#[derive(Debug, Clone)]
pub struct Lexeme {
    token: Token,
    span: Span,
    text: String,
}

#[derive(Debug, Clone)]
pub enum DocKind {
    // Inline comments
    Declaration,
    // Module level comments
    Module,
}

#[derive(Debug, Clone)]
pub struct Docs {
    pub docs: String,
    pub span: Span,
    pub kind: DocKind,
}

pub fn module_docs(docs: &[Docs]) -> String {
    docs.iter()
        .filter(|doc| matches!(doc.kind, DocKind::Module))
        .map(|doc| doc.docs.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn lex(source: &str) -> (Vec<Lexeme>, Vec<Docs>, Vec<Diagnostic>) {
    let mut lexemes = Vec::new();
    let mut docs = Vec::new();
    let mut diagnostics = Vec::new();
    let bytes = source.as_bytes();
    let mut pos = 0;

    while pos < source.len() {
        // skip whitespace
        if bytes[pos] == b' ' || bytes[pos] == b'\t' || bytes[pos] == b'\r' {
            pos += 1;
            continue;
        }

        // Handle newlines explicitly to ensure they are captured as tokens
        if bytes[pos] == b'\n' {
            let span = pos..pos + 1;
            lexemes.push(Lexeme {
                token: Token::Newline,
                span: span.clone(),
                text: source[span].to_string(),
            });
            pos += 1;
            continue;
        }

        // Skip comments and capture them as docs
        {
            // Extract Module and Declaration comments
            if pos + 1 < source.len() && &source[pos..pos + 2] == "//" {
                // Line comment
                let start = pos;
                let mut marker = 0;
                let kind = if pos + 3 < source.len() && &source[pos..pos + 3] == "///" {
                    pos += 3;
                    marker = if bytes[pos] != b' ' { pos } else { pos + 1 };
                    DocKind::Declaration
                } else if pos + 3 < source.len() && &source[pos..pos + 3] == "//!" {
                    pos += 3;
                    marker = if bytes[pos] != b' ' { pos } else { pos + 1 };
                    DocKind::Module
                } else {
                    pos += 2;
                    marker = if bytes[pos] != b' ' { pos } else { pos + 1 };
                    DocKind::Declaration
                };

                while pos < source.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
                let span = start..pos;

                docs.push(Docs {
                    span: span.clone(),
                    docs: source[marker..pos].to_string(),
                    kind: kind,
                });
                continue;
            }

            // Block comments (with nesting support)
            if pos + 1 < source.len() && &source[pos..pos + 2] == "/*" {
                let start = pos;
                pos += 2; // consume the opening "/*"
                let mut marker = pos + 1; // start of the comment content
                let mut depth = 1;

                marker = if bytes[marker] != b' ' {
                    marker
                } else {
                    marker + 1
                };

                while pos + 1 < source.len() && depth > 0 {
                    if &source[pos..pos + 2] == "/*" {
                        depth += 1;
                        pos += 2;
                    } else if &source[pos..pos + 2] == "*/" {
                        depth -= 1;
                        pos += 2;
                    } else {
                        pos += 1;
                    }
                }

                let span = start..pos;

                if depth > 0 {
                    diagnostics.push(
                        Diagnostic::error("Unterminated block comment")
                            .with_label(start..pos, "comment starts here"),
                    );
                }

                docs.push(Docs {
                    span: span.clone(),
                    docs: source[marker..pos].to_string(),
                    kind: DocKind::Declaration,
                });
                continue;
            }
        }

        // Handle string literals and interpolation
        if bytes[pos] == b'"' {
            // Handle raw string literals
            if pos + 2 < source.len() && &source[pos..pos + 3] == "\"\"\"" {
                let start = pos;

                pos += 3; // consume the opening triple quotes

                let marker = pos; // start of the string content

                let end = loop {
                    if pos + 2 < source.len() && &source[pos..pos + 3] == "\"\"\"" {
                        pos += 3;
                        break pos - 3;
                    }
                    if pos >= source.len() {
                        diagnostics.push(
                            Diagnostic::error("Unterminated raw string literal")
                                .with_label(start..pos, "raw string starts here"),
                        );

                        break pos;
                    }

                    pos += 1;
                };

                let span = marker..end;
                lexemes.push(Lexeme {
                    token: Token::RawString,
                    span: span.clone(),
                    text: source[span].trim().to_string(),
                });

                continue;
            }

            // Regular string (may contain interpolation)
            lex_string(source, &mut pos, &mut lexemes, &mut diagnostics);

            continue;
        }

        let remaining = &source[pos..];
        let mut lexer = Token::lexer(remaining);

        if let Some(token) = lexer.next() {
            let logo_span = lexer.span();
            let text = remaining[logo_span.clone()].to_string();
            let start = pos + logo_span.start;
            let end = pos + logo_span.end;
            let span = start..end;

            if let Ok(token) = token {
                lexemes.push(Lexeme { token, span, text });
            }

            pos = end;
        }
    }

    (lexemes, docs, diagnostics)
}

/// Lex a string literal, handling escape sequences and
/// `%(expr)` interpolation
fn lex_string(
    source: &str,
    pos: &mut usize,
    lexemes: &mut Vec<Lexeme>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let bytes = source.as_bytes();
    let start = *pos;
    *pos += 1; // consume the opening quote
    let mut buf = String::new();
    let mut has_interpolation = false;

    loop {
        if *pos >= source.len() {
            diagnostics.push(
                Diagnostic::error("Unterminated string literal")
                    .with_label(start..*pos, "string starts here"),
            );
            break;
        }

        let char = bytes[*pos];

        if char == b'"' {
            *pos += 1; // consume the closing quote
            break;
        }

        if char == b'\\' {
            *pos += 1; // consume the backslash
            if *pos >= source.len() {
                diagnostics.push(
                    Diagnostic::error("Unterminated escape sequence")
                        .with_label(*pos - 1..*pos, "string starts here"),
                );
                break;
            }
            let esc = bytes[*pos];
            match esc {
                b'"' => buf.push('"'),
                b'\\' => buf.push('\\'),
                b'%' => buf.push('%'),
                b'0' => buf.push('\0'),
                b'a' => buf.push('\x07'),
                b'b' => buf.push('\x08'),
                b'e' => buf.push('\x1b'),
                b'f' => buf.push('\x0c'),
                b'n' => buf.push('\n'),
                b'r' => buf.push('\r'),
                b't' => buf.push('\t'),
                b'v' => buf.push('\x0b'),
                b'x' => {
                    if let Some(c) = lex_hex_escape(source, pos, 2) {
                        buf.push(c);
                    } else {
                        diagnostics.push(
                            Diagnostic::error("invalid unicode escape")
                                .with_label(*pos - 1..*pos + 4, "here"),
                        );
                    }
                }
                b'u' => match lex_unicode_escape(source, pos) {
                    Err(d) => diagnostics.push(d),
                    Ok(c) => buf.push(c),
                },
                b'U' => {
                    if let Some(c) = lex_hex_escape(source, pos, 8) {
                        buf.push(c);
                    } else {
                        diagnostics.push(
                            Diagnostic::error("invalid unicode escape")
                                .with_label(*pos - 1..*pos + 8, "here"),
                        );
                    }
                }
                _ => {
                    diagnostics.push(
                        Diagnostic::error(format!("unknown escape sequence '\\{}'", esc as char))
                            .with_label(*pos - 1..*pos + 1, "here"),
                    );
                    buf.push(esc as char);
                }
            }
            *pos += 1; // consume the escaped character
            continue;
        }

        // Interpolation: `%(`
        if char == b'%' && *pos + 1 < source.len() && bytes[*pos + 1] == b'(' {
            // Emit the string part before interpolation
            let seg_token = if !has_interpolation {
                Token::InterpolationStart
            } else {
                Token::InterpolationMid
            };
            has_interpolation = true;
            lexemes.push(Lexeme {
                token: seg_token,
                span: start..*pos + 2,
                text: std::mem::take(&mut buf),
            });
            *pos += 2; // consume `%(`

            // Lex the interpolated expression tokens until matching `)`
            let mut paren_depth = 1;
            while *pos < source.len() && paren_depth > 0 {
                // skip whitespace
                if bytes[*pos] == b' ' || bytes[*pos] == b'\t' || bytes[*pos] == b'\r' {
                    *pos += 1;
                    continue;
                }

                if bytes[*pos] == b'\n' {
                    lexemes.push(Lexeme {
                        token: Token::Newline,
                        span: *pos..*pos + 1,
                        text: "\n".into(),
                    });
                    *pos += 1;
                    continue;
                }

                if bytes[*pos] == b'"' {
                    // Nested string inside interpolation
                    lex_string(source, pos, lexemes, diagnostics);
                    continue;
                }

                let remaining = &source[*pos..];
                let mut inner_lexer = Token::lexer(remaining);
                if let Some(result) = inner_lexer.next() {
                    let span = inner_lexer.span();
                    let text = &remaining[span.clone()];
                    let abs_start = *pos + span.start;
                    let abs_end = *pos + span.end;

                    match result {
                        Ok(tok) => {
                            match tok {
                                Token::LeftParen => paren_depth += 1,
                                Token::RightParen => {
                                    paren_depth -= 1;
                                    if paren_depth == 0 {
                                        *pos = abs_end;
                                        break;
                                    }
                                }
                                _ => {}
                            }
                            lexemes.push(Lexeme {
                                token: tok,
                                span: abs_start..abs_end,
                                text: text.to_string(),
                            });
                        }
                        Err(()) => {
                            lexemes.push(Lexeme {
                                token: Token::Error,
                                span: abs_start..abs_end,
                                text: text.to_string(),
                            });
                        }
                    }
                    *pos = abs_end;
                } else {
                    *pos += 1;
                }
            }

            if paren_depth > 0 {
                diagnostics.push(
                    Diagnostic::error("unterminated string interpolation")
                        .with_label(start..*pos, "interpolation starts here"),
                );

                return;
            }

            // continue parsing the rest of the string
            continue;
        }

        let rest = &source[*pos..];
        let char = rest
            .chars()
            .next()
            .expect("byte at *pos implies at least one char");
        buf.push(char);
        *pos += char.len_utf8();
    }

    if has_interpolation {
        lexemes.push(Lexeme {
            token: Token::InterpolationEnd,
            span: start..*pos,
            text: buf,
        });
    } else {
        lexemes.push(Lexeme {
            token: Token::StringLit,
            span: start..*pos,
            text: buf,
        });
    }
}

/// Read `count` hex digits at `*pos + 1` and return the character.
fn lex_hex_escape(source: &str, pos: &mut usize, count: usize) -> Option<char> {
    let start = *pos + 1;
    let end = start + count;
    if end > source.len() {
        return None;
    }
    let hex = &source[start..end];
    let code = u32::from_str_radix(hex, 16).ok()?;
    *pos += count; // advance past the hex digits (caller will +1 more)
    char::from_u32(code)
}

fn lex_unicode_escape(source: &str, pos: &mut usize) -> Result<char, Diagnostic> {
    let bytes = source.as_bytes();
    let backslash = *pos - 1;
    *pos += 1; // consume `u`

    if bytes.get(*pos) != Some(&b'{') {
        *pos -= 1;
        return Err(Diagnostic::error("Invalid unicode escape")
            .with_label(backslash..*pos + 1, "missing '{'"));
    }

    let start = *pos + 1;

    while *pos < source.len() && (bytes[*pos] != b'}' && bytes[*pos] != b'"') {
        *pos += 1;
    }

    if bytes.get(*pos) != Some(&b'}') {
        *pos -= 1;
        return Err(Diagnostic::error("Unterminated unicode escape")
            .with_label(backslash..*pos + 1, "invalid unicode escape"));
    }

    let hex = &source[start..*pos];
    
    let code = if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    };

    code.and_then(char::from_u32).ok_or_else(|| {
        Diagnostic::error("Invalid unicode").with_label(backslash..*pos, "not a Unicode character")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex_tokens(source: &str) -> Vec<Token> {
        let (lexemes, _docs, errors) = lex(source);
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
        lexemes.iter().map(|l| l.token.clone()).collect()
    }

    fn lex_texts(source: &str) -> Vec<String> {
        let (lexemes, _, _) = lex(source);
        lexemes.iter().map(|l| l.text.clone()).collect()
    }

    #[test]
    fn test_line_comment() {
        let (lexemes, docs, _) = lex("// This is a comment\nvar x = 5");
        assert_eq!(lexemes.len(), 5);
        assert_eq!(docs.len(), 1);
    }

    #[test]
    fn test_decl_comment() {
        let (lexemes, docs, _) = lex("/// This is a declaration comment\nvar x = 5");
        assert_eq!(docs.len(), 1);
        assert_eq!(lexemes.len(), 5);
    }

    #[test]
    fn test_module_comment() {
        let (_, docs, _) =
            lex("//! This is a module comment\n//! This is the next line of the module comment");
        assert_eq!(docs.len(), 2);
        assert_eq!(
            module_docs(&docs),
            "This is a module comment\nThis is the next line of the module comment"
        );
    }

    #[test]
    fn test_block_comment() {
        let (_lexemes, docs, _) = lex("/* This is a block comment */\nvar x = 5");
        assert_eq!(docs.len(), 1);
    }

    #[test]
    fn test_block_comment_multiline() {
        let (_lexemes, docs, _) =
            lex("/* This is a block comment\nthat spans multiple lines */\nvar x = 5");
        assert_eq!(docs.len(), 1);
    }

    #[test]
    fn test_block_comment_nested() {
        let (_lexemes, docs, _) =
            lex("/* This is a block comment /* nested */ that spans multiple lines */\nvar x = 5");
        assert_eq!(docs.len(), 1);
    }

    #[test]
    fn test_block_comment_unterminated() {
        let (_lexemes, docs, diagnostics) = lex("/* This is an untermin
ated block comment\nvar x = 5");
        assert_eq!(docs.len(), 1);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].message, "Unterminated block comment");
    }

    #[test]
    fn test_raw_string() {
        let (lexemes, _, _) = lex(r#"
        """This is a raw string literal"""
        "#);
        assert_eq!(lexemes.len(), 3);
        assert_eq!(lexemes[1].token, Token::RawString);
        assert_eq!(lexemes[1].text, "This is a raw string literal");
    }

    #[test]
    fn test_raw_strings() {
        let (lexemes, _docs, errors) = lex(r#""""raw\nstring""""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes[0].token, Token::RawString);
        assert_eq!(lexemes[0].text, r"raw\nstring");
    }

    #[test]
    fn test_raw_string_with_new_lines() {
        let (lexemes, _, _) = lex(r#"
"""
This is a raw string literal
"""
            "#);
        assert_eq!(lexemes.len(), 3);
        assert_eq!(lexemes[1].token, Token::RawString);
        assert_eq!(lexemes[1].text, "This is a raw string literal");
    }

    #[test]
    fn test_single_char_tokens() {
        let tokens = lex_tokens("( ) [ ] { } , . : # ? ~ + - * / % < > = ! & | ^");
        assert_eq!(
            tokens,
            vec![
                Token::LeftParen,
                Token::RightParen,
                Token::LeftBracket,
                Token::RightBracket,
                Token::LeftBrace,
                Token::RightBrace,
                Token::Comma,
                Token::Dot,
                Token::Colon,
                Token::Hash,
                Token::Question,
                Token::Tilde,
                Token::Plus,
                Token::Minus,
                Token::Star,
                Token::Slash,
                Token::Percent,
                Token::Lt,
                Token::Gt,
                Token::Eq,
                Token::Bang,
                Token::Amp,
                Token::Pipe,
                Token::Caret,
            ]
        );
    }

    #[test]
    fn test_two_char_tokens() {
        let tokens = lex_tokens("== != <= >= << >> || && .. ...");
        assert_eq!(
            tokens,
            vec![
                Token::EqEq,
                Token::BangEq,
                Token::LtEq,
                Token::GtEq,
                Token::LtLt,
                Token::GtGt,
                Token::PipePipe,
                Token::AmpAmp,
                Token::DotDot,
                Token::DotDotDot,
            ]
        );
    }

    #[test]
    fn test_compound_assignment() {
        let tokens = lex_tokens("+= -= *= /= %= &= |= ^= <<= >>=");
        assert_eq!(
            tokens,
            vec![
                Token::PlusEq,
                Token::MinusEq,
                Token::StarEq,
                Token::SlashEq,
                Token::PercentEq,
                Token::AmpEq,
                Token::PipeEq,
                Token::CaretEq,
                Token::LtLtEq,
                Token::GtGtEq,
            ]
        );
    }

    #[test]
    fn test_keywords() {
        let tokens = lex_tokens(
            "as break class construct continue else false for foreign if import in is null return static super this true var while",
        );
        assert_eq!(
            tokens,
            vec![
                Token::As,
                Token::Break,
                Token::Class,
                Token::Construct,
                Token::Continue,
                Token::Else,
                Token::False,
                Token::For,
                Token::Foreign,
                Token::If,
                Token::Import,
                Token::In,
                Token::Is,
                Token::Null,
                Token::Return,
                Token::Static,
                Token::Super,
                Token::This,
                Token::True,
                Token::Var,
                Token::While,
            ]
        );
    }

    #[test]
    fn test_identifiers() {
        let tokens = lex_tokens("foo bar123 camelCase PascalCase _x");
        assert_eq!(
            tokens,
            vec![
                Token::Ident,
                Token::Ident,
                Token::Ident,
                Token::Ident,
                Token::Field
            ]
        );
    }

    #[test]
    fn test_fields() {
        let tokens = lex_tokens("_field __staticField");
        assert_eq!(tokens, vec![Token::Field, Token::StaticField]);
    }

    #[test]
    fn test_numbers_integer() {
        let tokens = lex_tokens("0 1 42 1000000");
        assert_eq!(tokens, vec![Token::Number; 4]);
        let texts = lex_texts("0 1 42 1000000");
        assert_eq!(texts, vec!["0", "1", "42", "1000000"]);
    }

    #[test]
    fn test_numbers_float() {
        let texts = lex_texts("3.14 0.5");
        assert_eq!(texts, vec!["3.14", "0.5"]);
    }

    #[test]
    fn test_numbers_hex() {
        let texts = lex_texts("0xff 0xDEADBEEF 0X1A");
        assert_eq!(texts, vec!["0xff", "0xDEADBEEF", "0X1A"]);
    }

    #[test]
    fn test_numbers_scientific() {
        let texts = lex_texts("1e5 1.5e-3 2E+10");
        assert_eq!(texts, vec!["1e5", "1.5e-3", "2E+10"]);
    }

    #[test]
    fn test_regular_string() {
        let source = r#""hello" "" "with spaces""#;
        let (lexemes, _docs, errors) = lex(&source);
        assert!(errors.is_empty());
        let texts: Vec<_> = lexemes.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["hello", "", "with spaces"]);
        assert!(lexemes.iter().all(|l| l.token == Token::StringLit));
    }

    #[test]
    fn test_strings_escapes() {
        let (lexemes, _docs, errors) = lex(r#""\n\t\r\\\"\0\a\b\e\f\v\%""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes[0].text, "\n\t\r\\\"\0\x07\x08\x1b\x0c\x0b%");
    }

    #[test]
    fn test_strings_hex_escape() {
        let (lexemes, _docs, errors) = lex(r#""\x41\x42""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes[0].text, "AB");
    }

    #[test]
    fn test_strings_unicode_escape() {
        let source = r#""\u{0041}\u{00e9}""#;
        let (lexemes, _docs, errors) = lex(source);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(lexemes[0].text, "A\u{e9}");
    }

    #[test]
    fn test_strings_unicode_escape_error() {
        let sources = [r#""\u{0041""#, r#""\u{""#];
        for source in sources {
            let (_, _docs, errors) = lex(source);
            for error in &errors {
                error.eprint(source);
            }
            assert!(!errors.is_empty());
            assert!(errors[0].message.contains("Unterminated unicode escape"));
        }
    }

    #[test]
    fn test_unterminated_string_unicode_escape_error() {
        let sources = [r#""\u"#, r#""\u41"#];
        for source in sources {
            let (_, _docs, errors) = lex(source);

            for error in &errors {
                error.eprint(source);
            }
            assert!(!errors.is_empty());
            assert!(errors[0].message.contains("Invalid unicode escape"));
            assert!(errors[1].message.contains("Unterminated string literal"));
        }
    }

    #[test]
    fn test_strings_interpolation() {
        let (lexemes, _docs, errors) = lex(r#""a %(b) c""#);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let tokens: Vec<_> = lexemes.iter().map(|l| &l.token).collect();
        assert_eq!(
            tokens,
            vec![
                &Token::InterpolationStart,
                &Token::Ident,
                &Token::InterpolationEnd,
            ]
        );
        assert_eq!(lexemes[0].text, "a ");
        assert_eq!(lexemes[1].text, "b");
        assert_eq!(lexemes[2].text, " c");
    }

    #[test]
    fn test_strings_nested_interpolation() {
        let (lexemes, _docs, errors) = lex(r#""a %(b + "c %(d) e") f""#);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        // Should produce: InterpStart("a "), Ident(b), Plus, InterpStart("c "), Ident(d), InterpEnd(" e"), InterpEnd(" f")
        let tokens: Vec<_> = lexemes.iter().map(|l| &l.token).collect();
        assert!(tokens.contains(&&Token::InterpolationStart));
        assert!(tokens.contains(&&Token::Ident));
        assert!(tokens.contains(&&Token::Plus));
    }

    #[test]
    fn test_strings_multiple_interpolation() {
        // "%(x) and %(y)" should produce:
        // InterpolationStart(""), Ident(x), InterpolationMid(" and "), Ident(y), InterpolationEnd("")
        let (lexemes, _docs, errors) = lex(r#""%(x) and %(y)""#);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let tokens: Vec<_> = lexemes.iter().map(|l| &l.token).collect();
        assert_eq!(
            tokens,
            vec![
                &Token::InterpolationStart,
                &Token::Ident,
                &Token::InterpolationMid,
                &Token::Ident,
                &Token::InterpolationEnd,
            ]
        );
        assert_eq!(lexemes[0].text, "");
        assert_eq!(lexemes[1].text, "x");
        assert_eq!(lexemes[2].text, " and ");
        assert_eq!(lexemes[3].text, "y");
        assert_eq!(lexemes[4].text, "");
    }

    #[test]
    fn test_strings_triple_interpolation() {
        // "%(a)%(b)%(c)" — three consecutive interpolations
        let (lexemes, _docs, errors) = lex(r#""%(a)%(b)%(c)""#);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let tokens: Vec<_> = lexemes.iter().map(|l| &l.token).collect();
        assert_eq!(
            tokens,
            vec![
                &Token::InterpolationStart,
                &Token::Ident,
                &Token::InterpolationMid,
                &Token::Ident,
                &Token::InterpolationMid,
                &Token::Ident,
                &Token::InterpolationEnd,
            ]
        );
    }

    #[test]
    fn test_newlines_significant() {
        let tokens = lex_tokens("a\nb\nc");
        assert_eq!(
            tokens,
            vec![
                Token::Ident,
                Token::Newline,
                Token::Ident,
                Token::Newline,
                Token::Ident,
            ]
        );
    }

    #[test]
    fn test_whitespace_skipped() {
        let tokens = lex_tokens("  a  \t  b  ");
        assert_eq!(tokens, vec![Token::Ident, Token::Ident]);
    }

    #[test]
    fn test_spans_correct() {
        let (lexemes, _, _) = lex("var x = 42");
        assert_eq!(lexemes[0].span, 0..3); // var
        assert_eq!(lexemes[1].span, 4..5); // x
        assert_eq!(lexemes[2].span, 6..7); // =
        assert_eq!(lexemes[3].span, 8..10); // 42
    }

    #[test]
    fn test_complete_program() {
        let source = r#"class Greeter {
  construct new(name) {
    _name = name
  }
  greet() {
    System.print("Hello, %(_name)!")
  }
}"#;
        let (lexemes, _docs, errors) = lex(source);
        assert!(errors.is_empty(), "errors: {:?}", errors);
        // Just verify it produces tokens without errors
        assert!(lexemes.len() > 10);
        // First token should be `class`
        assert_eq!(lexemes[0].token, Token::Class);
    }

    #[test]
    fn test_unterminated_string_error() {
        let (_, _docs, errors) = lex(r#""hello"#);
        errors[0].eprint(r#""hello"#);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("Unterminated"));
    }

    #[test]
    fn test_unterminated_block_comment_error() {
        let (_, _docs, errors) = lex("/* no end");
        errors[0].eprint(r#"/* no end"#);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("Unterminated"));
    }

    #[test]
    fn test_func_declaration() {
        let tokens = lex_tokens("func area(r: Num) { r * r }");
        assert_eq!(
            tokens,
            vec![
                Token::Function,
                Token::Ident,
                Token::LeftParen,
                Token::Ident,
                Token::Colon,
                Token::Ident,
                Token::RightParen,
                Token::LeftBrace,
                Token::Ident,
                Token::Star,
                Token::Ident,
                Token::RightBrace,
            ]
        );
    }

    #[test]
    fn test_unsafe_func() {
        let tokens = lex_tokens("unsafe func putc(uart: Ptr<Uart>, c: U8) {}");
        assert_eq!(
            tokens,
            vec![
                Token::Unsafe,
                Token::Function,
                Token::Ident,
                Token::LeftParen,
                Token::Ident,
                Token::Colon,
                Token::Ident,
                Token::Lt,
                Token::Ident,
                Token::Gt,
                Token::Comma,
                Token::Ident,
                Token::Colon,
                Token::Ident,
                Token::RightParen,
                Token::LeftBrace,
                Token::RightBrace,
            ]
        );
    }

    #[test]
    fn test_unsafe_block() {
        let tokens = lex_tokens("var b = unsafe { p.read() }");
        assert_eq!(
            tokens,
            vec![
                Token::Var,
                Token::Ident,
                Token::Eq,
                Token::Unsafe,
                Token::LeftBrace,
                Token::Ident,
                Token::Dot,
                Token::Ident,
                Token::LeftParen,
                Token::RightParen,
                Token::RightBrace,
            ]
        );
    }

    #[test]
    fn test_volatile_fields() {
        let tokens = lex_tokens("volatile var data: U32\nvolatile var status: U32");
        assert_eq!(
            tokens,
            vec![
                Token::Volatile,
                Token::Var,
                Token::Ident,
                Token::Colon,
                Token::Ident,
                Token::Newline,
                Token::Volatile,
                Token::Var,
                Token::Ident,
                Token::Colon,
                Token::Ident,
            ]
        );
    }

    #[test]
    fn test_volatile_foreign_func() {
        let tokens = lex_tokens("volatile foreign func readCycleCounter()");
        assert_eq!(
            tokens,
            vec![
                Token::Volatile,
                Token::Foreign,
                Token::Function,
                Token::Ident,
                Token::LeftParen,
                Token::RightParen,
            ]
        );
    }

    #[test]
    fn test_keyword_lookalikes_are_identifiers() {
        let tokens = lex_tokens("funcs unsafely volatile_ Unsafe _func");
        assert_eq!(
            tokens,
            vec![
                Token::Ident,
                Token::Ident,
                Token::Ident,
                Token::Ident,
                Token::Field,
            ]
        );
    }

    #[test]
    fn test_keywords_in_strings_and_comments() {
        let tokens = lex_tokens(r#""unsafe func" // volatile"#);
        assert_eq!(tokens, vec![Token::StringLit]);
    }

    #[test]
    fn test_func_result_type() {
        let tokens = lex_tokens("func halt(): Never {}");
        assert_eq!(
            tokens,
            vec![
                Token::Function,
                Token::Ident,
                Token::LeftParen,
                Token::RightParen,
                Token::Colon,
                Token::Ident,
                Token::LeftBrace,
                Token::RightBrace,
            ]
        );
    }

    #[test]
    fn test_freestanding_attribute() {
        let tokens = lex_tokens("#entry\nfunc start(): Never {}");
        assert_eq!(
            tokens,
            vec![
                Token::Hash,
                Token::Ident,
                Token::Newline,
                Token::Function,
                Token::Ident,
                Token::LeftParen,
                Token::RightParen,
                Token::Colon,
                Token::Ident,
                Token::LeftBrace,
                Token::RightBrace,
            ]
        );
    }
}
