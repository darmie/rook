use rook_common::Spanned;

use crate::{Parser, ast::Expr, lexer::Token};

impl Parser {
    pub (crate) fn parse_expression(&mut self) -> Option<Spanned<Expr>> {
        self.skip_new_lines();
        match self.peek()? {
            Token::Ident=> {
                self.match_token(&Token::Ident);
                let identity = self.previous().text.clone();
                let span = self.previous().span.clone();
                let sym = self.interner.intern(&identity);
                Some((Expr::Ident(sym), span))
            }
            Token::StringLit => {
                self.match_token(&Token::StringLit);
                let string = self.previous().text.clone();
                let span = self.previous().span.clone();
                Some((Expr::Str(string), span))
            }
            Token::Number =>{
                self.match_token(&Token::Number);
                let num_string = self.previous().text.clone();
                self.parse_num(&num_string)
            }
            _=> None
        }
    }
}