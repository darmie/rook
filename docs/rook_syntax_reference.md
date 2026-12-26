# Rook syntax reference

This is the complete concrete syntax of Rook, tagged by tier from L0 to L6, with one consolidated grammar that the parser milestone implements directly.

## Conventions

The parser is written once, at milestone M1, and accepts the syntax of every tier. The checker then rejects constructs from tiers the current backend does not implement yet, with a "not yet supported" error that names the tier. This keeps source files stable while the compiler grows.

This document defines syntax only. What a construct means, and which checks apply to it, is in the Rook language specification. Where that specification left a form open, this reference fixes it and marks it **Proposed** so you can review it.

| Notation | Meaning |
| --- | --- |
| `"func"` | a literal token |
| `name` | a nonterminal, defined elsewhere in the grammar |
| `a b` | `a` followed by `b` |
| `a \| b` | `a` or `b` |
| `[ a ]` | `a` is optional |
| `{ a }` | `a` repeated zero or more times |
| `( a b )` | grouping |
| `NL` | a newline that ends a statement (see Lexical structure) |
| `(* text *)` | a comment inside the grammar |

| Tag | Meaning |
| --- | --- |
| `[L0]` to `[L6]` | the tier that introduces the construct |
| Specified | stated in the language specification |
| Proposed | added by this reference; the specification was silent or open |

## Lexical structure

Source is UTF-8 text. The lexer turns it into tokens by maximal munch, with the exceptions listed under Tokens. Whitespace separates tokens and is otherwise ignored, except that a newline can end a statement.

### Comments

- `//` runs to the end of the line.
- `/* ... */` can span lines and nests: `/* a /* b */ c */` is one comment. \[L0, Specified\]
- `///` at the start of a declaration is a doc comment and is kept in the syntax tree for tools. To the compiler it is otherwise an ordinary `//` comment. \[L0, Proposed\]
- `//!` is a module doc comment. It documents the file that contains it, not the declaration after it. All `//!` lines in a file are joined in source order and kept in the syntax tree for tools. To the compiler it is otherwise an ordinary `//` comment. \[L0, Proposed\]

### Statement termination

A newline ends a statement unless the line is obviously unfinished. A newline is ignored when:

- the previous token is a binary operator, `(`, `[`, `{`, `,` or `.` \[Specified\];
- the next non-blank token is `.`, so a method chain can start each line with a dot \[Proposed\];
- the next non-blank token is `else`, so `else` can follow the `}` of an `if` on a new line \[Proposed\].

A `;` also ends a statement and lets several statements share a line. A `;` directly after a newline, or two in a row, is an empty statement and is ignored. \[Proposed\]

Statements and class members can also share a line without a `;` when the next token cannot continue the previous one, as in `{ var tag: U8  var size: U32 }`. The parser always continues the current construct when it can. If the next statement starts with `(`, `[`, `+`, `-` or `.`, put a `;` or a newline before it. \[Proposed\]

A newline inside `( )` or `[ ]` is always ignored. Inside `{ }` it ends statements as usual.

### Identifiers and visibility

```
ident      = ( letter | "_" ) { letter | digit | "_" }   (* not a keyword *)
letter     = any Unicode letter (XID_Start)
digit      = "0" .. "9"
```

- A name that starts with `_` is private to its module, or to its class when it names a member or field. `__` starts a private static. \[Specified\]
- A lone `_` is the discard name. It is allowed as a pattern in `let _ = e`, as a parameter name and as a `for` variable, and it never binds. \[Specified\]
- Case is a convention, not a rule: types and protocols use `UpperCamel`, everything else `lowerCamel`. The parser does not check it. \[Proposed\]

### Keywords

| Role | Words |
| --- | --- |
| Declarations | `class construct foreign func import let protocol static var view` |
| Control flow | `break continue else for if in return while` |
| Values | `false null super this true` |
| Operators and types | `as is with` |
| Ownership and systems | `move mut take unsafe volatile` |

The set is exactly the one in the language specification, and none of these words can be used as an identifier. Three further words are contextual: `from` is a keyword only directly after a return type, `get` and `set` are not keywords at all, and `Self`, `Never`, `Func` and `Block` are reserved type names that cannot be redeclared. \[Proposed\]

### Number literals

```
number     = decimal | hex | binary
decimal    = digits [ "." digits ] [ exponent ]
exponent   = ( "e" | "E" ) [ "+" | "-" ] digits
hex        = "0x" hexdigit { hexdigit | "_" }
binary     = "0b" ( "0" | "1" ) { "0" | "1" | "_" }       (* Proposed *)
digits     = digit { digit | "_" }
```

- `_` is a digit separator and must sit between two digits: `1_000` is valid, `1_` and `_1` are not (`_1` is an identifier).
- A `.` makes a literal fractional only when a digit follows it, so `1..5` is a range and `3.toString` is a method call on `3`.
- A literal has no sign. `-5` is unary minus applied to `5`.
- A literal has no type suffix. Its numeric type comes from the expected type, as the specification describes in L1.

### String literals

```
string     = "\"" { char | escape | interp } "\""
           | "\"\"\"" { any char, no escapes, no interpolation } "\"\"\""
escape     = "\\" ( "0" | "a" | "b" | "e" | "f" | "n" | "r" | "t" | "v" | "\\" | "\"" | "%"
                  | "x" hexdigit hexdigit
                  | "u{" hexdigit {hexdigit} "}" )
interp     = "%(" expr ")"
```

- `\n \t \\ \" \%` are Specified. `\0`, `\a`, `\b`, `\e`, `\f`, `\r`, `\v`, `\xHH` and `\u{...}` are Proposed.
- `\a` (alert), `\b` (backspace), `\e` (escape), `\f` (form feed) and `\v` (vertical tab) come from Wren.
- `\xHH` takes exactly two hex digits and names a code point from U+0000 to U+00FF.
- `\u{...}` takes hex digits and names any Unicode code point, as in `\u{1F600}`. A surrogate or a value above `10FFFF` is an error.
- Any other escape is an error.
- `%(expr)` evaluates `expr` and inserts its `toString`. The expression can contain strings that themselves interpolate, to any depth.
- A triple-quoted string is raw: backslashes and `%(` mean themselves. It may span lines. If the opening `"""` is followed directly by a newline, that newline is not part of the string. \[Proposed\]
- There is no character literal. A single code point is a `String` of one code point, or a `U32` written as a number.

