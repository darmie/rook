<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/rook-mark-dark.svg">
  <img style="display: block;" src="./assets/rook-mark.svg" alt="Rook Logo" width="150"/>
</picture>
</p>

<h1 align="center">Rook</h1>

Rook is a statically typed systems language with the feel of a scripting language and no garbage collector. Syntax is inspired by Wren, memory management is inspired by Rust. Rook is designed to be simple and easy to learn, while still being powerful enough to write complex applications.


```wren
class Buffer {
  construct new() { _bytes = List<UInt8>.new() }
  mut append(b: UInt8) { _bytes.add(b) }
  take finish(): List<UInt8> { _bytes }
}

func fill(mut buf: Buffer, n: Num) {
  for (i in 0...n) buf.append(0)
}

var b = Buffer.new()
fill(mut b, 4)
var bytes = b.finish()   // `b` is moved; using it again is a compile error
```

## Features

- **Wren-style classes.** `class`, `construct`, getters, setters, operator members and single inheritance, with `foreign class` for C-layout structs.
- **Static typing.** Types are checked at compile time, with `Option` types (`T?`) and `?` error propagation.
- **Numeric types.** `Int`, `Int8`, `Int16`, `Int64`, `UInt`, `UInt8`, `UInt16`, `UInt64`, `Float`, `Double` and `Num`, with explicit conversions between them.
- **Ownership without a garbage collector.** Values are owned and moved, and `mut` and `take` are marked at the call site. Lifetimes are inferred, so you rarely write them.
- **Fibers.** Typed fibers, `Fiber<In, Out>`, as ordinary library values.
- **Structured concurrency.** Scoped tasks can borrow data safely, and there are channels and locks.
- **Systems features.** `unsafe` blocks, pointers, `volatile`, C interop through `foreign func`, and a freestanding mode for bare metal.
- **Simple visibility.** Names are public by default, a `_` prefix makes them private, and public module-level bindings must be `let`.
- **Compiler built in stages.**
  - A typed bytecode VM runs first.
  - A Cranelift JIT follows.
  - Ahead-of-time compilation to native code comes last.


## Notice To Observers and Contributors
Rook is currently in early development and is not yet stable. The language and its standard library are subject to change, and there may be breaking changes between releases. Contributions are welcome, but please be aware that the project is still in its infancy and I **_do not_** intend to use AI to generate code for this project. 

I plan to implement the compiler and standard library myself, taking all my learnings from my own experience pre-AI and post-AI, to see how much better I can do by myself. I will be using AI to assist me in writing documentation like the language reference, generating unit tests and examples, and other non-code tasks.


# License
MIT License. See [LICENSE](LICENSE) for details.