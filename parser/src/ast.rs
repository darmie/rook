use enum_display::EnumDisplay;
use logos::Span;
use rook_common::{Spanned, SymbolId};

use crate::lexer::Token;

pub type Module = Vec<Spanned<Stmt>>;

#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOp {
    Neg,  // -
    Not,  // !
    BNot, // ~
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    Gt,
    LtEq,
    GtEq,
    Eq,
    NotEq,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LogicalOp {
    Or,  // ||
    And, // &&
}

/// Method operators are ops declared as methods,
/// for operator-overloading on user-defined types and classes
#[derive(Debug, Clone, PartialEq, EnumDisplay)]
pub enum MethodOps {
    // Infix
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Lt,
    Gt,
    LtEq,
    GtEq,
    EqEq,   // ==
    BangEq, // !=
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    DotDot,
    TripleDot,

    // Prefix
    Neg,
    Bang,
    Tilde,
}

pub(crate) fn is_method_op(token: &Token) -> bool {
    match token {
        Token::Plus
        | Token::Minus
        | Token::Star
        | Token::Slash
        | Token::Percent
        | Token::Lt
        | Token::Gt
        | Token::LtEq
        | Token::GtEq
        | Token::EqEq
        | Token::BangEq
        | Token::Pipe
        | Token::Amp
        | Token::Caret
        | Token::LtLt
        | Token::GtGt
        | Token::DotDot
        | Token::DotDotDot
        | Token::Bang
        | Token::Tilde => true,
        _ => false,
    }
}

pub(crate) fn to_method_op(token: Token, is_prefix: bool) -> MethodOps {
    match token {
        Token::Plus => MethodOps::Plus,
        Token::Minus if is_prefix => MethodOps::Neg,
        Token::Minus => MethodOps::Minus,
        Token::Star => MethodOps::Star,
        Token::Slash => MethodOps::Slash,
        Token::Percent => MethodOps::Percent,
        Token::Lt => MethodOps::Lt,
        Token::Gt => MethodOps::Gt,
        Token::EqEq => MethodOps::EqEq,
        Token::LtEq => MethodOps::LtEq,
        Token::GtEq => MethodOps::GtEq,
        Token::BangEq => MethodOps::BangEq,
        Token::Pipe => MethodOps::BitOr,
        Token::Amp => MethodOps::BitAnd,
        Token::Caret => MethodOps::BitXor,
        Token::LtLt => MethodOps::Shl,
        Token::GtGt => MethodOps::Shr,
        Token::DotDot => MethodOps::DotDot,
        Token::DotDotDot => MethodOps::TripleDot,
        Token::Bang => MethodOps::Bang,
        Token::Tilde => MethodOps::Tilde,
        _ => panic!("unreachable"),
    }
}