### Tokens

```
punctuation:  ( ) [ ] { } , . : ; # ? | & ..  ...
arithmetic:   + - * / %
bitwise:      & | ^ ~ << >>
comparison:   == != < <= > >=
logical:      && || !
assignment:   = (and the compound forms below)
```

There are compound assignment operators (`+=` and the like). This is Proposed: the language specification had none. The full set is listed below. && and || have no compound forms, because they short-circuit.

```
compound:     += -= *= /= %= &= |= ^= <<= >>=
```

`a op= b` means `a = a op b`, except that the place `a` is evaluated once. So `xs[next()] += 1` calls `next()` one time. It uses the ordinary operator method, so a class that defines `+` gets `+=` for free. The left side must be a place, as for `=`. \[Proposed\]

In type context the lexer splits `>=` and `>>=` into separate `>` tokens, the same way it splits `>>`, so `var x: List<List<Num>>= ...` is legal, though a space before `=` reads better.

Three tokens depend on context, and the lexer never decides them alone:

- `>>` is read as two `>` tokens when the parser is inside a type argument list, so `List<List<Num>>` parses. Everywhere else it is the shift operator.
- `|` opens and closes a closure parameter list when it is the first token after the `{` of a block, and is the bitwise or operator everywhere else.
- `&` is the borrow marker in a type and a bitwise and in an expression. `?` is the option marker at the start of a type, the postfix propagation operator and the conditional operator in an expression. The next chapters say how the parser tells these apart.

## Types

A type is written after a colon, both on a name (`x: Num`) and on a function result (`area(r: Num): Num`). Every type form fits one grammar:

```
type       = [ "?" ] primary                          (* Option *)
primary    = path [ typeargs ]
           | "Func" "(" [ typelist ] ")" [ ":" type ]
           | "Block" "(" [ typelist ] ")" [ ":" type ]
           | "&" [ "mut" ] type                       (* borrow, return types only *)
           | "Never" | "Self" | "_"
           | "(" type ")"
path       = ident { "." ident }                     (* module.Type *)
typeargs   = "<" typearg { "," typearg } [ "," ] ">"
typearg    = type | integer | string                 (* integer, string: const argument *)
typelist   = type { "," type }
```

| Form | Example | Tier |
| --- | --- | --- |
| Named type | `Point`, `String`, `Num` | L0 |
| Generic application | `List<Num>`, `Map<String, Point>` | L1 |
| Option | `?Point` | L1 |
| Function value | `Func(Num, Num): Num` | L1 |
| Typed fiber | `Fiber<Num, String>` | L1 |
| Never returns | `Never` | L1 |
| Non-escaping block | `Block(Num)` | L2 |
| Borrow result | `&String`, `&mut List<Num>` | L3 |
| Raw pointer | `Ptr<Header>` | L4 |
| Fixed array | `Array<U64, 8>` | L4 |
| Sized numerics | `Int`, `Int64`, `Float`, `Double`, `UInt8`, `I32`, `USize` | L1, L4 |
| Module-qualified (Proposed) | `geometry.Point` | L0 |

### Rules

- A `?` in front of a type makes an option: `?Point`. `??T` is a syntax error, because an option of an option has no use here. \[Proposed\]
- `?` applies to the whole type after it, so `?Func(Num): Num` is an option of a function type, and `Func(Num): ?Num` is a function returning an option. Neither needs parentheses. \[Proposed\]
- A `?` after a type is never part of it, so `x is Num ? a : b` reads as the conditional operator. \[Proposed\]
- A function type with no result type returns `Null`, the same as a function declaration with no result type.
- `Func(...)` is an owned closure value that can escape. `Block(...)` is a parameter type only and means a closure that is used during the call and cannot be stored. \[Specified\]
- `&T` and `&mut T` are written only as a function's result type, where they say the result borrows from an argument. The parser accepts them in any type position so error messages can be good. The L3 checker rejects them everywhere else. \[Specified\]
- `_` asks the compiler to infer that part of the type: `var xs: List<_> = List.new()`. It is an error in a declaration's signature. \[Proposed\]
- `Self` is the implementing type inside a `protocol`, and the enclosing class inside a `class`.
- A number or a string in a type argument list is a const argument, as in `Array<U64, 8>` and `Tagged<"user">`. Only integer literals, string literals without interpolation and `let` constants known at compile time are allowed. \[L4, Proposed\]
- A type argument list can end with a comma: `Map<K, V,>`. \[Proposed\]
- `>>` closes two nested argument lists: `List<List<Num>>`. The lexer splits it in type context (see Lexical structure).

### Type parameters and bounds

A declaration introduces type parameters in angle brackets after its name:

```
typeparams = "<" typeparam { "," typeparam } ">"
typeparam  = ident [ ":" bound ]
bound      = path [ typeargs ] { "with" path [ typeargs ] }   (* several bounds: Proposed *)
```

```
func max<T: Comparable>(a: T, b: T): T { a < b ? b : a }
func dedupe<T: Hashable with Copy>(xs: List<T>): List<T> { ... }
class Stack<T> { ... }
protocol Iterable<T> { ... }
```

Type parameters can appear on `func`, `class`, `foreign class`, `view class` and `protocol` declarations, and on methods. They are inferred at call sites. Explicit arguments are written `max<Num>(a, b)`; how the parser tells that from a comparison is in Disambiguation.

## Expressions

Operators bind as the table shows, from tightest (level 1) to loosest. Binary operators associate to the left unless the table says otherwise.

| Level | Operators | Association | Notes |
| --- | --- | --- | --- |
| 1 | call `f(x)`, member `a.b`, subscript `a[i]`, propagate `e?` | left | `e?` is L1 |
| 2 | unary `-` `!` `~` | right |  |
| 3 | `*` `/` `%` | left |  |
| 4 | `+` `-` | left |  |
| 5 | `..` `...` | none | `..` includes the end, `...` excludes it, as in Wren |
| 6 | `<<` `>>` | left |  |
| 7 | `&` | left |  |
| 8 | `^` | left |  |
| 9 | `\|` | left |  |
| 10 | `<` `<=` `>` `>=` | none | `a < b < c` is a syntax error, not a chain |
| 11 | `is` | none | right operand is a type |
| 12 | `==` `!=` | none |  |
| 13 | `&&` | left | short-circuits |
| 14 | `\|\|` | left | short-circuits |
| 15 | `c ? a : b` | right |  |
| 16 | `=` | right | assigns; compound forms such as += share this level |

