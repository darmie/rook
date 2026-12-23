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
    #[token("protocol")]
    Protocol,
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
    #[token("let")]
    Let,
    #[token("while")]
    While,
    #[token("take")]
    Take,
    #[token("mut")]
    Mut,
    #[token("view")]
    View,
    #[token("func")]
    Function,
    #[token("Func")]
    FuncType,
    #[token("Block")]
    Block,
    #[token("Never")]
    Never,
    #[token("Self")]
    SelfType,
    #[token("deinit")]
    Deinit,
    #[token("from")]
    From,
    #[token("with")]
    With,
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
    pub token: Token,
    pub span: Span,
    pub text: String,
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
            if pos + 1 < source.len() && &bytes[pos..pos + 2] == b"//".as_slice() {
                // Line comment
                let start = pos;
                let mut marker = 0;
                let kind = if pos + 3 < source.len() && &bytes[pos..pos + 3] == b"///".as_slice() {
                    pos += 3;
                    marker = if bytes[pos] != b' ' { pos } else { pos + 1 };
                    DocKind::Declaration
                } else if pos + 3 < source.len() && &bytes[pos..pos + 3] == b"//!".as_slice() {
                    pos += 3;
                    marker = if bytes[pos] != b' ' { pos } else { pos + 1 };
                    DocKind::Module
                } else {
                    pos += 2;
                    marker = if bytes.get(pos) != Some(&b' ') {
                        pos
                    } else {
                        (pos + 1).min(source.len())
                    };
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
            if pos + 1 < source.len() && &bytes[pos..pos + 2] == b"/*".as_slice() {
                let start = pos;
                pos += 2; // consume the opening "/*"
                let mut marker = pos; // start of the comment content
                let mut depth = 1;

                marker = if bytes.get(marker) != Some(&b' ') {
                    marker
                } else {
                    (marker + 1).min(source.len())
                };

                while pos + 1 < source.len() && depth > 0 {
                    if &bytes[pos..pos + 2] == b"/*".as_slice() {
                        depth += 1;
                        pos += 2;
                    } else if &bytes[pos..pos + 2] == b"*/".as_slice() {
                        depth -= 1;
                        pos += 2;
                    } else {
                        pos += 1;
                    }
                }

                let span = start..pos;

                if depth > 0 {
                    pos = source.len();
                    diagnostics.push(
                        Diagnostic::error("Unterminated block comment")
                            .with_label(start..pos, "comment starts here"),
                    );
                }

                let end = if depth == 0 { pos - 2 } else { pos };

                docs.push(Docs {
                    span: span.clone(),
                    docs: source[marker.min(end)..end].to_string(),
                    kind: DocKind::Declaration,
                });
                continue;
            }
        }

        // Handle string literals and interpolation
        if bytes[pos] == b'"' {
            // Handle raw string literals
            if pos + 2 < source.len() && &bytes[pos..pos + 3] == b"\"\"\"".as_slice() {
                let start = pos;

                pos += 3; // consume the opening triple quotes

                let marker = pos; // start of the string content

                let end = loop {
                    if pos + 2 < source.len() && &bytes[pos..pos + 3] == b"\"\"\"".as_slice() {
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
                    let chars = if let Some(string) = source[*pos..].chars().next() {
                        string
                    } else {
                        ' '
                    };
                    diagnostics.push(
                        Diagnostic::error(format!("unknown escape sequence '\\{}'", chars))
                            .with_label(*pos - 1..*pos + chars.len_utf8(), "here"),
                    );
                    buf.push(chars);
                    *pos += chars.len_utf8() - 1;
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
    let hex = source.get(start..end)?;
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
mod lexer_tests {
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
                Token::Never,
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
                Token::Never,
                Token::LeftBrace,
                Token::RightBrace,
            ]
        );
    }

    // ---- Punctuation, operators and numbers ----

    #[test]
    fn test_semicolon_and_hash_bang() {
        assert_eq!(
            lex_tokens("; #! #"),
            vec![Token::Semicolon, Token::HashBang, Token::Hash]
        );
        assert_eq!(lex_tokens("# !"), vec![Token::Hash, Token::Bang]);
    }

    #[test]
    fn test_attribute_forms() {
        use Token::*;
        assert_eq!(
            lex_tokens("#link(c)"),
            vec![Hash, Ident, LeftParen, Ident, RightParen]
        );
        assert_eq!(lex_tokens("#hidden = true"), vec![Hash, Ident, Eq, True]);
        assert_eq!(
            lex_tokens("#platform = macOS"),
            vec![Hash, Ident, Eq, Ident]
        );
        assert_eq!(lex_tokens("#!runtime"), vec![HashBang, Ident]);
        assert_eq!(
            lex_tokens(r#"#doc(brief = "sum", example = 1)"#),
            vec![
                Hash, Ident, LeftParen, Ident, Eq, StringLit, Comma, Ident, Eq, Number, RightParen
            ]
        );
    }

    #[test]
    fn test_field_and_static_field_text() {
        let (lexemes, _, errors) = lex("_x __y a_b _a1 __a1");
        assert!(errors.is_empty());
        let tokens: Vec<_> = lexemes.iter().map(|l| l.token.clone()).collect();
        assert_eq!(
            tokens,
            vec![
                Token::Field,
                Token::StaticField,
                Token::Ident,
                Token::Field,
                Token::StaticField,
            ]
        );
        let texts: Vec<_> = lexemes.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["_x", "__y", "a_b", "_a1", "__a1"]);
    }

    #[test]
    fn test_range_operators_between_numbers() {
        assert_eq!(
            lex_tokens("1..5"),
            vec![Token::Number, Token::DotDot, Token::Number]
        );
        assert_eq!(
            lex_tokens("1...5"),
            vec![Token::Number, Token::DotDotDot, Token::Number]
        );
        assert_eq!(lex_texts("1.5..2.5"), vec!["1.5", "..", "2.5"]);
        assert_eq!(
            lex_tokens("a..b"),
            vec![Token::Ident, Token::DotDot, Token::Ident]
        );
    }

    #[test]
    fn test_number_followed_by_dot() {
        assert_eq!(lex_texts("3.abs"), vec!["3", ".", "abs"]);
        assert_eq!(lex_tokens("3."), vec![Token::Number, Token::Dot]);
    }

    #[test]
    fn test_minus_is_never_part_of_a_number() {
        assert_eq!(lex_tokens("-5"), vec![Token::Minus, Token::Number]);
        assert_eq!(
            lex_tokens("a-5"),
            vec![Token::Ident, Token::Minus, Token::Number]
        );
        assert_eq!(
            lex_tokens("2e-3"),
            vec![Token::Number],
            "an exponent sign belongs to the number"
        );
    }

    #[test]
    fn test_operators_without_spaces() {
        use Token::*;
        assert_eq!(
            lex_tokens("a+b-c*d/e%f"),
            vec![
                Ident, Plus, Ident, Minus, Ident, Star, Ident, Slash, Ident, Percent, Ident
            ]
        );
        assert_eq!(
            lex_tokens("a&&b||c"),
            vec![Ident, AmpAmp, Ident, PipePipe, Ident]
        );
        assert_eq!(
            lex_tokens("a<=b>=c==d!=e"),
            vec![Ident, LtEq, Ident, GtEq, Ident, EqEq, Ident, BangEq, Ident]
        );
        assert_eq!(lex_tokens("a<<b>>c"), vec![Ident, LtLt, Ident, GtGt, Ident]);
        assert_eq!(lex_tokens("x+=1"), vec![Ident, PlusEq, Number]);
    }

    #[test]
    fn test_longest_operator_wins() {
        use Token::*;
        assert_eq!(lex_tokens("a<<=b"), vec![Ident, LtLtEq, Ident]);
        assert_eq!(lex_tokens("a< =b"), vec![Ident, Lt, Eq, Ident]);
        assert_eq!(lex_tokens("a&&&b"), vec![Ident, AmpAmp, Amp, Ident]);
        assert_eq!(lex_tokens("a|||b"), vec![Ident, PipePipe, Pipe, Ident]);
        assert_eq!(lex_tokens("!!a"), vec![Bang, Bang, Ident]);
        assert_eq!(lex_tokens("a!=b"), vec![Ident, BangEq, Ident]);
    }

    #[test]
    fn test_nested_generic_close_lexes_as_shift() {
        use Token::*;
        assert_eq!(
            lex_tokens("List<List<Num>>"),
            vec![Ident, Lt, Ident, Lt, Ident, GtGt]
        );
        assert_eq!(
            lex_tokens("var x: List<List<Num>>= y"),
            vec![
                Var, Ident, Colon, Ident, Lt, Ident, Lt, Ident, GtGtEq, Ident
            ]
        );
    }

    // ---- Declarations and expressions ----

    #[test]
    fn test_class_header_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens("class Dog is Animal {}"),
            vec![Class, Ident, Is, Ident, LeftBrace, RightBrace]
        );
        assert_eq!(
            lex_tokens("foreign class Handle {}"),
            vec![Foreign, Class, Ident, LeftBrace, RightBrace]
        );
        assert_eq!(
            lex_tokens("class Map<K, V> {}"),
            vec![
                Class, Ident, Lt, Ident, Comma, Ident, Gt, LeftBrace, RightBrace
            ]
        );
    }

    #[test]
    fn test_member_signature_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens("construct new(x, y) {}"),
            vec![
                Construct, Ident, LeftParen, Ident, Comma, Ident, RightParen, LeftBrace, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("static make(): Dog {}"),
            vec![
                Static, Ident, LeftParen, RightParen, Colon, Ident, LeftBrace, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("name=(v) {}"),
            vec![
                Ident, Eq, LeftParen, Ident, RightParen, LeftBrace, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("[i] {}"),
            vec![LeftBracket, Ident, RightBracket, LeftBrace, RightBrace]
        );
        assert_eq!(
            lex_tokens("+(other) {}"),
            vec![Plus, LeftParen, Ident, RightParen, LeftBrace, RightBrace]
        );
        assert_eq!(
            lex_tokens("(x?: Entity)"),
            vec![LeftParen, Ident, Question, Colon, Ident, RightParen]
        );
    }

    #[test]
    fn test_import_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens(r#"import "std/io" for Reader, Writer as W"#),
            vec![Import, StringLit, For, Ident, Comma, Ident, As, Ident]
        );
        assert_eq!(
            lex_tokens(r#"import "geometry" as geo"#),
            vec![Import, StringLit, As, Ident]
        );
    }

    #[test]
    fn test_control_flow_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens("if (a) { b } else { c }"),
            vec![
                If, LeftParen, Ident, RightParen, LeftBrace, Ident, RightBrace, Else, LeftBrace,
                Ident, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("for (x in xs) { continue }"),
            vec![
                For, LeftParen, Ident, In, Ident, RightParen, LeftBrace, Continue, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("while (true) { break }"),
            vec![
                While, LeftParen, True, RightParen, LeftBrace, Break, RightBrace
            ]
        );
        assert_eq!(lex_tokens("return null"), vec![Return, Null]);
    }

    #[test]
    fn test_closure_and_conditional_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens("list.map {|x| x * 2}"),
            vec![
                Ident, Dot, Ident, LeftBrace, Pipe, Ident, Pipe, Ident, Star, Number, RightBrace
            ]
        );
        assert_eq!(
            lex_tokens("a ? b : c"),
            vec![Ident, Question, Ident, Colon, Ident]
        );
        assert_eq!(lex_tokens("x is Num"), vec![Ident, Is, Ident]);
        assert_eq!(
            lex_tokens("super.new(1)"),
            vec![Super, Dot, Ident, LeftParen, Number, RightParen]
        );
    }

    #[test]
    fn test_variable_declaration_tokens() {
        use Token::*;
        assert_eq!(
            lex_tokens("var x: Num = 1"),
            vec![Var, Ident, Colon, Ident, Eq, Number]
        );
        assert_eq!(
            lex_tokens("this._x = _x"),
            vec![This, Dot, Field, Eq, Field]
        );
    }

    // ---- Strings ----

    #[test]
    fn test_percent_without_paren_is_literal() {
        let (lexemes, _, errors) = lex(r#""100% sure %d %""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes.len(), 1);
        assert_eq!(lexemes[0].token, Token::StringLit);
        assert_eq!(lexemes[0].text, "100% sure %d %");
    }

    #[test]
    fn test_escaped_percent_does_not_interpolate() {
        let (lexemes, _, errors) = lex(r#""\%(x)""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes.len(), 1);
        assert_eq!(lexemes[0].token, Token::StringLit);
        assert_eq!(lexemes[0].text, "%(x)");
    }

    #[test]
    fn test_string_with_unicode_content() {
        let source = r#""say héllo 日本語 🎉""#;
        let (lexemes, _, errors) = lex(source);
        assert!(errors.is_empty());
        assert_eq!(lexemes.len(), 1);
        assert_eq!(lexemes[0].text, "say héllo 日本語 🎉");
        assert_eq!(lexemes[0].span, 0..source.len());
    }

    #[test]
    fn test_string_span_includes_quotes() {
        let (lexemes, _, _) = lex(r#"x "ab" y"#);
        let spans: Vec<_> = lexemes.iter().map(|l| l.span.clone()).collect();
        assert_eq!(spans, vec![0..1, 2..6, 7..8]);
    }

    #[test]
    fn test_string_may_contain_a_raw_newline() {
        let (lexemes, _, errors) = lex("\"a\nb\"");
        assert!(errors.is_empty());
        assert_eq!(lexemes.len(), 1);
        assert_eq!(lexemes[0].text, "a\nb");
    }

    #[test]
    fn test_adjacent_strings() {
        let (lexemes, _, errors) = lex(r#""a""b""#);
        assert!(errors.is_empty());
        let texts: Vec<_> = lexemes.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["a", "b"]);
        assert!(lexemes.iter().all(|l| l.token == Token::StringLit));
    }

    #[test]
    fn test_unknown_escape_is_reported_and_kept() {
        let (lexemes, _, errors) = lex(r#""a\qb""#);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "unknown escape sequence '\\q'");
        assert_eq!(lexemes[0].text, "aqb");
    }

    #[test]
    fn test_backslash_at_end_of_input_is_an_error() {
        let (_, _, errors) = lex("\"abc\\");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("Unterminated escape"));
    }

    #[test]
    fn test_unicode_escape_range() {
        let (lexemes, _, errors) = lex(r#""\u{1F389} \u{10FFFF}""#);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(lexemes[0].text, "🎉 \u{10FFFF}");

        for source in [
            r#""\u{110000}""#,
            r#""\u{D800}""#,
            r#""\u{zz}""#,
            r#""\u{}""#,
        ] {
            let (_, _, errors) = lex(source);
            assert!(!errors.is_empty(), "{source} should be an error");
        }
    }

    // ---- Interpolation ----

    #[test]
    fn test_interpolation_with_expression() {
        use Token::*;
        let (lexemes, _, errors) = lex(r#""sum: %(a + b)""#);
        assert!(errors.is_empty());
        let tokens: Vec<_> = lexemes.iter().map(|l| l.token.clone()).collect();
        assert_eq!(
            tokens,
            vec![InterpolationStart, Ident, Plus, Ident, InterpolationEnd]
        );
        let texts: Vec<_> = lexemes.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["sum: ", "a", "+", "b", ""]);
    }

    #[test]
    fn test_interpolation_with_call_parentheses() {
        use Token::*;
        let (lexemes, _, errors) = lex(r#""%(f(1, 2)) done""#);
        assert!(errors.is_empty());
        let tokens: Vec<_> = lexemes.iter().map(|l| l.token.clone()).collect();
        assert_eq!(
            tokens,
            vec![
                InterpolationStart,
                Ident,
                LeftParen,
                Number,
                Comma,
                Number,
                RightParen,
                InterpolationEnd
            ]
        );
        assert_eq!(lexemes.last().unwrap().text, " done");
    }

    #[test]
    fn test_unterminated_interpolation_is_an_error() {
        let (_, _, errors) = lex(r#""a %(b"#);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].message, "unterminated string interpolation");
    }

    #[test]
    fn test_interpolation_keeps_escapes_in_the_text_parts() {
        let (lexemes, _, errors) = lex(r#""a\tb %(x) c\nd""#);
        assert!(errors.is_empty());
        assert_eq!(lexemes.first().unwrap().text, "a\tb ");
        assert_eq!(lexemes.last().unwrap().text, " c\nd");
    }

    // ---- Comments and docs ----

    #[test]
    fn test_line_comment_keeps_the_newline_token() {
        assert_eq!(
            lex_tokens("a // note\nb"),
            vec![Token::Ident, Token::Newline, Token::Ident]
        );
    }

    #[test]
    fn test_doc_comment_text_and_kind() {
        let (_, docs, _) = lex("/// hello\n///tight\n//! about");
        let text: Vec<_> = docs.iter().map(|d| d.docs.as_str()).collect();
        assert_eq!(text, vec!["hello", "tight", "about"]);
        assert!(matches!(docs[0].kind, DocKind::Declaration));
        assert!(matches!(docs[1].kind, DocKind::Declaration));
        assert!(matches!(docs[2].kind, DocKind::Module));
    }

    #[test]
    fn test_doc_comment_span_excludes_the_newline() {
        let (_, docs, _) = lex("/// a\nx");
        assert_eq!(docs[0].span, 0..5);
    }

    #[test]
    fn test_division_is_not_a_comment() {
        assert_eq!(
            lex_tokens("a / b /= c"),
            vec![
                Token::Ident,
                Token::Slash,
                Token::Ident,
                Token::SlashEq,
                Token::Ident
            ]
        );
        let (_, docs, _) = lex("a / b");
        assert!(docs.is_empty());
    }

    #[test]
    fn test_block_comment_between_tokens() {
        let (lexemes, docs, errors) = lex("a /* x */ b");
        assert!(errors.is_empty());
        assert_eq!(docs.len(), 1);
        let tokens: Vec<_> = lexemes.iter().map(|l| l.token.clone()).collect();
        assert_eq!(tokens, vec![Token::Ident, Token::Ident]);
    }

    #[test]
    fn test_comment_markers_inside_strings_are_text() {
        let (lexemes, docs, errors) = lex(r#""// not a comment /* nor this */""#);
        assert!(errors.is_empty());
        assert!(docs.is_empty());
        assert_eq!(lexemes[0].text, "// not a comment /* nor this */");
    }

    // ---- Whitespace, newlines and spans ----

    #[test]
    fn test_crlf_line_endings() {
        let (lexemes, _, errors) = lex("a\r\nb\r\n");
        assert!(errors.is_empty());
        let tokens: Vec<_> = lexemes.iter().map(|l| l.token.clone()).collect();
        assert_eq!(
            tokens,
            vec![Token::Ident, Token::Newline, Token::Ident, Token::Newline]
        );
        assert_eq!(lexemes[1].span, 2..3);
    }

    #[test]
    fn test_empty_and_blank_sources() {
        assert!(lex_tokens("").is_empty());
        assert!(lex_tokens("   \t  ").is_empty());
        assert_eq!(lex_tokens("\n\n"), vec![Token::Newline, Token::Newline]);
    }

    #[test]
    fn test_newline_spans() {
        let (lexemes, _, _) = lex("a\nb");
        let spans: Vec<_> = lexemes.iter().map(|l| l.span.clone()).collect();
        assert_eq!(spans, vec![0..1, 1..2, 2..3]);
    }

    #[test]
    fn test_multibyte_text_keeps_byte_spans() {
        let source = "\"ab é\" x";
        let (lexemes, _, _) = lex(source);
        assert_eq!(lexemes[0].span, 0..7);
        assert_eq!(lexemes[1].span, 8..9);
        assert_eq!(&source[lexemes[1].span.clone()], "x");
    }

    const SAMPLE_PROGRAM: &str = "foreign class Map<K, V> {\n  static make(a, b): Map {\n    var x = a >= b ? 0x1F : 3.5e-2\n    x <<= 2\n    return x..9\n  }\n}\n";

    #[test]
    fn test_code_lexeme_text_matches_its_span() {
        let (lexemes, _, errors) = lex(SAMPLE_PROGRAM);
        assert!(errors.is_empty());
        for lexeme in &lexemes {
            assert_eq!(&SAMPLE_PROGRAM[lexeme.span.clone()], lexeme.text);
        }
    }

    #[test]
    fn test_code_spans_are_ordered_and_disjoint() {
        let (lexemes, _, _) = lex(SAMPLE_PROGRAM);
        for pair in lexemes.windows(2) {
            assert!(
                pair[0].span.end <= pair[1].span.start,
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn test_lexing_every_prefix_of_code_does_not_panic() {
        let source = format!(
            "{SAMPLE_PROGRAM}#link(c)\nimport \"std/io\" for Reader as R\nlist.map {{|x| x * 2}}\n"
        );
        for end in 0..=source.len() {
            let _ = lex(&source[..end]);
        }
    }

    #[test]
    fn test_lexing_every_prefix_of_strings_does_not_panic() {
        let source = r#"var s = "a\n\x41\u{1F389} %(b + "c %(d)") e" + """raw""""#;
        for end in 0..=source.len() {
            let _ = lex(&source[..end]);
        }
    }

    #[test]
    fn test_lexing_every_ascii_character_alone_does_not_panic() {
        for byte in 0u8..128 {
            let source = (byte as char).to_string();
            let _ = lex(&source);
        }
    }
}
