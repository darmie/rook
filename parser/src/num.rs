use rook_diagnostics::Diagnostic;

use crate::Parser;

impl Parser {
    // Borrowed from https://codeberg.org/ios-community/ieee754_converter/src/branch/main/src/converter/decimal.rs
    #[inline(always)]
    fn match_special_values(&mut self, input: &str) -> Option<f64> {
        let span = self.cur_span();
        // Case-insensitive check using bytes
        match input.as_bytes() {
            b"nan" | b"NaN" | b"NAN" | b"+nan" | b"-nan" => Some(f64::NAN),
            b"inf" | b"Inf" | b"INF" | b"infinity" | b"Infinity" | b"INFINITY" => {
                Some(f64::INFINITY)
            }
            b"+inf" | b"+Inf" | b"+INF" | b"+infinity" | b"+Infinity" | b"+INFINITY" => {
                Some(f64::INFINITY)
            }
            b"-inf" | b"-Inf" | b"-INF" | b"-infinity" | b"-Infinity" | b"-INFINITY" => {
                Some(f64::NEG_INFINITY)
            }
            b"0" | b"0.0" | b"+0" | b"+0.0" => Some(0.0),
            b"-0" | b"-0.0" => Some(-0.0),
            b"1" | b"1.0" => Some(1.0),
            b"-1" | b"-1.0" => Some(-1.0),

            _ => {
                if input.starts_with("0x") || input.starts_with("0X") {
                    // parse hex string
                    let without_prefix = input.trim_start_matches("0x").trim_start_matches("0X");
                    let code = u64::from_str_radix(without_prefix, 16).ok()?;
                    return Some(code as f64);
                }

                if let Ok(val) = input.parse::<f64>() {
                    Some(val)
                } else {
                    // Fall back to full parsing for non-special values
                    self.diagnostics.push(
                        Diagnostic::error(format!("Cannot parse '{}'", input))
                            .with_label(span, "here"),
                    );
                    None
                }
            }
        }
    }

    pub(crate) fn parse_num(&mut self, num_string: &str) -> Option<f64> {
        let value = self.match_special_values(num_string)?;
        Some(value)
    }
}