"None" for levels 5, 10, 11 and 12 is Proposed. The specification gave the levels and left chaining open. Making chaining an error costs nothing now and can be relaxed later.

### Grammar

```
expr       = assign
assign     = cond [ assignop assign ]                    (* left side must be a place *)
cond       = or [ "?" expr ":" cond ]
or         = and { "||" and }
and        = equality { "&&" equality }
equality   = isexpr [ ( "==" | "!=" ) isexpr ]
isexpr     = compare [ "is" type ]
compare    = bitor [ ( "<" | "<=" | ">" | ">=" ) bitor ]
bitor      = bitxor { "|" bitxor }
bitxor     = bitand { "^" bitand }
bitand     = shift { "&" shift }
shift      = range { ( "<<" | ">>" ) range }
range      = additive [ ( ".." | "..." ) additive ]
additive   = mult { ( "+" | "-" ) mult }
mult       = unary { ( "*" | "/" | "%" ) unary }
unary      = ( "-" | "!" | "~" ) unary | postfix
postfix    = primary { call | "." ident [ typeargs ] [ call ] | "[" args "]" | "?" }
call       = "(" [ args ] ")" [ block ] | block
args       = arg { "," arg }
arg        = [ "mut" ] expr
place      = ident | postfix "." ident | postfix "[" args "]"
```

`assignop` is `=` or one of the compound operators listed under Tokens. The full production is in the complete grammar.

The `?` at the end of `postfix` is the propagation operator. The `?` inside `cond` is the conditional. How the parser tells them apart is under Disambiguation.

### Primary expressions

```
primary    = number | string | "true" | "false" | "null" | "this"
           | ident [ typeargs ]
           | "super" "." ident [ call ]
           | "super" call                            (* constructor chaining *)
           | "[" [ args ] "]"                        (* list *)
           | "{" [ entry { "," entry } ] "}"         (* map *)
           | closure
           | "unsafe" blockbody                       (* L4 *)
           | "(" expr ")"
entry      = expr ":" expr
closure    = [ "move" ] "{" [ "|" [ params ] "|" [ ":" type ] ] body "}"
```

| Form | Example | Notes |
| --- | --- | --- |
| List literal | `[1, 2, 3]`, `[]` | element type inferred, or from the expected type |
| Map literal | `{ "a": 1, "b": 2 }`, `{}` | `{}` with nothing inside is the empty map |
| Closure | `{ \|x: Num\| x * 2 }` | parameters between bars; last expression is the result |
| Owning closure | `move { \|e\| e + base }` | moves every captured variable in (L2) |
| Trailing block | `items.each { \|i\| print(i) }` | a block after a call is its last argument |
| Constructor call | `Point.new(1, 2)` | any constructor name works: `Point.fromPolar(r, t)` |
| Getter | `p.x` | no parentheses |
| Setter | `p.x = 3` | calls `x=(v)` |
| Operator call | `a + b` | calls `a.+(b)`; `a[i]` calls `a.[](i)` |
| Exclusive argument | `fill(mut buf, 0)` | `mut` at the call site marks an exclusive borrow (L2) |
| Type test | `x is Point` | true for the class or a subclass |
| Unsafe block | `unsafe { p.read() }` | an expression, so `let v = unsafe { p.read() }` works \[L4, Proposed\] |

### Calls and blocks

- A call needs parentheses. A getter does not. Whether a name is a getter or a method is fixed by its declaration, and the two are different members even when the name is the same.
- A block can follow the call's closing parenthesis or a getter-style member directly: `list.each { |x| ... }` and `Fiber.new { |x| ... }`. It becomes the last argument. If the callee takes a `Block` or `Func` as its last parameter, the block fills it.
- `f(a) { ... }` passes `a` and the block. `f { ... }` passes only the block.
- A subscript takes one or more arguments: `grid[x, y]`. \[Proposed\]
- Arguments are evaluated left to right. There are no named or default arguments.
- `mut` is written only before a plain place (a variable, a field or an element). `f(mut a + 1)` is a syntax error. A `take` argument has no marker. Whether it should is open question 1 in the language specification, and this reference assumes no marker.

### Maps, blocks and braces

A `{` in expression position means one of three things, decided with these rules in order. \[Proposed\]

1. `{` followed by `|` is a closure with parameters.
2. `{` followed by `}` is the empty map.
3. Otherwise the parser reads one expression after the `{`. If a `:` follows it, the literal is a map. If not, it is a closure with no parameters, and the expression is the first statement of its body.

A `{` after a call, as in `f { ... }`, is always a trailing block. A `{` that starts a statement is a block statement, never a map.

## Statements and control flow

A statement is a binding, a control-flow form, a block, a jump or an expression. Conditions are always written in parentheses and must be `Bool`.

```
block      = "{" { statement } "}"
statement  = binding
           | "if" "(" expr ")" statement [ "else" statement ]
           | "while" "(" expr ")" statement
           | "for" "(" forvar "in" expr ")" statement
           | block
           | "break"
           | "continue"
           | "return" [ expr ]
           | fieldinit                                (* constructors only *)
           | expr                                     (* includes assignment *)
           | ";"                                      (* empty statement *)
binding    = ( "let" | "var" ) ident [ ":" type ] "=" expr
fieldinit  = ident ":" type "=" expr
forvar     = ident | "_"
```

| Statement | Example | Notes |
| --- | --- | --- |
| Immutable binding | `let r = 2` | cannot be assigned again |
| Mutable binding | `var total: Num = 0` | the type annotation is optional |
| Discard binding | `let _ = compute()` | evaluates and drops the value at once |
| Assignment | `total = total + r` | an expression, so `a = b = 0` is legal |
| If | `if (n > 0) { ... } else { ... }` | `else` binds to the nearest `if` |
| Else-if | `if (a) { ... } else if (b) { ... }` | `else` followed by another `if` statement |
| While | `while (i < n) { i = i + 1 }` |  |
| For | `for (x in items) { ... }` | iterates with `iterate` and `iteratorValue` |
| For over a range | `for (i in 0..n) { ... }` | allocates nothing |
| Break and continue | `break`, `continue` | leave or restart the innermost loop |
| Return | `return x`, `return` | a bare `return` before a newline returns `null` |
| Block | `{ let t = f() ... }` | opens a scope; locals drop in reverse order at its end |
| Unsafe block | `unsafe { p.write(1) }` | L4 |