/// Expressions
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    // Number literals
    Num(f64),     // 2.5, 1.0, 1e3
    Integer(u64), // 42, 0x1F, 0xFFFFFFFFFFFFFFFF
    Int(i32),
    Int8(i8),
    Int16(i16),
    Int64(i64),
    UInt(u32),
    UInt8(u8),
    UInt16(u16),
    UInt64(u64),
    Float(f32),

    Str(String),
    /// String interpolation
    /// e.g. `"hello %(name)!"` → `[Str("hello "), Ident("name"), Str("!")]`
    Interpolation(Vec<Spanned<Expr>>),

    /// `true` or `false`.
    Bool(bool),

    /// `null`
    Null,

    /// `this`
    This,

    /// Variable or class name reference
    Ident(SymbolId),

    /// Instance field
    Field(SymbolId),

    /// Static field
    StaticField(SymbolId),

    // Ops
    UnaryOp {
        op: UnaryOp,
        operand: Box<Spanned<Expr>>,
    },

    BinaryOp {
        op: BinaryOp,
        left: Box<Spanned<Expr>>,
        right: Box<Spanned<Expr>>,
    },

    LogicalOp {
        op: LogicalOp,
        left: Box<Spanned<Expr>>,
        right: Box<Spanned<Expr>>,
    },

    /// Type check: `x is Type`
    Is {
        value: Box<Spanned<Expr>>,
        type_name: Box<Spanned<Expr>>,
    },
    /// x = y
    Assign {
        target: Box<Spanned<Expr>>,
        value: Box<Spanned<Expr>>,
    },

    /// x += y
    CompoundAssign {
        op: BinaryOp,
        target: Box<Spanned<Expr>>,
        value: Box<Spanned<Expr>>,
    },

    /// Method calls: `receiver.method(args)`
    /// Free standing calls: `myFunc(args)`
    Call {
        receiver: Option<Box<Spanned<Expr>>>,
        receiver_type_args: Vec<Spanned<SymbolId>>,
        method: Spanned<SymbolId>, // symbolID of the method
        method_type_args: Vec<Spanned<SymbolId>>,
        args: Vec<Spanned<Expr>>,
        block_args: Option<Box<Spanned<Expr>>>, // e.g `list.where {|x| x > 5}`
        has_parens: bool, // whether or not the call is made with parens: `foo.bar()` vs `foo.bar`
    },
    /// Super calls: `super.method(args)` or `super(args)``
    SuperCall {
        method: Spanned<SymbolId>, // symbolID of the method
        args: Vec<Spanned<Expr>>,
        has_parens: bool, // whether or not the call is made with parens: `super.bar()` vs `super.bar`
    },

    /// Subscript getter: `receiver[args]`
    Subscript {
        receiver: Box<Spanned<Expr>>,
        index_args: Vec<Spanned<Expr>>,
    },
    /// Subscript setter: `receiver[args] = value`
    SubscriptSet {
        receiver: Box<Spanned<Expr>>,
        index_args: Vec<Spanned<Expr>>,
        value: Box<Spanned<Expr>>,
    },
    /// Field setter: `receiver.field = value` or `_field = value`
    FieldSet {
        receiver: Option<Spanned<SymbolId>>,
        field: Spanned<SymbolId>,
        value: Box<Spanned<Expr>>,
    },

    /// Ternary condition: `condition ? then_expr : else_expr`
    Conditional {
        condition: Box<Spanned<Expr>>,
        then_expr: Box<Spanned<Expr>>,
        else_expr: Box<Spanned<Expr>>,
    },
    /// List literal: `[a, b, c]`
    ListLiteral(Vec<Spanned<Expr>>),

    /// Map literal: `{x: a, y: b}`
    MapLiteral(Vec<(Spanned<Expr>, Spanned<Expr>)>),

    /// Range: `from..to` (inclusive) or `from...to` (exclusive)
    Range {
        from: Box<Spanned<Expr>>,
        to: Box<Spanned<Expr>>,
        inclusive: bool,
    },

    /// Closure / Block argument: `{ |params| body }`
    Closure {
        params: Vec<Spanned<SymbolId>>,
        body: Vec<Spanned<Stmt>>,
    },

    /// Move: An owning closure
    Move {
        params: Vec<Spanned<SymbolId>>,
        body: Vec<Spanned<Stmt>>,
    },
    /// Unsafe block: `unsafe { p.read() }`
    Unsafe(Vec<Spanned<Stmt>>),

    /// Parentheses: `(expr)`
    Paren(Box<Spanned<Expr>>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Member {
    Method(Method),
    /// Explicit field declarations: `var _x:Num = 4.5`
    Field {
        name: SymbolId,
        mutable: bool,
        type_hint: Option<Spanned<Type>>,
        initializer: Option<Spanned<Expr>>,
        attributes: Vec<Spanned<Attribute>>,
        is_static: bool,
        is_volatile: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolDecl {
    pub name: Spanned<SymbolId>, // type names are interned
    pub members: Vec<Spanned<Member>>,
    pub type_args: Vec<Spanned<Type>>,       // List<T>
    pub attributes: Vec<Spanned<Attribute>>, // Metadata annotations: `#link(c)` or `#hidden = true`
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassDecl {
    pub name: Spanned<SymbolId>,       // type names are interned
    pub parent: Option<Spanned<Type>>, // super class
    pub is_foreign: bool,
    pub is_view: bool,
    pub members: Vec<Spanned<Member>>,
    pub type_args: Vec<Spanned<Type>>,       // List<T>
    pub attributes: Vec<Spanned<Attribute>>, // Metadata annotations: `#link(c)` or `#hidden = true`
}

#[derive(Debug, Clone, PartialEq)]
pub struct Method {
    pub signature: Spanned<MethodSig>,
    pub attributes: Vec<Spanned<Attribute>>, // Metadata annotations: `#link(c)` or `#hidden = true`
    pub body: Vec<Spanned<Stmt>>,
    pub ret: Option<Spanned<Type>>,
    pub is_public: bool,
    pub is_static: bool,
    pub is_foreign: bool,
    pub type_args: Vec<Spanned<Type>>, // `System.run<Entity>()`
    pub mutable: bool,                 // `mut append(b: UInt8) { _bytes.add(b) }`
    pub take: bool,                    // `take finish(): List<UInt8> { _bytes }`
}

#[derive(Debug, Clone, PartialEq)]
pub enum MethodSig {
    /// Regular method: `name(params)`
    Named {
        name: SymbolId,
        params: Vec<Spanned<Parameter>>,
    },
    /// bare `name`: no parens
    Getter(SymbolId),

    /// `name=(parameter)`
    Setter {
        name: SymbolId,
        param: Spanned<Parameter>,
        type_args: Vec<Spanned<Type>>,
    },

    /// `[params]` — subscript getter.
    Subscript(Vec<Spanned<Parameter>>),

    /// `[params]=(value)` — subscript setter.
    SubscriptSetter {
        params: Vec<Spanned<Parameter>>,
        value_params: Vec<Spanned<Parameter>>,
    },

    /// Operator overload: `+(other)`, `-`, `!`, etc.
    Operator {
        op: MethodOps,
        params: Vec<Spanned<Parameter>>,
    },
    /// Constructor: `construct name(params)`
    Construct {
        name: SymbolId,
        params: Vec<Spanned<Parameter>>,
    },

    Deinit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Spanned<SymbolId>,           // names are interned
    pub param_type: Option<Spanned<Type>>, // `(x: Entity)`
}

/// Attributes are metadata annotations that the compiler could use: `#link(c)` or `#hidden = true`
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: Spanned<SymbolId>,
    pub body: AttributeBody,
    pub is_runtime: bool, // flag to check if it's a runtime attribute or compile-time metadata
    pub span: Span,       // full span including the `#`` / `#!` for debugging purpose
}

#[derive(Debug, Clone, PartialEq)]
pub enum AttributeBody {
    /// `#flag` — presence-only.
    Flag,
    /// `#key = 42` / `#key = "literal"`.
    Value(Spanned<AttributeLiteral>),
    /// `#doc(brief = "sum", example = 1)` — nested `key = value` pairs.
    Group(Vec<(Spanned<SymbolId>, Spanned<AttributeLiteral>)>),
}

/// Literal payloads permitted inside an attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum AttributeLiteral {
    Num(f64),
    Integer(u64),
    Str(String),
    Bool(bool),
    List(Vec<Spanned<AttributeLiteral>>),
    Null,
    /// Bare identifier, e.g. `#platform = macOS`. Stored as a symbol so
    /// downstream consumers can treat it identifier-ish.
    Ident(SymbolId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportName {
    pub name: Spanned<SymbolId>,
    pub alias: Option<Spanned<SymbolId>>,
}

/// Anonymous structure field
#[derive(Debug, Clone, PartialEq)]
pub struct AnonField {
    pub name: Spanned<SymbolId>,
    pub optional: bool,
    pub type_hint: Spanned<Type>,
    /// Declared `func f():T;`, which a class method satisfies, rather
    /// than `var f:Func():T`.
    pub is_method: bool,
}

/// Function declaration
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: Spanned<SymbolId>,
    pub is_public: bool,
    pub is_unsafe: bool,
    pub is_volatile: bool,
    pub is_foreign: bool,
    pub type_args: Vec<Spanned<Type>>,       // func max<T>()
    pub attributes: Vec<Spanned<Attribute>>, // Metadata annotations: `#link(c)` or `#hidden = true`
    pub params: Vec<Spanned<Parameter>>,
    pub return_type: Option<Spanned<Type>>,
    pub pinned_borrows: Vec<Spanned<SymbolId>>,
    pub body: Vec<Spanned<Stmt>>,
}

// Type expressions
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// Simple path: `Int`, `String`
    /// or
    /// ```text
    /// import "geometry" as geo
    /// geo.Path
    /// ```
    Path {
        path: Vec<Spanned<SymbolId>>,
        params: Vec<Spanned<Type>>,
    },

    /// Function type: `Func(String):Num`
    Function {
        params: Vec<Spanned<Type>>,
        ret: Option<Box<Spanned<Type>>>,
        is_block: bool, // for non-escaping closures: `Block(Num): T`
    },

    /// Object literal type: `{ x:Int, y:String }`
    Anonymous(Vec<Spanned<AnonField>>),

    /// Optional type: `Int?`
    Optional(Box<Spanned<Type>>),

    /// A named function-type argument: the `a:Int` of `Func(a:Int)`.
    Named {
        name: Spanned<SymbolId>,
        inner: Box<Spanned<Type>>,
    },

    /// An immutable reference: `&T`
    Ref(Box<Spanned<Type>>),

    /// A mutable ref: &mut T
    RefMut(Box<Spanned<Type>>),

    Never,
    /// A `Self` type typically used in a class to refer to the instance of the class
    /// `Self` or `Self<T>`
    TypeSelf(Vec<Spanned<Type>>),

    /// A constant standing in a type position: the `12` of `X<"foo", 12>`,
    Const(Box<Spanned<Expr>>),
    /// `T:Comparable`
    Bound {
        name: Spanned<SymbolId>,
        binding: Box<Spanned<Type>>,
    },
    /// `Comparable with Hashable`
    With {
        left: Box<Spanned<Type>>,
        binding: Box<Spanned<Type>>,
    },
}

/// Statements
#[derive(Debug, Clone, PartialEq, EnumDisplay)]
pub enum Stmt {
    Expr(Spanned<Expr>),

    /// Block statement: `{ stmts }`
    Block(Vec<Spanned<Stmt>>),

    /// Block with attributes: #platform = "MacOS" { stmts }
    AttributeBlock {
        body: Vec<Spanned<Stmt>>,
        attributes: Vec<Spanned<Attribute>>,
    },

    /// `var name = initializer` - mutable
    /// `let name = initializer` - immutable
    Var {
        name: Spanned<SymbolId>,
        initializer: Option<Spanned<Expr>>,
        attributes: Vec<Spanned<Attribute>>,
        type_hint: Option<Spanned<Type>>,
        mutable: bool,
        is_public: bool, // module-level visibility. immutables can't be exported.
    },

    /// Class declaration
    Class(ClassDecl),

    /// Import declaration:
    ///
    /// `import "geometry" for Point, distance as dist`
    ///
    /// `import "geometry" as geo`
    ///
    /// `import "std/io"`
    Import {
        module: Spanned<String>,
        module_alias: Option<Spanned<SymbolId>>,
        names: Vec<ImportName>,
    },

    /// If condition: `if (condition) { then_branch } else { else_branch }`
    If {
        condition: Spanned<Expr>,
        then_branch: Box<Spanned<Stmt>>,
        else_branch: Option<Box<Spanned<Stmt>>>,
    },

    /// While branch:  `while (condition) body`
    While {
        condition: Spanned<Expr>,
        body: Box<Spanned<Stmt>>,
    },
    /// For branch: `for (x in y) body`
    For {
        variable: Spanned<SymbolId>,
        iterator: Spanned<Expr>,
        body: Box<Spanned<Stmt>>,
    },

    Break,
    Continue,
    Return(Option<Spanned<Expr>>),
    /// Function: `func foo( param:Type ):Never {}`
    Function(Function),
    /// Protocol declaration: `protocol Ordered {}`
    Protocol(ProtocolDecl),
}

#[cfg(test)]
mod ast_tests {
    use rook_common::symbol_from_usize;

    use super::*;
    use std::fmt::Debug;

    fn sym(n: usize) -> SymbolId {
        symbol_from_usize(n)
    }

    fn at<T>(value: T, start: usize, end: usize) -> Spanned<T> {
        (value, start..end)
    }

    fn sp<T>(value: T) -> Spanned<T> {
        at(value, 0, 1)
    }

    fn bx(expr: Expr) -> Box<Spanned<Expr>> {
        Box::new(sp(expr))
    }

    fn ident(n: usize) -> Spanned<Expr> {
        sp(Expr::Ident(sym(n)))
    }

    fn brk() -> Box<Spanned<Stmt>> {
        Box::new(sp(Stmt::Break))
    }

    /// A closure body: a list of statements.
    fn brk_body() -> Vec<Spanned<Stmt>> {
        vec![sp(Stmt::Break)]
    }

    fn param(n: usize) -> Spanned<Parameter> {
        sp(Parameter {
            name: sp(sym(n)),
            param_type: None,
        })
    }

    fn flag(n: usize) -> Attribute {
        Attribute {
            name: sp(sym(n)),
            body: AttributeBody::Flag,
            is_runtime: false,
            span: 0..1,
        }
    }

    fn method(n: usize) -> Method {
        Method {
            signature: sp(MethodSig::Named {
                name: sym(n),
                params: vec![],
            }),
            attributes: vec![],
            body: vec![],
            is_public: false,
            is_static: false,
            is_foreign: false,
            type_args: vec![],
            mutable: false,
            take: false,
            ret: None,
        }
    }

    fn class(n: usize) -> ClassDecl {
        ClassDecl {
            name: sp(sym(n)),
            parent: None,
            is_foreign: false,
            is_view: false,
            members: vec![],
            type_args: vec![],
            attributes: vec![],
        }
    }

    fn member(n: usize) -> Spanned<Member> {
        sp(Member::Method(method(n)))
    }

    fn field(n: usize) -> Member {
        Member::Field {
            name: sym(n),
            mutable: false,
            type_hint: None,
            initializer: None,
            attributes: vec![],
            is_static: false,
            is_volatile: false,
        }
    }

    fn protocol(n: usize) -> ProtocolDecl {
        ProtocolDecl {
            name: sp(sym(n)),
            members: vec![],
            type_args: vec![],
            attributes: vec![],
        }
    }

    fn var(n: usize) -> Stmt {
        Stmt::Var {
            name: sp(sym(n)),
            initializer: None,
            attributes: vec![],
            mutable: true,
            is_public: false,
            type_hint: None,
        }
    }

    /// Every item equals itself and differs from every other item.
    fn assert_all_distinct<T: PartialEq + Debug>(items: &[T]) {
        for (i, a) in items.iter().enumerate() {
            for (j, b) in items.iter().enumerate() {
                if i == j {
                    assert_eq!(a, b);
                } else {
                    assert_ne!(a, b, "items {i} and {j} compare equal");
                }
            }
        }
    }

    fn assert_clone_equal<T: Clone + PartialEq + Debug>(items: &[T]) {
        for item in items {
            assert_eq!(item, &item.clone());
        }
    }

    // One value per variant. The index functions below have no wildcard arm,
    // so adding a variant fails to compile until it is listed here and in
    // the index function.

    fn every_expr() -> Vec<Expr> {
        vec![
            Expr::Num(1.5),
            Expr::Integer(1),
            Expr::Int(1),
            Expr::Int8(1),
            Expr::Int16(1),
            Expr::Int64(1),
            Expr::UInt(1),
            Expr::UInt8(1),
            Expr::UInt16(1),
            Expr::UInt64(1),
            Expr::Float(1.5),
            Expr::Str("a".into()),
            Expr::Interpolation(vec![sp(Expr::Str("a".into()))]),
            Expr::Bool(true),
            Expr::Null,
            Expr::This,
            Expr::Ident(sym(1)),
            Expr::Field(sym(1)),
            Expr::StaticField(sym(1)),
            Expr::UnaryOp {
                op: UnaryOp::Neg,
                operand: bx(Expr::Int(1)),
            },
            Expr::BinaryOp {
                op: BinaryOp::Add,
                left: bx(Expr::Int(1)),
                right: bx(Expr::Int(2)),
            },
            Expr::LogicalOp {
                op: LogicalOp::And,
                left: bx(Expr::Bool(true)),
                right: bx(Expr::Bool(false)),
            },
            Expr::Is {
                value: bx(Expr::Ident(sym(1))),
                type_name: bx(Expr::Ident(sym(2))),
            },
            Expr::Assign {
                target: bx(Expr::Ident(sym(1))),
                value: bx(Expr::Int(1)),
            },
            Expr::CompoundAssign {
                op: BinaryOp::Add,
                target: bx(Expr::Ident(sym(1))),
                value: bx(Expr::Int(1)),
            },
            Expr::Call {
                receiver: None,
                receiver_type_args: vec![],
                method: sp(sym(1)),
                method_type_args: vec![],
                args: vec![],
                block_args: None,
                has_parens: true,
            },
            Expr::SuperCall {
                method: sp(sym(1)),
                args: vec![],
                has_parens: true,
            },
            Expr::Subscript {
                receiver: bx(Expr::Ident(sym(1))),
                index_args: vec![sp(Expr::Int(0))],
            },
            Expr::SubscriptSet {
                receiver: bx(Expr::Ident(sym(1))),
                index_args: vec![sp(Expr::Int(0))],
                value: bx(Expr::Int(1)),
            },
            Expr::FieldSet {
                receiver: None,
                field: sp(sym(1)),
                value: bx(Expr::Int(1)),
            },
            Expr::Conditional {
                condition: bx(Expr::Bool(true)),
                then_expr: bx(Expr::Int(1)),
                else_expr: bx(Expr::Int(2)),
            },
            Expr::ListLiteral(vec![sp(Expr::Int(1))]),
            Expr::MapLiteral(vec![(sp(Expr::Str("k".into())), sp(Expr::Int(1)))]),
            Expr::Range {
                from: bx(Expr::Int(1)),
                to: bx(Expr::Int(2)),
                inclusive: true,
            },
            Expr::Closure {
                params: vec![sp(sym(1))],
                body: brk_body(),
            },
            Expr::Move {
                params: vec![sp(sym(1))],
                body: brk_body(),
            },
            Expr::Unsafe(brk_body()),
        ]
    }

    fn expr_index(e: &Expr) -> usize {
        match e {
            Expr::Num(_) => 0,
            Expr::Integer(_) => 1,
            Expr::Int(_) => 2,
            Expr::Int8(_) => 3,
            Expr::Int16(_) => 4,
            Expr::Int64(_) => 5,
            Expr::UInt(_) => 6,
            Expr::UInt8(_) => 7,
            Expr::UInt16(_) => 8,
            Expr::UInt64(_) => 9,
            Expr::Float(_) => 10,
            Expr::Str(_) => 11,
            Expr::Interpolation(_) => 12,
            Expr::Bool(_) => 13,
            Expr::Null => 14,
            Expr::This => 15,
            Expr::Ident(_) => 16,
            Expr::Field(_) => 17,
            Expr::StaticField(_) => 18,
            Expr::UnaryOp { .. } => 19,
            Expr::BinaryOp { .. } => 20,
            Expr::LogicalOp { .. } => 21,
            Expr::Is { .. } => 22,
            Expr::Assign { .. } => 23,
            Expr::CompoundAssign { .. } => 24,
            Expr::Call { .. } => 25,
            Expr::SuperCall { .. } => 26,
            Expr::Subscript { .. } => 27,
            Expr::SubscriptSet { .. } => 28,
            Expr::FieldSet { .. } => 29,
            Expr::Conditional { .. } => 30,
            Expr::ListLiteral(_) => 31,
            Expr::MapLiteral(_) => 32,
            Expr::Range { .. } => 33,
            Expr::Closure { .. } => 34,
            Expr::Move { .. } => 35,
            Expr::Unsafe(_) => 36,
            Expr::Paren(_) => 37,
        }
    }

    fn every_stmt() -> Vec<Stmt> {
        vec![
            Stmt::Expr(sp(Expr::Null)),
            Stmt::Block(vec![]),
            Stmt::AttributeBlock {
                body: vec![],
                attributes: vec![sp(flag(1))],
            },
            var(1),
            Stmt::Class(class(1)),
            Stmt::Import {
                module: sp("m".into()),
                module_alias: None,
                names: vec![],
            },
            Stmt::If {
                condition: sp(Expr::Bool(true)),
                then_branch: brk(),
                else_branch: None,
            },
            Stmt::While {
                condition: sp(Expr::Bool(true)),
                body: brk(),
            },
            Stmt::For {
                variable: sp(sym(1)),
                iterator: ident(2),
                body: brk(),
            },
            Stmt::Break,
            Stmt::Continue,
            Stmt::Return(None),
        ]
    }

    fn stmt_index(s: &Stmt) -> usize {
        match s {
            Stmt::Expr(_) => 0,
            Stmt::Block(_) => 1,
            Stmt::AttributeBlock { .. } => 2,
            Stmt::Var { .. } => 3,
            Stmt::Class(_) => 4,
            Stmt::Import { .. } => 5,
            Stmt::If { .. } => 6,
            Stmt::While { .. } => 7,
            Stmt::For { .. } => 8,
            Stmt::Break => 9,
            Stmt::Continue => 10,
            Stmt::Return(_) => 11,
            Stmt::Function(_) => 12,
            Stmt::Protocol(_) => 13,
        }
    }

    fn every_sig() -> Vec<MethodSig> {
        vec![
            MethodSig::Named {
                name: sym(1),
                params: vec![],
            },
            MethodSig::Getter(sym(1)),
            MethodSig::Setter {
                name: sym(1),
                param: param(2),
                type_args: vec![],
            },
            MethodSig::Subscript(vec![param(1)]),
            MethodSig::SubscriptSetter {
                params: vec![param(1)],
                value_params: vec![param(2)],
            },
            MethodSig::Operator {
                op: MethodOps::Plus,
                params: vec![param(1)],
            },
            MethodSig::Construct {
                name: sym(1),
                params: vec![],
            },
        ]
    }

    fn sig_index(m: &MethodSig) -> usize {
        match m {
            MethodSig::Named { .. } => 0,
            MethodSig::Getter(_) => 1,
            MethodSig::Setter { .. } => 2,
            MethodSig::Subscript(_) => 3,
            MethodSig::SubscriptSetter { .. } => 4,
            MethodSig::Operator { .. } => 5,
            MethodSig::Construct { .. } => 6,
            MethodSig::Deinit => 7,
        }
    }

    fn every_method_op() -> Vec<MethodOps> {
        vec![
            MethodOps::Plus,
            MethodOps::Minus,
            MethodOps::Star,
            MethodOps::Slash,
            MethodOps::Percent,
            MethodOps::Lt,
            MethodOps::Gt,
            MethodOps::LtEq,
            MethodOps::GtEq,
            MethodOps::EqEq,
            MethodOps::BangEq,
            MethodOps::BitAnd,
            MethodOps::BitOr,
            MethodOps::BitXor,
            MethodOps::Shl,
            MethodOps::Shr,
            MethodOps::DotDot,
            MethodOps::TripleDot,
            MethodOps::Neg,
            MethodOps::Bang,
            MethodOps::Tilde,
        ]
    }

    fn method_op_index(op: &MethodOps) -> usize {
        match op {
            MethodOps::Plus => 0,
            MethodOps::Minus => 1,
            MethodOps::Star => 2,
            MethodOps::Slash => 3,
            MethodOps::Percent => 4,
            MethodOps::Lt => 5,
            MethodOps::Gt => 6,
            MethodOps::LtEq => 7,
            MethodOps::GtEq => 8,
            MethodOps::EqEq => 9,
            MethodOps::BangEq => 10,
            MethodOps::BitAnd => 11,
            MethodOps::BitOr => 12,
            MethodOps::BitXor => 13,
            MethodOps::Shl => 14,
            MethodOps::Shr => 15,
            MethodOps::DotDot => 16,
            MethodOps::TripleDot => 17,
            MethodOps::Neg => 18,
            MethodOps::Bang => 19,
            MethodOps::Tilde => 20,
        }
    }

    fn every_binary_op() -> Vec<BinaryOp> {
        vec![
            BinaryOp::Add,
            BinaryOp::Sub,
            BinaryOp::Mul,
            BinaryOp::Div,
            BinaryOp::Mod,
            BinaryOp::Lt,
            BinaryOp::Gt,
            BinaryOp::LtEq,
            BinaryOp::GtEq,
            BinaryOp::Eq,
            BinaryOp::NotEq,
            BinaryOp::BitAnd,
            BinaryOp::BitOr,
            BinaryOp::BitXor,
            BinaryOp::Shl,
            BinaryOp::Shr,
        ]
    }

    fn binary_op_count(op: &BinaryOp) -> usize {
        match op {
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Mod
            | BinaryOp::Lt
            | BinaryOp::Gt
            | BinaryOp::LtEq
            | BinaryOp::GtEq
            | BinaryOp::Eq
            | BinaryOp::NotEq
            | BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor
            | BinaryOp::Shl
            | BinaryOp::Shr => 1,
        }
    }

    // Variant coverage.

    #[test]
    fn every_expr_variant_is_listed_once_in_order() {
        let indexes: Vec<usize> = every_expr().iter().map(expr_index).collect();
        assert_eq!(indexes, (0..indexes.len()).collect::<Vec<_>>());
    }

    #[test]
    fn every_stmt_variant_is_listed_once_in_order() {
        let indexes: Vec<usize> = every_stmt().iter().map(stmt_index).collect();
        assert_eq!(indexes, (0..indexes.len()).collect::<Vec<_>>());
    }

    #[test]
    fn every_method_sig_variant_is_listed_once_in_order() {
        let indexes: Vec<usize> = every_sig().iter().map(sig_index).collect();
        assert_eq!(indexes, (0..indexes.len()).collect::<Vec<_>>());
    }

    #[test]
    fn every_method_op_is_listed_once_in_order() {
        let indexes: Vec<usize> = every_method_op().iter().map(method_op_index).collect();
        assert_eq!(indexes, (0..indexes.len()).collect::<Vec<_>>());
    }

    #[test]
    fn every_binary_op_is_listed() {
        let ops = every_binary_op();
        assert_eq!(ops.iter().map(binary_op_count).sum::<usize>(), ops.len());
    }

    #[test]
    fn variants_are_pairwise_distinct() {
        assert_all_distinct(&every_expr());
        assert_all_distinct(&every_stmt());
        assert_all_distinct(&every_sig());
        assert_all_distinct(&every_method_op());
        assert_all_distinct(&every_binary_op());
        assert_all_distinct(&[UnaryOp::Neg, UnaryOp::Not, UnaryOp::BNot]);
        assert_all_distinct(&[LogicalOp::Or, LogicalOp::And]);
    }

    #[test]
    fn variants_clone_to_equal_values() {
        assert_clone_equal(&every_expr());
        assert_clone_equal(&every_stmt());
        assert_clone_equal(&every_sig());
    }

    // Literals.

    #[test]
    fn integer_literals_of_different_width_are_distinct() {
        assert_all_distinct(&[
            Expr::Int(7),
            Expr::Int8(7),
            Expr::Int16(7),
            Expr::Int64(7),
            Expr::UInt(7),
            Expr::UInt8(7),
            Expr::UInt16(7),
            Expr::UInt64(7),
            Expr::Num(7.0),
            Expr::Integer(7),
            Expr::Float(7.0),
        ]);
    }

    #[test]
    fn integer_literals_hold_their_type_limits() {
        let limits = [
            Expr::Int(i32::MIN),
            Expr::Int(i32::MAX),
            Expr::Int8(i8::MIN),
            Expr::Int8(i8::MAX),
            Expr::Int16(i16::MIN),
            Expr::Int16(i16::MAX),
            Expr::Int64(i64::MIN),
            Expr::Int64(i64::MAX),
            Expr::UInt(u32::MAX),
            Expr::UInt8(u8::MAX),
            Expr::UInt16(u16::MAX),
            Expr::UInt64(u64::MAX),
        ];
        assert_all_distinct(&limits);
        assert_clone_equal(&limits);
    }

    #[test]
    fn float_equality_follows_ieee() {
        assert_ne!(Expr::Num(f64::NAN), Expr::Num(f64::NAN));
        assert_ne!(Expr::Float(f32::NAN), Expr::Float(f32::NAN));
        assert_eq!(Expr::Num(0.0), Expr::Num(-0.0));
        assert_eq!(Expr::Num(f64::INFINITY), Expr::Num(f64::INFINITY));
        assert_ne!(Expr::Num(f64::INFINITY), Expr::Num(f64::NEG_INFINITY));
    }

    #[test]
    fn a_cloned_nan_expression_is_not_equal_to_its_source() {
        let expr = Expr::UnaryOp {
            op: UnaryOp::Neg,
            operand: bx(Expr::Num(f64::NAN)),
        };
        assert_ne!(expr, expr.clone());
    }

    #[test]
    fn string_literals_compare_by_content() {
        assert_eq!(Expr::Str(String::new()), Expr::Str(String::new()));
        assert_ne!(Expr::Str(String::new()), Expr::Str(" ".into()));
        assert_eq!(
            Expr::Str("h\u{e9}llo".into()),
            Expr::Str("h\u{e9}llo".into())
        );
        assert_ne!(Expr::Str("e\u{301}".into()), Expr::Str("\u{e9}".into()));
        assert_ne!(Expr::Str("a".into()), Expr::Str("A".into()));
    }

    #[test]
    fn interpolation_order_and_length_matter() {
        let a = Expr::Interpolation(vec![sp(Expr::Str("hi ".into())), ident(1)]);
        let swapped = Expr::Interpolation(vec![ident(1), sp(Expr::Str("hi ".into()))]);
        let longer = Expr::Interpolation(vec![
            sp(Expr::Str("hi ".into())),
            ident(1),
            sp(Expr::Str("!".into())),
        ]);
        assert_all_distinct(&[a, swapped, longer, Expr::Interpolation(vec![])]);
    }

    #[test]
    fn identifier_kinds_with_the_same_symbol_are_distinct() {
        assert_all_distinct(&[
            Expr::Ident(sym(3)),
            Expr::Field(sym(3)),
            Expr::StaticField(sym(3)),
            Expr::Ident(sym(4)),
        ]);
    }

    // Operators.

    #[test]
    fn binary_operand_order_matters() {
        let make = |l, r| Expr::BinaryOp {
            op: BinaryOp::Sub,
            left: bx(Expr::Int(l)),
            right: bx(Expr::Int(r)),
        };
        assert_eq!(make(1, 2), make(1, 2));
        assert_ne!(make(1, 2), make(2, 1));
    }

    #[test]
    fn binary_operator_changes_equality() {
        let make = |op| Expr::BinaryOp {
            op,
            left: bx(Expr::Int(1)),
            right: bx(Expr::Int(2)),
        };
        let all: Vec<Expr> = every_binary_op().into_iter().map(make).collect();
        assert_all_distinct(&all);
    }

    #[test]
    fn compound_assign_differs_from_assign_and_binary() {
        let target = || bx(Expr::Ident(sym(1)));
        let value = || bx(Expr::Int(1));
        let plain = Expr::Assign {
            target: target(),
            value: value(),
        };
        let compound = Expr::CompoundAssign {
            op: BinaryOp::Add,
            target: target(),
            value: value(),
        };
        let other_op = Expr::CompoundAssign {
            op: BinaryOp::Sub,
            target: target(),
            value: value(),
        };
        assert_all_distinct(&[plain, compound, other_op]);
    }

    #[test]
    fn logical_and_binary_operators_do_not_mix() {
        let logical = Expr::LogicalOp {
            op: LogicalOp::And,
            left: bx(Expr::Int(1)),
            right: bx(Expr::Int(2)),
        };
        let binary = Expr::BinaryOp {
            op: BinaryOp::BitAnd,
            left: bx(Expr::Int(1)),
            right: bx(Expr::Int(2)),
        };
        assert_ne!(logical, binary);
    }

    // Calls, subscripts and fields.

    fn call(receiver: Option<Box<Spanned<Expr>>>, has_parens: bool, block: bool) -> Expr {
        Expr::Call {
            receiver,
            method: sp(sym(1)),
            receiver_type_args: vec![],
            method_type_args: vec![],
            args: vec![],
            block_args: block.then(|| {
                bx(Expr::Closure {
                    params: vec![],
                    body: brk_body(),
                })
            }),
            has_parens,
        }
    }

    #[test]
    fn call_distinguishes_receiver_parens_and_block() {
        assert_all_distinct(&[
            call(None, true, false),
            call(None, false, false),
            call(None, true, true),
            call(Some(bx(Expr::This)), true, false),
            call(Some(bx(Expr::Null)), true, false),
        ]);
    }

    #[test]
    fn call_arguments_compare_in_order() {
        let make = |args: Vec<Spanned<Expr>>| Expr::Call {
            receiver: None,
            method: sp(sym(1)),
            receiver_type_args: vec![],
            method_type_args: vec![],
            args,
            block_args: None,
            has_parens: true,
        };
        let ab = make(vec![ident(1), ident(2)]);
        assert_eq!(ab, make(vec![ident(1), ident(2)]));
        assert_ne!(ab, make(vec![ident(2), ident(1)]));
        assert_ne!(ab, make(vec![ident(1)]));
        assert_ne!(make(vec![]), ab);
    }

    #[test]
    fn super_call_parens_matter() {
        let make = |has_parens| Expr::SuperCall {
            method: sp(sym(1)),
            args: vec![],
            has_parens,
        };
        assert_ne!(make(true), make(false));
    }

    #[test]
    fn subscript_get_set_and_arity_are_distinct() {
        let get = |n: usize| Expr::Subscript {
            receiver: bx(Expr::Ident(sym(1))),
            index_args: (0..n).map(|i| sp(Expr::Int(i as i32))).collect(),
        };
        let set = Expr::SubscriptSet {
            receiver: bx(Expr::Ident(sym(1))),
            index_args: vec![sp(Expr::Int(0))],
            value: bx(Expr::Int(9)),
        };
        assert_all_distinct(&[get(0), get(1), get(2), set]);
    }

    #[test]
    fn field_set_receiver_is_optional() {
        let make = |receiver| Expr::FieldSet {
            receiver,
            field: sp(sym(1)),
            value: bx(Expr::Int(1)),
        };
        assert_all_distinct(&[make(None), make(Some(sp(sym(2)))), make(Some(sp(sym(3))))]);
    }

    // Literals, ranges and closures.

    #[test]
    fn list_and_map_literals_keep_order_and_duplicates() {
        let list = |xs: &[i32]| Expr::ListLiteral(xs.iter().map(|&x| sp(Expr::Int(x))).collect());
        assert_all_distinct(&[
            list(&[]),
            list(&[1]),
            list(&[1, 1]),
            list(&[1, 2]),
            list(&[2, 1]),
        ]);

        let entry = |k: &str, v: i32| (sp(Expr::Str(k.into())), sp(Expr::Int(v)));
        let map = |entries: Vec<(Spanned<Expr>, Spanned<Expr>)>| Expr::MapLiteral(entries);
        assert_all_distinct(&[
            map(vec![]),
            map(vec![entry("a", 1)]),
            map(vec![entry("a", 1), entry("a", 1)]),
            map(vec![entry("a", 1), entry("b", 2)]),
            map(vec![entry("b", 2), entry("a", 1)]),
        ]);
    }

    #[test]
    fn range_inclusive_flag_and_bounds_matter() {
        let make = |from, to, inclusive| Expr::Range {
            from: bx(Expr::Int(from)),
            to: bx(Expr::Int(to)),
            inclusive,
        };
        assert_all_distinct(&[
            make(1, 5, true),
            make(1, 5, false),
            make(1, 6, true),
            make(0, 5, true),
            make(5, 1, true),
        ]);
    }

    #[test]
    fn closure_and_move_with_the_same_parts_are_distinct() {
        let closure = Expr::Closure {
            params: vec![sp(sym(1))],
            body: brk_body(),
        };
        let owning = Expr::Move {
            params: vec![sp(sym(1))],
            body: brk_body(),
        };
        assert_ne!(closure, owning);
        assert_ne!(
            closure,
            Expr::Closure {
                params: vec![sp(sym(1)), sp(sym(2))],
                body: brk_body(),
            }
        );
        assert_ne!(
            closure,
            Expr::Closure {
                params: vec![sp(sym(1))],
                body: vec![sp(Stmt::Continue)],
            }
        );
    }

    #[test]
    fn unsafe_block_compares_its_body() {
        assert_eq!(Expr::Unsafe(brk_body()), Expr::Unsafe(brk_body()));
        assert_ne!(
            Expr::Unsafe(brk_body()),
            Expr::Unsafe(vec![sp(Stmt::Continue)])
        );
        assert_ne!(
            Expr::Unsafe(brk_body()),
            Expr::Closure {
                params: vec![],
                body: brk_body()
            }
        );
    }

    // Spans and ownership.

    #[test]
    fn spans_take_part_in_equality() {
        let a = Expr::Is {
            value: Box::new(at(Expr::Ident(sym(1)), 0, 1)),
            type_name: Box::new(at(Expr::Ident(sym(2)), 5, 8)),
        };
        let moved = Expr::Is {
            value: Box::new(at(Expr::Ident(sym(1)), 0, 1)),
            type_name: Box::new(at(Expr::Ident(sym(2)), 5, 9)),
        };
        assert_ne!(a, moved);
        assert_ne!(at(Expr::Null, 0, 4), at(Expr::Null, 1, 5));
        assert_eq!(at(Expr::Null, 0, 4), at(Expr::Null, 0, 4));
    }

    #[test]
    fn empty_and_adjacent_spans_are_representable() {
        assert_ne!(at(Expr::This, 3, 3), at(Expr::This, 3, 4));
        assert_eq!(at(Expr::This, 3, 3).1.len(), 0);
        assert_eq!(at(Expr::This, 0, usize::MAX).1.end, usize::MAX);
    }

    #[test]
    fn clone_is_deep() {
        let original = Expr::BinaryOp {
            op: BinaryOp::Add,
            left: bx(Expr::Int(1)),
            right: bx(Expr::ListLiteral(vec![sp(Expr::Int(2))])),
        };
        let mut copy = original.clone();
        if let Expr::BinaryOp { left, right, .. } = &mut copy {
            left.0 = Expr::Int(99);
            if let Expr::ListLiteral(items) = &mut right.0 {
                items.push(sp(Expr::Int(3)));
            }
        }
        assert_ne!(original, copy);
        let Expr::BinaryOp { left, right, .. } = &original else {
            unreachable!()
        };
        assert_eq!(left.0, Expr::Int(1));
        assert_eq!(right.0, Expr::ListLiteral(vec![sp(Expr::Int(2))]));
    }

    #[test]
    fn deeply_nested_expressions_clone_compare_and_drop() {
        let mut expr = Expr::Int(0);
        for _ in 0..500 {
            expr = Expr::UnaryOp {
                op: UnaryOp::Neg,
                operand: Box::new(sp(expr)),
            };
        }
        let copy = expr.clone();
        assert_eq!(expr, copy);
        assert!(format!("{expr:?}").starts_with("UnaryOp"));
    }

    // Declarations.

    // Mutability and optionality are part of the type, not of the parameter.
    #[test]
    fn parameter_names_and_types_matter() {
        fn typed(param_type: Type) -> Parameter {
            Parameter {
                param_type: Some(sp(param_type)),
                ..param(1).0
            }
        }
        let never = || Box::new(sp(Type::Never));
        let base = param(1).0;
        let plain = typed(Type::Never);
        let optional = typed(Type::Optional(never()));
        let shared = typed(Type::Ref(never()));
        let mutable = typed(Type::RefMut(never()));
        let renamed = param(2).0;
        assert_all_distinct(&[base, plain, optional, shared, mutable, renamed]);
    }

    #[test]
    fn bound_names_and_bindings_matter() {
        let bound = |n: usize, binding: Type| Type::Bound {
            name: sp(sym(n)),
            binding: Box::new(sp(binding)),
        };
        let base = bound(1, Type::Never);
        let renamed = bound(2, Type::Never);
        let rebound = bound(1, Type::Optional(Box::new(sp(Type::Never))));
        assert_all_distinct(&[base, renamed, rebound, Type::Never]);
    }

    #[test]
    fn method_sig_name_params_and_shape_matter() {
        let named = |params| MethodSig::Named {
            name: sym(1),
            params,
        };
        assert_all_distinct(&[
            named(vec![]),
            named(vec![param(1)]),
            named(vec![param(1), param(2)]),
            named(vec![param(2), param(1)]),
            MethodSig::Getter(sym(1)),
            MethodSig::Construct {
                name: sym(1),
                params: vec![],
            },
        ]);
    }

    #[test]
    fn operator_signature_depends_on_op_and_params() {
        let make = |op, params| MethodSig::Operator { op, params };
        assert_ne!(
            make(MethodOps::Minus, vec![]),
            make(MethodOps::Minus, vec![param(1)])
        );
        assert_ne!(
            make(MethodOps::Minus, vec![param(1)]),
            make(MethodOps::Plus, vec![param(1)])
        );
        assert_eq!(make(MethodOps::Neg, vec![]), make(MethodOps::Neg, vec![]));
    }

    #[test]
    fn method_modifier_flags_each_change_equality() {
        let base = method(1);
        let variants: Vec<Method> = vec![
            Method {
                is_public: true,
                ..method(1)
            },
            Method {
                is_static: true,
                ..method(1)
            },
            Method {
                is_foreign: true,
                ..method(1)
            },
            Method {
                mutable: true,
                ..method(1)
            },
            Method {
                take: true,
                ..method(1)
            },
            Method {
                body: vec![sp(Stmt::Break)],
                ..method(1)
            },
            Method {
                ret: Some(sp(Type::Never)),
                ..method(1)
            },
            Method {
                type_args: vec![sp(Type::TypeSelf(vec![]))],
                ..method(1)
            },
            Method {
                attributes: vec![sp(flag(1))],
                ..method(1)
            },
            method(2),
        ];
        assert_eq!(base, method(1));
        for (i, v) in variants.iter().enumerate() {
            assert_ne!(&base, v, "variant {i} equals the base method");
        }
        assert_all_distinct(&variants);
    }

    #[test]
    fn class_decl_fields_each_change_equality() {
        let base = class(1);
        let variants = vec![
            ClassDecl {
                parent: Some(sp(Type::Path {
                    path: vec![sp(sym(2))],
                    params: vec![],
                })),
                ..class(1)
            },
            ClassDecl {
                is_foreign: true,
                ..class(1)
            },
            ClassDecl {
                members: vec![member(1)],
                ..class(1)
            },
            ClassDecl {
                members: vec![sp(field(1))],
                ..class(1)
            },
            ClassDecl {
                type_args: vec![sp(Type::TypeSelf(vec![]))],
                ..class(1)
            },
            ClassDecl {
                attributes: vec![sp(flag(1))],
                ..class(1)
            },
            class(2),
        ];
        assert_eq!(base, class(1));
        for (i, v) in variants.iter().enumerate() {
            assert_ne!(&base, v, "variant {i} equals the base class");
        }
    }

    #[test]
    fn class_method_order_matters() {
        let make = |order: [usize; 2]| ClassDecl {
            members: order.iter().map(|&n| member(n)).collect(),
            ..class(1)
        };
        assert_eq!(make([1, 2]), make([1, 2]));
        assert_ne!(make([1, 2]), make([2, 1]));
    }

    #[test]
    fn class_field_order_matters() {
        let make = |order: [usize; 2]| ClassDecl {
            members: order.iter().map(|&n| sp(field(n))).collect(),
            ..class(1)
        };
        assert_eq!(make([1, 2]), make([1, 2]));
        assert_ne!(make([1, 2]), make([2, 1]));
    }

    #[test]
    fn class_members_keep_the_order_of_fields_and_methods() {
        let make = |fields_first: bool| {
            let mut members = vec![member(1), sp(field(1))];
            if fields_first {
                members.reverse();
            }
            ClassDecl {
                members,
                ..class(1)
            }
        };
        assert_eq!(make(false), make(false));
        assert_ne!(make(false), make(true));
    }

    // Members.

    #[test]
    fn member_variants_are_distinct() {
        let typed = Member::Field {
            name: sym(1),
            mutable: false,
            type_hint: Some(sp(Type::TypeSelf(vec![]))),
            initializer: None,
            attributes: vec![],
            is_static: false,
            is_volatile: false,
        };
        let initialized = Member::Field {
            name: sym(1),
            type_hint: None,
            mutable: false,
            initializer: Some(sp(Expr::Null)),
            attributes: vec![],
            is_static: false,
            is_volatile: false,
        };
        let both = Member::Field {
            name: sym(1),
            mutable: false,
            type_hint: Some(sp(Type::TypeSelf(vec![]))),
            initializer: Some(sp(Expr::Null)),
            attributes: vec![],
            is_static: false,
            is_volatile: false,
        };
        assert_all_distinct(&[
            Member::Method(method(1)),
            Member::Method(method(2)),
            field(1),
            field(2),
            typed,
            initialized,
            both,
        ]);
    }

    #[test]
    fn a_field_and_a_method_with_the_same_name_differ() {
        assert_ne!(Member::Method(method(1)), field(1));
    }

    #[test]
    fn a_field_initializer_must_match_to_compare_equal() {
        let make = |expr: Expr| Member::Field {
            name: sym(1),
            type_hint: None,
            mutable: false,
            initializer: Some(sp(expr)),
            attributes: vec![],
            is_static: false,
            is_volatile: false,
        };
        assert_eq!(make(Expr::Null), make(Expr::Null));
        assert_ne!(make(Expr::Null), make(Expr::Bool(true)));
    }

    #[test]
    fn a_member_method_compares_by_its_method() {
        let flagged = Method {
            is_static: true,
            ..method(1)
        };
        assert_eq!(Member::Method(method(1)), Member::Method(method(1)));
        assert_ne!(Member::Method(method(1)), Member::Method(flagged));
    }

    #[test]
    fn members_clone_to_equal_values() {
        assert_clone_equal(&[Member::Method(method(1)), field(1)]);
    }

    // Protocols.

    #[test]
    fn protocol_decl_fields_each_change_equality() {
        let base = protocol(1);
        let variants = vec![
            ProtocolDecl {
                members: vec![member(1)],
                ..protocol(1)
            },
            ProtocolDecl {
                members: vec![sp(field(1))],
                ..protocol(1)
            },
            ProtocolDecl {
                type_args: vec![sp(Type::TypeSelf(vec![]))],
                ..protocol(1)
            },
            ProtocolDecl {
                attributes: vec![sp(flag(1))],
                ..protocol(1)
            },
            protocol(2),
        ];
        assert_eq!(base, protocol(1));
        for (i, v) in variants.iter().enumerate() {
            assert_ne!(&base, v, "variant {i} equals the base protocol");
        }
        assert_all_distinct(&variants);
    }

    #[test]
    fn protocol_member_order_matters() {
        let make = |order: [usize; 2]| ProtocolDecl {
            members: order.iter().map(|&n| member(n)).collect(),
            ..protocol(1)
        };
        assert_eq!(make([1, 2]), make([1, 2]));
        assert_ne!(make([1, 2]), make([2, 1]));
    }

    #[test]
    fn protocol_members_keep_the_order_of_fields_and_methods() {
        let make = |fields_first: bool| {
            let mut members = vec![member(1), sp(field(1))];
            if fields_first {
                members.reverse();
            }
            ProtocolDecl {
                members: members,
                ..protocol(1)
            }
        };
        assert_eq!(make(false), make(false));
        assert_ne!(make(false), make(true));
    }

    #[test]
    fn a_protocol_statement_compares_by_its_declaration() {
        assert_eq!(Stmt::Protocol(protocol(1)), Stmt::Protocol(protocol(1)));
        assert_ne!(Stmt::Protocol(protocol(1)), Stmt::Protocol(protocol(2)));
        assert_ne!(Stmt::Protocol(protocol(1)), Stmt::Class(class(1)));
    }

    #[test]
    fn protocols_clone_to_equal_values() {
        let full = ProtocolDecl {
            members: vec![member(1), sp(field(2))],
            type_args: vec![sp(Type::TypeSelf(vec![]))],
            attributes: vec![sp(flag(1))],
            ..protocol(1)
        };
        assert_clone_equal(&[protocol(1), full]);
    }

    // Attributes.

    #[test]
    fn attribute_bodies_are_distinct() {
        let value = |lit| AttributeBody::Value(sp(lit));
        let group = |pairs: Vec<(usize, AttributeLiteral)>| {
            AttributeBody::Group(
                pairs
                    .into_iter()
                    .map(|(k, v)| (sp(sym(k)), sp(v)))
                    .collect(),
            )
        };
        assert_all_distinct(&[
            AttributeBody::Flag,
            value(AttributeLiteral::Num(1.0)),
            value(AttributeLiteral::Num(2.0)),
            value(AttributeLiteral::Integer(1)),
            value(AttributeLiteral::Str("1".into())),
            value(AttributeLiteral::Bool(true)),
            value(AttributeLiteral::Null),
            value(AttributeLiteral::Ident(sym(1))),
            group(vec![]),
            group(vec![(1, AttributeLiteral::Null)]),
            group(vec![
                (1, AttributeLiteral::Null),
                (2, AttributeLiteral::Null),
            ]),
            group(vec![
                (2, AttributeLiteral::Null),
                (1, AttributeLiteral::Null),
            ]),
        ]);
    }

    #[test]
    fn attribute_literal_variants_are_distinct() {
        assert_all_distinct(&[
            AttributeLiteral::Num(0.0),
            AttributeLiteral::Integer(0),
            AttributeLiteral::Str(String::new()),
            AttributeLiteral::Bool(false),
            AttributeLiteral::Null,
            AttributeLiteral::Ident(sym(0)),
        ]);
    }

    #[test]
    fn attribute_runtime_flag_name_and_span_matter() {
        let base = flag(1);
        assert_eq!(base, flag(1));
        assert_ne!(
            base,
            Attribute {
                is_runtime: true,
                ..flag(1)
            }
        );
        assert_ne!(
            base,
            Attribute {
                span: 0..2,
                ..flag(1)
            }
        );
        assert_ne!(base, flag(2));
    }

    // Statements and modules.

    #[test]
    fn if_else_branch_presence_matters() {
        let make = |else_branch| Stmt::If {
            condition: sp(Expr::Bool(true)),
            then_branch: brk(),
            else_branch,
        };
        assert_all_distinct(&[
            make(None),
            make(Some(brk())),
            make(Some(Box::new(sp(Stmt::Continue)))),
        ]);
    }

    #[test]
    fn return_with_and_without_value_are_distinct() {
        assert_all_distinct(&[
            Stmt::Return(None),
            Stmt::Return(Some(sp(Expr::Null))),
            Stmt::Return(Some(sp(Expr::Int(0)))),
        ]);
    }

    #[test]
    fn var_flags_and_initializer_matter() {
        let base = var(1);
        let Stmt::Var { .. } = &base else {
            unreachable!()
        };
        let with = |f: fn(&mut Stmt)| {
            let mut s = var(1);
            f(&mut s);
            s
        };
        let variants = vec![
            with(|s| {
                if let Stmt::Var { mutable, .. } = s {
                    *mutable = false
                }
            }),
            with(|s| {
                if let Stmt::Var { is_public, .. } = s {
                    *is_public = true
                }
            }),
            with(|s| {
                if let Stmt::Var { initializer, .. } = s {
                    *initializer = Some(sp(Expr::Null))
                }
            }),
            with(|s| {
                if let Stmt::Var { attributes, .. } = s {
                    attributes.push(sp(flag(1)))
                }
            }),
            var(2),
        ];
        for (i, v) in variants.iter().enumerate() {
            assert_ne!(&base, v, "variant {i} equals the base var");
        }
        assert_eq!(base, var(1));
    }

    #[test]
    fn block_nesting_is_not_flattened() {
        let flat = Stmt::Block(vec![sp(Stmt::Break), sp(Stmt::Continue)]);
        let nested = Stmt::Block(vec![sp(Stmt::Block(vec![
            sp(Stmt::Break),
            sp(Stmt::Continue),
        ]))]);
        assert_all_distinct(&[Stmt::Block(vec![]), flat, nested]);
    }

    #[test]
    fn import_forms_are_distinct() {
        let import = |alias: Option<usize>, names: Vec<ImportName>| Stmt::Import {
            module: sp("geometry".into()),
            module_alias: alias.map(|n| sp(sym(n))),
            names,
        };
        let name = |n: usize, alias: Option<usize>| ImportName {
            name: sp(sym(n)),
            alias: alias.map(|a| sp(sym(a))),
        };
        assert_all_distinct(&[
            import(None, vec![]),
            import(Some(1), vec![]),
            import(Some(2), vec![]),
            import(None, vec![name(1, None)]),
            import(None, vec![name(1, Some(2))]),
            import(None, vec![name(1, None), name(2, None)]),
            import(None, vec![name(2, None), name(1, None)]),
            Stmt::Import {
                module: sp("other".into()),
                module_alias: None,
                names: vec![],
            },
        ]);
    }

    #[test]
    fn module_is_an_ordered_list_of_spanned_statements() {
        let module: Module = vec![
            at(Stmt::Class(class(1)), 0, 20),
            at(var(2), 21, 30),
            at(Stmt::Return(None), 31, 38),
        ];
        assert_eq!(module, module.clone());
        assert_eq!(Module::new(), Module::new());

        let mut reordered = module.clone();
        reordered.swap(0, 2);
        assert_ne!(module, reordered);

        let mut respanned = module.clone();
        respanned[1].1 = 21..31;
        assert_ne!(module, respanned);

        let mut shorter = module.clone();
        shorter.pop();
        assert_ne!(module, shorter);
    }

    // Debug output.

    #[test]
    fn debug_output_names_variants_and_symbols() {
        assert_eq!(format!("{:?}", Expr::Null), "Null");
        let symbol = sym(3);
        assert_eq!(
            format!("{:?}", Expr::Ident(symbol)),
            format!("Ident({symbol:?})")
        );
        assert_eq!(format!("{:?}", MethodOps::TripleDot), "TripleDot");
        let text = format!(
            "{:?}",
            Expr::Range {
                from: bx(Expr::Int(1)),
                to: bx(Expr::Int(2)),
                inclusive: false
            }
        );
        assert!(text.contains("Range") && text.contains("inclusive: false"));
    }
}
