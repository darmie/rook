use enum_display::EnumDisplay;
use rook_common::{Spanned, SymbolId};
use rook_diagnostics::Diagnostic;

use crate::{
    Parser,
    ast::{self, Attribute, Member, Method, MethodOps, MethodSig, Module, Stmt, Type},
    lexer::Token,
};

#[derive(PartialEq, EnumDisplay)]
pub enum MemberModifiers {
    Static,
    Volatile,
    Foreign,
    Mut,
    Take,
    Deinit,
}

impl Parser {
    fn parse_field(
        &mut self,
        members: &mut Vec<Spanned<Member>>,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
    ) -> Result<bool, Diagnostic> {
        let mut modifiers: Vec<MemberModifiers> = vec![];

        while !matches!(self.peek(), Some(Token::Var | Token::Let)) {
            match self.peek() {
                Some(Token::Static) => {
                    self.advance();
                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Static) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'static'").with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Static);
                        self.skip_new_lines();
                    }
                }
                Some(Token::Volatile) => {
                    self.advance();
                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Volatile) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'volatile'")
                                .with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Volatile);
                        self.skip_new_lines();
                    }
                }
                _ => {
                    self.skip_new_lines();
                    break;
                }
            }
        }

        let is_volatile = modifiers.contains(&MemberModifiers::Volatile);
        let is_static = modifiers.contains(&MemberModifiers::Static);

        if matches!(self.peek(), Some(Token::Var | Token::Let)) {
            self.advance();
            let mutable = match self.previous().token {
                Token::Var => true,
                _ => false,
            };

            self.skip_new_lines();

            if !matches!(
                self.peek(),
                Some(Token::Field | Token::StaticField | Token::Ident)
            ) {
                let span = self.cur_span();
                return Err(Diagnostic::error("expected field name").with_label(span, "here"));
            }

            self.advance();

            let name = self.previous().text.clone();
            let var_name_span = self.previous().span.clone();
            let var_sym = self.interner.intern(&name);

            let mut end = var_name_span.end;

            self.skip_new_lines();
            let type_hint = if self.match_token(&Token::Colon) {
                let type_exp = self.type_expression(false, false);
                if type_exp.is_none() {
                    self.diagnostics.push(
                        Diagnostic::error("expected type expression")
                            .with_label(self.cur_span(), "here"),
                    );
                }
                type_exp
            } else {
                None
            };

            if type_hint.is_some() {
                end = type_hint.clone().unwrap().1.end;
            }

            self.skip_new_lines();

            let mut initializer = None;

            if self.match_token(&Token::Eq) {
                end = self.prev_span().end;
                let exp = self.parse_expression();
                if exp.is_none() {
                    self.diagnostics.push(
                        Diagnostic::error("expected expression after '='")
                            .with_label(start..end, "here"),
                    );
                } else {
                    end = self.prev_span().end;
                }

                initializer = exp;
            }

            if self.check(&Token::Semicolon) {
                self.advance();
            }

            members.push((
                Member::Field {
                    name: var_sym,
                    type_hint,
                    mutable,
                    initializer,
                    attributes,
                    is_static,
                    is_volatile,
                },
                start..end,
            ));
            self.skip_new_lines();

            Ok(true)
        } else {
            if is_volatile {
                let span = self.prev_span();
                return Err(
                    Diagnostic::error("expected field declaration").with_label(span, "here")
                );
            }
            Ok(false)
        }
    }
    fn parse_method(
        &mut self,
        members: &mut Vec<Spanned<Member>>,
        start: usize,
        attributes: Vec<Spanned<Attribute>>,
        is_foreign_class: bool,
        is_protocol: bool,
    ) -> Result<bool, Diagnostic> {
        let mut modifiers: Vec<MemberModifiers> = vec![];
        // static consumed and unused in parser_field could spill over, let's capture it
        let is_static = self.previous().token == Token::Static;
        if is_static {
            modifiers.push(MemberModifiers::Static);
        }

        let is_constructor = if self.check(&Token::Construct) {
            if is_static {
                self.diagnostics.push(
                    Diagnostic::error("unexpected 'constructor'")
                        .with_label(start..self.cur_span().end, "here"),
                );
                false
            } else if is_foreign_class {
                self.diagnostics.push(
                    Diagnostic::error("unexpected 'constructor' in foreign class")
                        .with_label(start..self.cur_span().end, "here"),
                );
                false
            } else {
                self.advance();
                self.skip_new_lines();
                true
            }
        } else {
            false
        };

        let is_foreign = if is_foreign_class || self.match_token(&Token::Foreign) {
            if is_static {
                self.diagnostics.push(
                    Diagnostic::error("unexpected 'foreign'")
                        .with_label(start..self.cur_span().end, "here")
                        .with_note("Did you mean to write it in this order 'foreign static'?"),
                );
                false
            } else if is_constructor {
                self.diagnostics.push(
                    Diagnostic::error("unexpected 'foreign'")
                        .with_label(start..self.cur_span().end, "here"),
                );
                false
            } else {
                modifiers.push(MemberModifiers::Foreign);
                self.skip_new_lines();
                true
            }
        } else {
            false
        };

        loop {
            self.skip_new_lines();
            if is_constructor
                && !matches!(
                    self.peek(),
                    Some(Token::Field | Token::Ident | Token::StaticField),
                )
            {
                self.diagnostics.push(
                    Diagnostic::error("unexpected modifier on constructor")
                        .with_label(start..self.cur_span().end, "here"),
                );
                break;
            }

            match self.peek() {
                Some(Token::Deinit) => {
                    self.advance();
                    let end = self.prev_span().end;

                    if modifiers.contains(&MemberModifiers::Static) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'static'")
                                .with_label(start..end, "deinitializer cannot be static"),
                        );
                        break;
                    } else if is_protocol {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'deinit'").with_label(start..end, "here"),
                        );
                        break;
                    } else if is_constructor {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'constructor'")
                                .with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Foreign) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'foreign'")
                                .with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Take) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'take'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Mut) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'mut'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Deinit) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'deinit'").with_label(start..end, "here"),
                        );
                        break;
                    }
                    modifiers.push(MemberModifiers::Deinit);
                    self.skip_new_lines();
                }
                Some(Token::Static) => {
                    self.advance();

                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Static) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'static'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Take) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'take'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Mut) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'mut'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Deinit) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'deinit'").with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Static);
                        self.skip_new_lines();
                    }
                }
                Some(Token::Foreign) => {
                    self.advance();
                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Foreign) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'foreign'")
                                .with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Foreign);
                        self.skip_new_lines();
                    }
                }
                Some(Token::Mut) => {
                    self.advance();
                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Mut) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'mut'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Take) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'take'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Static) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'static'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Deinit) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'deinit'").with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Mut);
                        self.skip_new_lines();
                    }
                }
                Some(Token::Take) => {
                    self.advance();
                    let end = self.prev_span().end;
                    if modifiers.contains(&MemberModifiers::Take) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'take'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Mut) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'mut'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Static) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'static'").with_label(start..end, "here"),
                        );
                        break;
                    } else if modifiers.contains(&MemberModifiers::Deinit) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected 'deinit'").with_label(start..end, "here"),
                        );
                        break;
                    } else {
                        modifiers.push(MemberModifiers::Take);
                        self.skip_new_lines();
                    }
                }
                _ => match self.peek() {
                    Some(Token::Ident | Token::Field | Token::StaticField | Token::LeftBracket)
                        if !modifiers.contains(&MemberModifiers::Deinit) =>
                    {
                        break;
                    }
                    Some(Token::Ident | Token::Field | Token::StaticField | Token::LeftBracket)
                        if modifiers.contains(&MemberModifiers::Deinit) =>
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "unexpected name, operator or subscript for 'deinit'",
                            )
                            .with_label(self.cur_span(), "here"),
                        );
                        break;
                    }
                    Some(k)
                        if ast::is_method_op(k)
                            && !modifiers.contains(&MemberModifiers::Deinit) =>
                    {
                        break;
                    }
                    Some(k)
                        if ast::is_method_op(k) && modifiers.contains(&MemberModifiers::Deinit) =>
                    {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "unexpected name, operator or subscript for 'deinit'",
                            )
                            .with_label(self.cur_span(), "here"),
                        );
                        break;
                    }
                    Some(Token::Var) => {
                        return Err(Diagnostic::error(
                            "expected member name, operator or subscript",
                        )
                        .with_note("var member is not allowed in 'protocol'")
                        .with_label(self.cur_span(), "here"));
                    }
                    _ => {
                        if modifiers.contains(&MemberModifiers::Deinit) {
                            break;
                        }
                        return Err(Diagnostic::error(
                            "expected member name, operator or subscript",
                        )
                        .with_label(self.cur_span(), "here"));
                    }
                },
            }
        }

        let is_static = modifiers.contains(&MemberModifiers::Static);
        let is_mut = modifiers.contains(&MemberModifiers::Mut);
        let is_take = modifiers.contains(&MemberModifiers::Take);

        let sig: Option<(Spanned<MethodSig>, Vec<Spanned<Type>>)> = match self.peek() {
            Some(Token::Ident | Token::Field | Token::StaticField) => {
                self.advance();
                let name = self.previous().text.clone();
                let sym = self.interner.intern(&name);
                let span = self.previous().span.clone();
                self.skip_new_lines();

                let mut eq_sign = false;
                let mut type_args = vec![];

                while !self.is_at_end() && matches!(self.peek(), Some(Token::Eq | Token::Lt)) {
                    if self.check(&Token::Eq) {
                        if !type_args.is_empty() || is_constructor {
                            self.diagnostics.push(
                                Diagnostic::error("unexpected '='")
                                    .with_label(start..self.prev_span().end, "here")
                                    .with_note(""),
                            );
                            break;
                        }
                        self.advance();
                        eq_sign = true;

                        self.skip_new_lines();
                        if self.check(&Token::LeftParen) {
                            break;
                        }
                    } else if self.check(&Token::Lt) {
                        if eq_sign {
                            self.diagnostics.push(
                                Diagnostic::error("unexpected '<'")
                                    .with_label(start..self.prev_span().end, "here")
                                    .with_note(""),
                            );
                            break;
                        }
                        type_args = self.parse_type_args();
                    }
                    self.skip_new_lines();
                }

                let left_paren = self.check(&Token::LeftParen);

                if eq_sign && !left_paren {
                    self.diagnostics.push(
                        Diagnostic::error("expected '('")
                            .with_label(start..self.prev_span().end, "here"),
                    );
                    None
                } else if !left_paren && !eq_sign {
                    Some((
                        (
                            if is_constructor {
                                MethodSig::Construct {
                                    name: sym,
                                    params: vec![],
                                }
                            } else {
                                if !type_args.is_empty() {
                                    self.diagnostics.push(
                                        Diagnostic::error("unexpected type arguments for getter")
                                            .with_label(
                                                type_args
                                                    .last()
                                                    .map_or(self.cur_span(), |t| t.1.clone()),
                                                "here",
                                            ),
                                    );
                                }
                                MethodSig::Getter(sym)
                            },
                            span,
                        ),
                        type_args,
                    ))
                } else {
                    self.advance();
                    self.skip_new_lines();
                    let params = self.parse_params();
                    self.skip_new_lines();
                    self.expect(&Token::RightParen, "expected ')'");

                    if eq_sign {
                        if params.len() > 1 {
                            let remain = &params[1..];
                            for (param, span) in remain {
                                let msg = format!(
                                    "unexpected '{}'",
                                    self.interner.resolve(&param.name.0)
                                );
                                self.diagnostics.push(
                                    Diagnostic::error(msg)
                                        .with_label(span.clone(), "here")
                                        .with_note("Setter can only take one parameter"),
                                );
                            }
                        }
                        if params.is_empty() {
                            self.diagnostics.push(
                                Diagnostic::error("expected a parameter for setter")
                                    .with_label(span.clone(), "here"),
                            );
                            None
                        } else {
                            Some((
                                (
                                    MethodSig::Setter {
                                        name: sym,
                                        param: params[0].clone(),
                                        type_args: type_args.clone(),
                                    },
                                    start..self.prev_span().end,
                                ),
                                type_args,
                            ))
                        }
                    } else {
                        Some((
                            (
                                if is_constructor {
                                    MethodSig::Construct { name: sym, params }
                                } else {
                                    MethodSig::Named { name: sym, params }
                                },
                                start..self.prev_span().end,
                            ),
                            type_args,
                        ))
                    }
                }
            }
            // subscript: `[i: Num]` or `[i: Num]=(v: T)`
            Some(Token::LeftBracket) => {
                self.advance();
                self.skip_new_lines();
                let params = self.parse_params();
                self.skip_new_lines();
                self.expect(&Token::RightBracket, "expected ']'");
                let mut end = self.prev_span().end;
                self.skip_new_lines();
                let value = if self.check(&Token::Eq) {
                    self.advance();
                    self.skip_new_lines();
                    self.expect(&Token::LeftParen, "expected '(' for subscript setter");
                    let params = self.parse_params();
                    if params.is_empty() {
                        self.diagnostics.push(
                            Diagnostic::error("empty parameter")
                                .with_label(self.cur_span(), "here")
                                .with_note("Subscript setter must have at least one parameter"),
                        );
                    }
                    self.skip_new_lines();
                    self.expect(&Token::RightParen, "expected ')'");
                    end = self.prev_span().end;
                    Some(params)
                } else {
                    None
                };

                self.skip_new_lines();
                if self.check(&Token::Lt) {
                    self.diagnostics.push(
                        Diagnostic::error("unexpected '<'")
                            .with_label(self.cur_span(), "here")
                            .with_note("Subscript can not take a type parameter"),
                    );
                }

                if let Some(value_params) = value {
                    Some((
                        (
                            MethodSig::SubscriptSetter {
                                params,
                                value_params,
                            },
                            start..end,
                        ),
                        vec![],
                    ))
                } else {
                    Some(((MethodSig::Subscript(params), start..end), vec![]))
                }
            }
            Some(k) if ast::is_method_op(&k) => {
                let op_token = k.clone();
                self.advance();
                let mut end = self.prev_span().end;
                let op_span = self.prev_span();
                self.skip_new_lines();

                // Non-unary
                if self.check(&Token::LeftParen) {
                    self.advance();
                    self.skip_new_lines();
                    let params = self.parse_params();
                    if params.is_empty() {
                        self.diagnostics.push(
                            Diagnostic::error("empty parameter")
                                .with_label(self.cur_span(), "here")
                                .with_note("Subscript setter must have at least one parameter"),
                        );
                    } else if params.len() > 1 {
                        self.diagnostics.push(
                            Diagnostic::error("invalid number of parameters for operator method")
                                .with_label(self.cur_span(), "here")
                                .with_note(
                                    "Non-unary operator method must have at only one parameter",
                                ),
                        );
                    }
                    self.skip_new_lines();
                    self.expect(&Token::RightParen, "expected ')'");
                    end = self.prev_span().end;
                    self.skip_new_lines();
                    if self.check(&Token::Lt) {
                        self.diagnostics.push(
                            Diagnostic::error("unexpected '<'")
                                .with_label(self.cur_span(), "here")
                                .with_note("Operator method can not take a type parameter"),
                        );
                    }

                    let op = ast::to_method_op(op_token, false);

                    match op {
                        MethodOps::Bang | MethodOps::Tilde => {
                            self.diagnostics.push(
                                Diagnostic::error("unexpected operator")
                                    .with_label(op_span, "here"),
                            );
                        }
                        _ => {}
                    }

                    let method_sig = MethodSig::Operator { op, params };

                    Some(((method_sig, start..end), vec![]))
                } else {
                    let op = ast::to_method_op(op_token, true);
                    if !is_foreign {
                        match op {
                            MethodOps::Bang | MethodOps::Tilde | MethodOps::Neg => {}
                            _ => {
                                self.diagnostics.push(
                                    Diagnostic::error("unexpected operator")
                                        .with_label(self.cur_span(), "here")
                                        .with_note(
                                            "Only '-', '!' or '~' can be unary operator methods",
                                        ),
                                );
                            }
                        }
                    }

                    let method_sig = MethodSig::Operator { op, params: vec![] };
                    Some(((method_sig, start..end), vec![]))
                }
            }
            _ => {
                if !modifiers.contains(&MemberModifiers::Deinit) {
                    return Err(
                        Diagnostic::error("expected member name, operator or subscript")
                            .with_label(self.cur_span(), "here"),
                    );
                }

                Some(((MethodSig::Deinit, start..self.prev_span().end), vec![]))
            }
        };

        let mut incomplete_from_parse = false;
        let mut pinned_borrows: Vec<Spanned<SymbolId>> = vec![];

        self.skip_new_lines();
        let return_type = if let Some((sig, ..)) = sig.clone() {
            let params = match sig.0.clone() {
                MethodSig::Construct { params, .. }
                | MethodSig::Named { params, .. }
                | MethodSig::Operator { params, .. } => params,
                MethodSig::Setter { param, .. } => {
                    vec![param]
                }
                MethodSig::Subscript(params) => params,
                _ => vec![],
            };

            self.parse_return(
                start,
                &mut incomplete_from_parse,
                &params,
                &mut pinned_borrows,
            )
        } else {
            None
        };

        if modifiers.contains(&MemberModifiers::Deinit) && return_type.is_some() {
            return Err(Diagnostic::error("'deinit' does not require a return type")
                .with_label(self.cur_span(), "here"));
        }

        if matches!(sig, Some(((MethodSig::SubscriptSetter { .. }, _), _))) && return_type.is_some()
        {
            self.diagnostics.push(
                Diagnostic::error("unexpected return type for subscript")
                    .with_label(self.prev_span(), "here")
                    .with_note("Subscript setter do not require a return type"),
            );
        }

        self.skip_new_lines();
        if self.check(&Token::From) && return_type.is_none() {
            self.diagnostics.push(
                Diagnostic::error("unexpected 'from' without a return type")
                    .with_label(self.prev_span(), "here")
                    .with_note("Provide a return type here"),
            );
        }
        self.skip_new_lines();

        if self.check(&Token::LeftBrace) {
            if is_foreign {
                return Err(Diagnostic::error("unexpected '{'")
                    .with_label(start..self.prev_span().end, "here")
                    .with_note("Foreign method cannot have body"));
            }
            self.advance();

            if let Some((sig, type_args)) = sig {
                let mut statements = Module::new();

                if !incomplete_from_parse {
                    while let Some(stmt) = self.declaration() {
                        self.skip_new_lines();
                        match &stmt.0 {
                            Stmt::Class(_) | Stmt::Break | Stmt::Continue => {
                                self.diagnostics.push(
                                    Diagnostic::error(&format!(
                                        "{} is not allowed in bare func body",
                                        stmt.0.to_string()
                                    ))
                                    .with_label(stmt.1.clone(), "here"),
                                );
                            }
                            _ => {}
                        }
                        statements.push(stmt);
                    }
                }

                self.skip_new_lines();
                self.expect(&Token::RightBrace, "expected '}'");
                let end = self.prev_span().end;
                members.push((
                    Member::Method(Method {
                        signature: sig,
                        attributes,
                        body: statements,
                        ret: return_type,
                        is_public: false,
                        is_static,
                        is_foreign,
                        type_args,
                        mutable: is_mut,
                        take: is_take,
                    }),
                    start..end,
                ));

                return Ok(true);
            } else {
                return Err(Diagnostic::error("invalid member signature")
                    .with_label(start..self.prev_span().end, "here"));
            }
        } else {
            if let Some((sig, type_args)) = sig
                && is_foreign
            {
                let span = self.prev_span();
                let end = if !self.is_at_end() && self.previous().token == Token::Newline {
                    span.end - 1
                } else {
                    span.end
                };
                members.push((
                    Member::Method(Method {
                        signature: sig,
                        attributes,
                        body: vec![],
                        ret: return_type,
                        is_public: false,
                        is_static,
                        is_foreign,
                        type_args,
                        mutable: is_mut,
                        take: is_take,
                    }),
                    start..end,
                ));
                return Ok(true);
            }
        }

        Ok(false)
    }
    pub(crate) fn parse_members(
        &mut self,
        is_foreign_class: bool,
        is_protocol: bool,
    ) -> Vec<Spanned<Member>> {
        let mut members = vec![];

        let msg = &format!(
            "expected {} member declaration",
            if is_protocol { "Protocol" } else { "Class" }
        );

        while !self.check(&Token::RightBrace) && !self.is_at_end() {
            let attributes = self.parse_attributes();
            let start = if attributes.is_empty() {
                self.skip_new_lines();
                self.cur_span().start
            } else {
                attributes[0].0.span.start
            };
            if !is_protocol {
                match self.parse_field(&mut members, start, attributes.clone()) {
                    Ok(res) => {
                        if !res {
                            self.skip_new_lines();
                            match self.parse_method(
                                &mut members,
                                start,
                                attributes,
                                is_foreign_class,
                                false,
                            ) {
                                Ok(res) => {
                                    if !res {
                                        self.diagnostics.push(
                                            Diagnostic::error(msg)
                                                .with_label(self.cur_span(), "here"),
                                        );
                                    }
                                }
                                Err(e) => {
                                    self.diagnostics.push(e);
                                    self.advance();
                                }
                            }
                        }
                    }
                    Err(e) => {
                        self.diagnostics.push(e);
                    }
                }
            } else {
                match self.parse_method(&mut members, start, attributes, is_foreign_class, true) {
                    Ok(res) => {
                        if !res {
                            self.diagnostics
                                .push(Diagnostic::error(msg).with_label(self.cur_span(), "here"));
                        }
                    }
                    Err(e) => {
                        self.diagnostics.push(e);
                        self.advance();
                    }
                }
            }

            self.skip_new_lines();
        }

        members
    }
}