### Rules

- A binding always has an initializer. There is no declaration without a value. \[Specified\]
- A name can shadow one from an outer scope. Declaring the same name twice in one scope is an error. \[Specified\]
- The body of `if`, `while` and `for` is a single statement, usually a block. A body on the same line is fine: `if (done) return`. \[Proposed\]
- A `return` takes its value from the same line. `return` at the end of a line returns `null`, and the next line is a new statement. \[Proposed\]
- `break` and `continue` have no labels. To leave nested loops, wrap them in a function or use a flag. \[Proposed\]
- `for` has exactly one loop variable, and it is `let`-like: the body cannot assign to it. `for (_ in 0...3)` runs three times without binding. \[Proposed\]
- There is no `switch` or `match`. Use `if` chains, or add an `is` test for class dispatch. Whether to add one is listed in the open questions. \[Proposed\]
- An expression statement whose value is not `Null` is allowed. A compiler warning for discarded values is a tooling matter, not a syntax rule.

A typed field initializer such as `_x: Num = x` is allowed only directly inside a constructor body. It declares the field `_x` and assigns it in one step, and is how the specification gives a field an explicit type without a separate declaration. \[Specified\]

### Top level of a file

A file is a module. Its items run once, in order, the first time the module is imported. Declarations and statements can be mixed, which is what makes small scripts work.

```
module     = { item }
item       = import | decl | statement
```

The next chapter defines `import` and `decl`.

## Declarations

A declaration introduces a name: an import, a module-level binding, a function, a class or a protocol. Any declaration can carry attributes in front of it.

```
decl       = { attr } ( import | binding | funcdecl | classdecl | protocoldecl )
attr       = "#" ident [ "=" attrvalue | "(" [ attrentry { "," attrentry } ] ")" ]
attrentry  = ident [ "=" attrvalue ]
attrvalue  = attrlit | "[" attrvalue { "," attrvalue } "]"
attrlit    = string | number | "true" | "false" | ident
```

An attribute sits on its own line or on the same line as its declaration. Attribute names are not keywords, and an unknown name is an error. The attributes in the language specification are `#link`, `#export`, `#packed`, `#align`, `#global_allocator`, `#panic_handler`, `#entry`, `#no_runtime`, `#abort_on_panic` and `#unsafe_sendable`.

An attribute has one of four forms. Here `name` stands for an attribute name.

```
#name                        a flag: the attribute is present
#name = "text"               a value: a string, a number, true, false or an identifier
#name = [a, b, c]            a list: several values for one name
#name(flag, key = value)     a group: several attributes declared under one name
```

- A flag has no value. A value or a list follows `=`, so `#link = "c"` and `#align = 64` take their argument without parentheses.
- A list holds one or more values, and a value in a list can be a list, as in `[[1, 2], [3]]`. All of them belong to the one name before the `=`.
- A group declares several attributes with one `#`. Each entry is a flag or a `key = value` pair, and its value can be a list.

### Imports

```
import     = "import" string [ "for" item { "," item } ]
           | "import" string "as" ident              (* Proposed *)
item       = ident [ "as" ident ]
```

```
import "geometry" for Point, distance as dist
import "geometry" as geo                  // then geo.Point, geo.distance(a, b)
import "std/io"                           // runs the module, imports no names
```

Only public names can be imported, and the names are the ones the module declares. The module string is a path relative to the importing file, or a package path such as `"std/io"`. Import cycles are an error. A module-qualified type is written `geo.Point`. \[Proposed\]

### Module-level bindings

The syntax is the statement `binding`. A public module-level name must use `let`. A module-level `var` must start with `_`, because a public `var` is a compile error. \[Specified\]

```
let maxRetries = 3
let _cache = Map<String, Num>.new()
var _count = 0
```

### Functions

```
funcdecl   = [ "volatile" ] [ "foreign" | "unsafe" ] "func" ident [ typeparams ]
             "(" [ params ] ")" [ result ] [ block ]
params     = param { "," param }
param      = [ "mut" | "take" ] ident ":" type
result     = ":" type [ "from" "(" ident { "," ident } ")" ]
```

| Form | Example | Notes |
| --- | --- | --- |
| Ordinary | `func area(r: Num): Num { 3.14159 * r * r }` | a one-expression body returns its value |
| No result | `func greet(name: String) { ... }` | returns `Null`; there is no `: Null` |
| Exclusive borrow | `func fill(mut buf: List<UInt8>, v: UInt8) { ... }` | callers write `fill(mut b, 0)` |
| Owned | `func consume(take s: Stream) { ... }` | the caller's variable is moved |
| Pinned result | `func longer(a: String, b: String): &String from(a, b) { ... }` | optional; L3 infers it otherwise |
| Generic | `func max<T: Comparable>(a: T, b: T): T { ... }` |  |
| Never returns | `func halt(): Never { ... }` |  |
| Unsafe | `unsafe func putc(u: Ptr<Uart>, c: U8) { ... }` | callable only from `unsafe` code (L4) |
| Foreign | `foreign func strlen(s: CString): USize` | no body; supplied by C (L4) |
| Volatile foreign | `volatile foreign func readCycleCounter(): U64` | never merged or reordered (L4) |

- Every parameter has a type. Closures are the only place a parameter type can be left off. There are no default values and no variadics.
- A `foreign func` has no body. Every other `func` has one.
- `volatile` is allowed on a function only together with `foreign`. \[Proposed\]
- Functions overload by name and arity: `area(r)` and `area(w, h)` are different functions. Two with the same name and arity are an error.
- A function name is public unless it starts with `_`.

### Classes

