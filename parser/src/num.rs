use std::num::IntErrorKind;

use rook_common::Spanned;
use rook_diagnostics::Diagnostic;

use crate::{Parser, ast::Expr};

impl Parser {
    // Borrowed from https://codeberg.org/ios-community/ieee754_converter/src/branch/main/src/converter/decimal.rs
    #[inline(always)]
    fn match_special_values(&mut self, input: &str) -> Option<Spanned<Expr>> {
        let span = self.prev_span();
        // Case-insensitive check using bytes
        match input.as_bytes() {
            b"nan" | b"NaN" | b"NAN" | b"+nan" | b"-nan" => Some((Expr::Num(f64::NAN), span)),
            b"inf" | b"Inf" | b"INF" | b"infinity" | b"Infinity" | b"INFINITY" => {
                Some((Expr::Num(f64::INFINITY), span))
            }
            b"+inf" | b"+Inf" | b"+INF" | b"+infinity" | b"+Infinity" | b"+INFINITY" => {
                Some((Expr::Num(f64::INFINITY), span))
            }
            b"-inf" | b"-Inf" | b"-INF" | b"-infinity" | b"-Infinity" | b"-INFINITY" => {
                Some((Expr::Num(f64::NEG_INFINITY), span))
            }
            b"0" | b"+0" => Some((Expr::Integer(0), span)),
            b"0.0" | b"+0.0" => Some((Expr::Num(0.0), span)),
            b"-0" | b"-0.0" => Some((Expr::Num(-0.0), span)),
            b"1" => Some((Expr::Integer(1), span)),
            b"-1" => Some((Expr::Int(-1), span)),
            b"1.0" => Some((Expr::Num(1.0), span)),
            b"-1.0" => Some((Expr::Num(-1.0), span)),
            _ => {
                if input.starts_with("0x") || input.starts_with("0X") {
                    // parse hex string
                    let without_prefix = input.trim_start_matches("0x").trim_start_matches("0X");
                    let code = u64::from_str_radix(without_prefix, 16);
                    let span = self.prev_span();
                    return match code {
                        Ok(code) => Some((Expr::Integer(code), span)),
                        Err(err) => {
                            self.diagnostics.push(
                                Diagnostic::error(format!(
                                    "Cannot parse '{}': {:?}",
                                    input,
                                    err.kind()
                                ))
                                .with_label(span.clone(), format!("{}", err))
                                .with_label(span, "here"),
                            );

                            None
                        }
                    };
                }

                match input.parse::<u64>() {
                    Ok(val) => Some((Expr::Integer(val), span)),
                    Err(err) => match err.kind() {
                        IntErrorKind::InvalidDigit => {
                            let res = input.parse::<f64>();
                            if let Err(_) = res {
                                self.diagnostics.push(
                                    Diagnostic::error(format!("Cannot parse '{}'", input,))
                                        .with_label(span, "here"),
                                );
                                None
                            } else {
                                Some((Expr::Num(res.unwrap()), span))
                            }
                        }
                        _ => {
                            self.diagnostics.push(
                                Diagnostic::error(format!(
                                    "Cannot parse '{}': {:?}",
                                    input,
                                    err.kind()
                                ))
                                .with_label(span.clone(), format!("{}", err))
                                .with_label(span, "here"),
                            );

                            None
                        }
                    },
                }
            }
        }
    }

    pub(crate) fn parse_num(&mut self, num_string: &str) -> Option<Spanned<Expr>> {
        let value = self.match_special_values(num_string)?;
        Some(value)
    }
}