```
classdecl  = [ "view" | "foreign" ] "class" ident [ typeparams ]
             [ "is" path [ typeargs ] ] { "with" path [ typeargs ] }
             "{" { member } "}"
member     = { attr } ( field | construct | method | getter | setter
                      | operator | deinit )
field      = [ "static" ] [ "volatile" ] ( "var" | "let" ) ident ":" type [ "=" expr ]
construct  = "construct" ident "(" [ params ] ")" block
method     = [ "foreign" ] [ "static" | "mut" | "take" ] ident [ typeparams ]
             "(" [ params ] ")" [ result ] [ block ]
getter     = [ "static" | "mut" | "take" ] ident [ ":" type ] block
setter     = [ "mut" ] ident "=" "(" param ")" block
operator   = [ "mut" | "take" ] opname "(" [ params ] ")" [ result ] block
           | opunary [ ":" type ] block
           | "[" params "]" [ result ] block
           | "[" params "]" "=" "(" param ")" block
opname     = "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>"
           | "<" | "<=" | ">" | ">=" | "==" | "!=" | ".." | "..."
opunary    = "-" | "!" | "~"
deinit     = "deinit" block
```

| Member | Example | Notes |
| --- | --- | --- |
| Constructor | `construct new(x: Num, y: Num) { _x = x  _y = y }` | called `Point.new(1, 2)`; any name is allowed |
| Method | `dist(other: Point): Num { ... }` | identity is name plus arity |
| Getter | `x { _x }` or `name: String { _name }` | no parentheses at the call site |
| Setter | `mut x=(v: Num) { _x = v }` | called as `p.x = 3` |
| Binary operator | `+(other: Point): Point { ... }` | `a + b` calls it |
| Unary operator | `-{ Point.new(-_x, -_y) }` | no parameter list |
| Subscript | `[i: Num]: T { ... }` and `[i: Num]=(v: T) { ... }` |  |
| Exclusive receiver | `mut append(b: UInt8) { ... }` | the method may change `this` |
| Owning receiver | `take finish(): Report { ... }` | consumes `this` |
| Static | `static origin { Point.new(0, 0) }` | no `this`; static state is `static var __count` |
| Field | `var _x: Num`, `let _id: U32` | explicit declaration; see rules |
| Deinit | `deinit { close(_fd) }` | runs when the value is dropped; borrows `this` exclusively |
| Foreign method | `foreign read(n: USize): USize` | body supplied by the host (L4) |

### Class rules

- In a regular class a field is private and its name starts with `_`. A method, getter or operator is public unless its name starts with `_`.
- A field can be introduced two ways. Either it is declared in the class body with `var` or `let`, or it comes from the first assignment in a constructor, optionally annotated: `_x: Num = x`. Both are accepted. A `foreign class` must declare every field. Whether regular classes should be required to declare them is open question 3 in the language specification. \[Proposed\]
- Constructors can be overloaded by name and arity.
- Every field must be assigned before a constructor ends. A subclass constructor calls `super(args)` before it uses `this`.
- A class has at most one `is` parent and any number of `with` protocols, each written as its own `with`: `class Point is Object with Comparable with Hashable { ... }`. When `is` is left out the parent is `Object`. \[Proposed\]
- A `foreign class` has no `is`, no inheritance and no dynamic dispatch. Its fields are public unless the name starts with an underscore. A `view class` borrows from its source and cannot be stored in a field.
- `static` members have no `this`. A static field is private and starts with `__`.
- A class has at most one `deinit`.

### Protocols

```
protocoldecl = "protocol" ident [ typeparams ] { "with" path [ typeargs ] }
               "{" { protomember } "}"
protomember  = { attr } ( method | getter | setter | operator )  (* no foreign; block optional: a body is a default *)
```

```
protocol Comparable {
  <(other: Self): Bool            // required: no body
  >(other: Self): Bool { other < this }     // default implementation
}
```

A protocol lists the members an implementing class must have. A member with a body is a default that the class can override. Default bodies are Proposed. The specification shows only bodiless signatures.

### Protocol rules

Compared with a class, a protocol:

- Has no `construct`, no field and no `deinit`. These describe stored state, and a protocol has none.
- Makes the block optional on a method, getter, setter or operator. With no block, the implementing class must supply the member. With a block, the member is a default that the class can override.
- Cannot use `foreign`. It cannot use `static` either, unless static requirements are added. The specification does not cover them. The `method` production allows `static`, so the parser accepts it, and it needs a rule.
- Uses `Self` in place of the class name.

## Ownership syntax

Ownership adds four words to the syntax (`mut`, `take`, `move`, `from`) and three type forms (`&T`, `Block(...)`, `view class`). Everything else is inferred. A parameter with no marker is a shared borrow, so ordinary code never writes any of this.

| Marker | Where it is written | Meaning | Tier |
| --- | --- | --- | --- |
| `mut x: T` | before a parameter name | the callee gets an exclusive borrow and may change the value | L2 |
| `f(mut a)` | before an argument | the caller says an exclusive borrow happens here | L2 |
| `take x: T` | before a parameter name | the callee owns the value; the caller's variable is moved out | L2 |
| `mut name(...)` | before a method name | the method borrows `this` exclusively | L2 |
| `take name(...)` | before a method name | the method consumes `this` | L2 |
| `mut x=(v)` | before a setter name | a setter borrows `this` exclusively | L2 |
| `move { \|e\| ... }` | before a closure | moves every captured variable into the closure | L2 |
| `: &T`, `: &mut T` | in a result type | the result borrows from an argument | L3 |
| `from(a, b)` | after a result type | pins which arguments the result borrows from | L3 |
| `view class C` | class declaration | a value that borrows from its source and cannot be stored | L3 |
| `Block(...)` | parameter type | a closure used during the call, which cannot escape | L2 |
| `deinit { ... }` | class member | runs when a value is dropped | L2 |

```
class Buffer {
  construct new() { _bytes = List<UInt8>.new() }
  mut append(b: UInt8) { _bytes.add(b) }                 // exclusive receiver
  take finish(): List<UInt8> { _bytes }                  // consumes the buffer
  len { _bytes.count }                                // shared receiver, no marker
  deinit { System.print("dropped") }
}

func fill(mut buf: Buffer, n: Num) { for (i in 0...n) buf.append(0) }

var b = Buffer.new()
fill(mut b, 4)               // `mut` is required here
var bytes = b.finish()       // `b` is moved out; using it again is an error
```

### What the parser accepts

- `mut` before an argument is allowed only when the argument is a place: a variable, a field or an element. `f(mut a + 1)` is a syntax error.
- `take` has no call-site marker, so `consume(s)` moves `s` when `consume` takes it. This follows the recommendation under open question 1 in the language specification. If the answer changes, the grammar adds `"take"` to `arg` and nothing else moves. \[Proposed\]
- A method call writes no marker for the receiver. `buf.append(1)` borrows `buf` exclusively because `append` is declared `mut`.
- `mut` and `take` cannot both appear on one parameter or method.
- `&T` and `&mut T` are accepted wherever a type is, so the checker can report a good error. They are legal only as a function result and the checker rejects them elsewhere. `: &String` is inferred to borrow from the arguments its body may return, unless `from(...)` pins the answer.
- `from(...)` lists parameter names, and every name must be a parameter of the same function. It is meaningful only after a borrow result or a `view class` result.
- A `view class` is declared the same way as any class, with the word `view` in front. It has no other syntax of its own.
- A `Block(...)` parameter accepts a trailing block. A `Func(...)` parameter needs an owning closure, so pass `move { ... }` when the closure captures anything by value.
- `move` in front of a closure is the only place `move` appears. A plain variable is never prefixed with `move`.

### What is not syntax

`copy`, `Copy`, `Shared<T>`, `Weak<T>`, `Cell<T>`, `Slot<T>` and `.copy()` are library names. Whether a type is copied or moved is decided by whether it has the `Copy` protocol, and a class asks for that the same way it asks for any protocol: `class Point is Object with Copy { ... }`.

## Systems and concurrency syntax

The systems tiers add no new expression forms beyond `unsafe`. They add class kinds, attributes, a few modifiers and library names that the parser treats as ordinary identifiers.

### Attributes

| Attribute | Written on | Value | Tier |
| --- | --- | --- | --- |
| `#link = "c"` | a `foreign func` | library name as a string | L4 |
| `#export = "name"` | a `func` | the C symbol to export | L4 |
| `#packed` | a `foreign class` | none; removes padding | L4 |
| `#align = 64` | a `foreign class` | alignment in bytes | L4 |
| `#unsafe_sendable` | a `foreign class` | none; the programmer's promise | L5 |
| `#global_allocator` | a class implementing `Allocator` | none | L6 |
| `#panic_handler` | a `func` returning `Never` | none | L6 |
| `#entry` | a `func` returning `Never` | none | L6 |
| `#no_runtime`, `#abort_on_panic` | a package | none; see Freestanding in the language specification | L6 |

An attribute is part of the declaration it precedes. `#repr = C` is implicit on every `foreign class` and cannot be written.

### Foreign classes and volatile fields

```
foreign class Header {
  var magic: U32
  var len: U16
  var _flags: U16
  construct new(magic: U32, len: U16) { this.magic = magic  this.len = len  _flags = 0 }
  isValid: Bool { magic == 0xCAFEF00D }
}

#packed foreign class WireHeader { var tag: U8  var size: U32 }
#align = 64 foreign class CacheLine { var words: Array<U64, 8> }

foreign class Uart {
  volatile var data: U32
  volatile var status: U32
}
```

- Every field is declared with `var` or `let`, with its type. Two declarations can share a line, because the next var cannot continue the previous type. A line may also end with `;`.
- `volatile` goes directly before `var` or `let` on a field and before `foreign func` on a function. It is not allowed anywhere else.
- Inside a `foreign class` constructor, `this.field = v` is allowed so that a parameter and a field can share a name.
- A `foreign class` can be generic only through const arguments such as `Array<T, N>`. \[Proposed\]

### Pointers and unsafe

```
unsafe func putc(uart: Ptr<Uart>, c: U8) {
  while ((uart.status & TX_READY) == 0) {}    // volatile read on every pass
  uart.data = c                               // volatile write
}

var p = Ptr<U8>.at(0x4000_0000)
let b = unsafe { p.offset(4).read() }
```

- Member access through a `Ptr<T>` (`uart.status`) reads or writes the pointee's field. It needs an `unsafe` context. \[Proposed\]
- `unsafe { ... }` is a block that is also an expression. `unsafe func` marks a function that can only be called from `unsafe` code.
- There is no `&x` and no `*p` operator. Pointers come from `Ptr<T>.at(addr)` and from library calls, and pointer reads and writes are the methods `read()` and `write(v)`. \[Specified\]

### Calling C and being called

```
#link = "c"
foreign func strlen(s: CString): USize

#export = "rook_on_event"
func onEvent(code: I32): I32 { ... }        // callable from C
```

The C-style numeric aliases (`I8` to `I64`, `U8` to `U64`, `F32`, `F64`) name the same types as `Int8` to `Int64`, `UInt8` to `UInt64`, `Float` and `Double`, and work anywhere a type does. `ISize`, `USize` and `Ptr<T>` are ordinary type names too, and all of them appear in foreign signatures like any other type. \[Proposed\]

### Fibers

Fibers are library values. They need no new keywords, and only the typed form needs type arguments:

```
var f = Fiber.new { |x|                       // untyped, as in Wren
  var y = Fiber.yield(x + 1)
  y * 2
}

var counter = Fiber<Int, Int>.new { |start|   // typed: In = Int, Out = Int
  var n = start
  while (true) { n = Fiber.yield(n) + n }
}

var next = counter.call(1)
```

- `Fiber<In, Out>.new { |x| ... }` follows the `name<typeargs>.member` rule. The block's parameter is the first `In`.
- `Fiber.yield(v)`, `fiber.call(v)`, `fiber.isDone` and `Fiber.abort(message)` are ordinary calls.
- How `yield` is typed across function calls is not designed. That is open question 4 in the language specification, and this reference adds no syntax for it.

### Tasks, scopes and shared state

```
var data = List<Num>.new()
Fiber.scope { |s|
  var a = s.spawnTask { sum(data) }           // borrows `data`; List<Num> is Sync
  var b = s.spawnTask { max(data) }
  System.print(a.join().unwrap() + b.join().unwrap())
}

let ch = Channel<Num>.new(8)
ch.send(3)                                     // send(take v)
let got = ch.recv()                            // ?Num
let g = lock.lock()                            // Guard<T>, unlocks on drop
hits.fetchAdd(1, SeqCst)
```

`Task<T>`, `Arc<T>`, `Atomic<T>`, `Mutex<T>`, `Channel<T>`, `Sendable`, `Sync` and the orderings `Relaxed`, `Acquire`, `Release`, `AcqRel` and `SeqCst` are library names. There is no syntax for them beyond what ordinary calls and trailing blocks already give. `Sendable` and `Sync` are checked by the compiler and are not written in a `with` clause, except through `#unsafe_sendable`.

### Freestanding

```
#global_allocator
class BumpAllocator is Object with Allocator {
  mut alloc(size: USize, align: USize): Ptr<U8> { ... }
  mut free(p: Ptr<U8>, size: USize, align: USize) { ... }
}

#panic_handler
func onPanic(info: PanicInfo): Never { halt() }

#entry
func start(): Never { ... }
```

## Complete grammar

The whole language fits in the productions below. The grammar is LL(2) except for three spots that need extra lookahead, which are listed under Disambiguation. The start symbol is `module`. Tier tags are omitted here because the parser accepts every tier.

### Module and declarations

```
module       = { item }
item         = { attr } ( import | funcdecl | classdecl | protocoldecl | statement )

attr         = "#" ident [ "=" attrvalue | "(" [ attrentry { "," attrentry } ] ")" ]
attrentry    = ident [ "=" attrvalue ]
attrvalue    = attrlit | "[" attrvalue { "," attrvalue } "]"
attrlit      = string | number | "true" | "false" | ident

import       = "import" string [ "for" importitem { "," importitem } | "as" ident ]
importitem   = ident [ "as" ident ]

funcdecl     = [ "volatile" ] [ "foreign" | "unsafe" ] "func" ident [ typeparams ]
               "(" [ params ] ")" [ result ] [ block ]       (* block absent only if foreign *)
params       = param { "," param }
param        = [ "mut" | "take" ] ident ":" type
result       = ":" type [ "from" "(" ident { "," ident } ")" ]
typeparams   = "<" typeparam { "," typeparam } ">"
typeparam    = ident [ ":" bound ]
bound        = path [ typeargs ] { "with" path [ typeargs ] }

classdecl    = [ "view" | "foreign" ] "class" ident [ typeparams ]
               [ "is" path [ typeargs ] ] { "with" path [ typeargs ] }
               "{" { member } "}"
member       = { attr } ( field | construct | method | getter | setter | operator | deinit )
field        = [ "static" ] [ "volatile" ] ( "var" | "let" ) ident ":" type [ "=" expr ]
construct    = "construct" ident "(" [ params ] ")" block
method       = [ "foreign" ] [ "static" | "mut" | "take" ] ident [ typeparams ]
               "(" [ params ] ")" [ result ] [ block ]       (* block absent only if foreign *)
getter       = [ "static" | "mut" | "take" ] ident [ ":" type ] block
setter       = [ "mut" ] ident "=" "(" param ")" block
operator     = [ "mut" | "take" ] opname "(" [ params ] ")" [ result ] block
             | opunary [ ":" type ] block
             | "[" params "]" [ result ] block
             | "[" params "]" "=" "(" param ")" block
opname       = "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>"
             | "<" | "<=" | ">" | ">=" | "==" | "!=" | ".." | "..."
opunary      = "-" | "!" | "~"
deinit       = "deinit" block

protocoldecl = "protocol" ident [ typeparams ] { "with" path [ typeargs ] }
               "{" { protomember } "}"
protomember  = { attr } ( method | getter | setter | operator )  (* no foreign; block optional: a body is a default *)
```

### Types

```
type         = [ "?" ] primary
primary      = path [ typeargs ]
             | ( "Func" | "Block" ) "(" [ typelist ] ")" [ ":" type ]
             | "&" [ "mut" ] type
             | "Never" | "Self" | "_"
             | "(" type ")"
path         = ident { "." ident }
typeargs     = "<" typearg { "," typearg } [ "," ] ">"
typearg      = type | integer | string
typelist     = type { "," type }
```

### Statements

```
block        = "{" { statement } "}"
statement    = binding
             | "if" "(" expr ")" statement [ "else" statement ]
             | "while" "(" expr ")" statement
             | "for" "(" ( ident | "_" ) "in" expr ")" statement
             | block
             | "break" | "continue" | "return" [ expr ]
             | fieldinit                                  (* constructors only *)
             | expr
             | ";"
binding      = ( "let" | "var" ) ( ident | "_" ) [ ":" type ] "=" expr
fieldinit    = ident ":" type "=" expr
```

### Expressions

```
expr         = assign
assign       = cond [ assignop assign ]
cond         = or [ "?" expr ":" cond ]
or           = and { "||" and }
and          = equality { "&&" equality }
equality     = isexpr [ ( "==" | "!=" ) isexpr ]
isexpr       = compare [ "is" type ]
compare      = bitor [ ( "<" | "<=" | ">" | ">=" ) bitor ]
bitor        = bitxor { "|" bitxor }
bitxor       = bitand { "^" bitand }
bitand       = shift { "&" shift }
shift        = range { ( "<<" | ">>" ) range }
range        = additive [ ( ".." | "..." ) additive ]
additive     = mult { ( "+" | "-" ) mult }
mult         = unary { ( "*" | "/" | "%" ) unary }
unary        = ( "-" | "!" | "~" ) unary | postfix
postfix      = primaryexpr { "." ident [ typeargs ] [ call ] | call | "[" args "]" | "?" }
call         = "(" [ args ] ")" [ closure ] | closure
args         = arg { "," arg }
arg          = [ "mut" ] expr
assignop     = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="

primaryexpr  = number | string | "true" | "false" | "null" | "this"
             | ident [ typeargs ]
             | "super" "." ident [ call ]
             | "super" call
             | "[" [ args ] "]"
             | "{" [ entry { "," entry } ] "}"               (* map, see Maps, blocks and braces *)
             | closure
             | "unsafe" block
             | "(" expr ")"
entry        = expr ":" expr
closure      = [ "move" ] "{" [ "|" [ cparams ] "|" [ ":" type ] ] { statement } "}"
cparams      = cparam { "," cparam }
cparam       = [ "mut" | "take" ] ident [ ":" type ]
```

### Terminals

```
ident        = ( letter | "_" ) { letter | digit | "_" }     (* not a keyword; "_" alone is the discard *)
integer      = digits | hex | binary
number       = integer | decimal
string       = see Lexical structure
```

Two rules sit outside the productions:

- A `{` at the start of a statement is always a block. A map or closure literal that has to start a statement must be wrapped in parentheses.
- `let _ = e` evaluates `e` and drops the result immediately. `var _ = e` parses, and the checker rejects it, because a mutable discard can never be read.

## Disambiguation, Wren differences and open questions

### Disambiguation rules

Several tokens mean different things by position. These rules, applied in the order given for each token, are enough for a hand-written recursive-descent parser. All are Proposed unless they restate the language specification.

| Token | Where | Reading |
| --- | --- | --- |
| `<` | in a type | always opens type arguments |
| `<` | in an expression, after a name or `.name` | opens type arguments if a balanced `<...>` of type-like tokens follows and the next token is `(`, `.` or `{`; otherwise a comparison. Integer and string literals and `?` count as type-like |
| `>>` | in a type argument list | two closing `>` tokens |
| `?` | at the start of a type | Option |
| `?` | in an expression, no whitespace before it | propagation (L1) |
| `?` | in an expression, whitespace before it | the conditional operator |
| `{` | start of a statement | a block |
| `{` | after a call or a getter | a trailing block |
| `{` | elsewhere in an expression | closure if followed by a bar, empty map if followed by `}`, map if one expression then `:` follows, otherwise a closure with no parameters |
| bar `\|` | first token after a `{` in expression position | opens a closure parameter list |
| bar `\|` | elsewhere | bitwise or |
| `&` | in a type | borrow marker, results only |
| `&` | in an expression | bitwise and |
| `-` | at the start of an operand | unary minus |
| `-` | after an operand on the same line | subtraction |
| `-` | at the start of a new line | unary minus beginning a new statement |
| `..` and `...` | between two operands | a range; the lexer reads the longest match, so `1..5` is not a fractional literal |
| `.name` | after an operand | a member; a call needs `(`, a getter does not |
| `from` | directly after a result type | opens a pin list |
| `from` | anywhere else | an ordinary identifier |
| `else` | after a newline following `}` | continues the `if` |

Two consequences are worth stating plainly:

- `a?b:c` is an error. Write `a ? b : c` for the conditional and `a?` for propagation. A formatter can fix either mechanically.
- `a < b > (c)` reads as a generic call. Wrap a comparison in parentheses when a type-like expression sits on both sides of a `<`.

### Differences from Wren

| Area | Wren | Rook |
| --- | --- | --- |
| Functions | none; use `Fn.new { }` | `func name(params): T { }` |
| Closures | `Fn.new { \|x\| ... }` | `{ \|x\| ... }` is a value; `Fiber.new { }` unchanged |
| Types | none | annotations on parameters, results, bindings and fields |
| Bindings | `var` only | `let` and `var` |
| Conditions | truthy: only `false` and `null` are false | `Bool` only, no truthiness |
| Return value | `return` required | a one-expression body returns it; `return` otherwise |
| Constructors | `construct new() { }` | same, with typed parameters |
| Fields | `_x`, created on first assignment | `_x`, by assignment or explicit `var _x: T` |
| Inheritance | `is` | `is`, plus `with Protocol` |
| Generics | none | `<T: Bound>` on functions, classes and protocols |
| Imports | `import "m" for A, B` | same, plus `as` aliases and `import "m" as m` |
| Foreign | `foreign class` is an opaque host object | `foreign class` is a flat C layout with explicit fields |
| Strings | `"..."`, `%(...)`, `"""..."""` | same, except that `\u{...}` replaces `\uHHHH` and `\UHHHHHHHH`, and `\x` names a code point, not a byte |
| Ranges, maps, lists | `..`, `...`, `{}`, `[]` | same |
| Operators | `+ - * / % & \| ^ ~ ! << >> < <= > >= == != && \|\| ?:` | same set, plus compound assignment (+= and the like) |
| Fibers | `Fiber.new`, `call`, `yield` | same, plus `Fiber<In, Out>` |
| Statement ends | newline | newline, `;`, or a token that cannot continue |

### Open syntax questions

These are new. They were found while writing the grammar and are not in the language specification's list.

1. **Sum types and matching.** The specification gives `Result<T, E>` the cases `Ok(value)` and `Err(error)`, but there is no `enum` keyword, no way to declare a user sum type, and no way to match on one. Options: add `enum` and `match`, or keep `Option` and `Result` as library classes consumed through `?`, `unwrap()` and `is`.
2. **Const generic parameters.** `Array<U64, 8>` takes an integer argument and `Tagged<"user">` takes a string, but a declaration has no syntax for a const parameter. A form such as `class Array<T, let N: USize>` would fix it, with `let Tag: String` for a string.
3. **Literal suffixes.** Literals take their type from context, as specified. A suffix such as `42i64` or `1.5f` would help in places with no expected type. This ties to open question 6 in the language specification.
4. **`if` as an expression.** Only `c ? a : b` yields a value today. An `if` expression would help closures and one-expression bodies.
5. **Labeled `break` and `continue`.** Nested loops currently need a helper function or a flag.
6. **Range ends.** This reference keeps Wren's meaning, where `..` includes the end and `...` excludes it. The specification only says `0..n` is a `Range`. Confirm before the first test is written.
7. **Default protocol methods.** The specification shows only bodiless signatures. This reference allows a body as a default.
8. **Statement ends without a separator.** Two statements on one line with no `;` are accepted when the next token cannot continue the first. Requiring `;` would be stricter and simpler to parse.
9. **Pointer member access.** `uart.status` auto-dereferences a `Ptr<Uart>` inside `unsafe`. The alternative is an explicit method such as `uart.get().status`.
10. **Doc comments.** `///` and `//!` are reserved but have no defined markup. Choose Markdown, or leave it as plain text for now.
11. **Object literal types.** A type such as `{ x: Num, y: String }` is not in the type grammar. In a type position it does not clash with a block or a map, but `{ x: 1 }` in an expression reads as a map, so a value of that type has no literal. A result type followed by a body block, as in `func f(): { x: Num } { ... }`, also needs a rule for where the type ends. Options: a structural constraint only, like a `protocol`; an object literal value with a rule that tells it from a map, such as a bare identifier before `:` meaning a field name; or no such type, using a `protocol` or a class.

The open questions in the language specification (`take` marker, field declarations, `volatile` scope, protocol syntax and the rest) also change the grammar. Each one is a local edit to a single production, and none changes the overall shape.
