# binaryen-next

[![crates.io](https://img.shields.io/crates/v/binaryen-next.svg)](https://crates.io/crates/binaryen-next)
[![docs.rs](https://img.shields.io/docsrs/binaryen-next)](https://docs.rs/binaryen-next)
[![CI](https://github.com/play-horizon/binaryen-next/actions/workflows/ci.yml/badge.svg)](https://github.com/play-horizon/binaryen-next/actions/workflows/ci.yml)

A safe Rust wrapper over the C API of [Binaryen](https://github.com/WebAssembly/binaryen), the
WebAssembly compiler and optimizer library, with which a compiler builds, validates, optimises and
writes modules that use Wasm GC and exception handling. The raw bindings are
[`binaryen-sys-next`](https://github.com/play-horizon/binaryen-sys-next)'s, on the latest Binaryen
release.

```rust
use binaryen_next::{BinaryOperation, Name, Optimization, Type};

let wasm = binaryen_next::with_module(|module| {
    let add = Name::new("add")?;
    let sum = module.binary(
        BinaryOperation::I64Add,
        module.local_get(0, Type::i64()),
        module.local_get(1, Type::i64()),
    );
    module.add_function(&add, &[Type::i64(), Type::i64()], &[Type::i64()], &[], sum)?;
    module.export_function(&add, &add)?;
    module.optimize(Optimization::O2)?;
    module.to_binary()
})?;
assert_eq!(wasm[..4], *b"\0asm");
```

The API is documented on [docs.rs](https://docs.rs/binaryen-next).

## Using it

```sh
cargo add binaryen-next
```

It needs Rust 1.99 or later. The first build compiles Binaryen from the source `binaryen-sys-next`
carries, which takes a few minutes and needs CMake 3.16.3 or later and a C++20 compiler: GCC or
Clang on Linux, the Xcode command-line tools on macOS, Visual Studio's C++ tools on Windows. Cargo
reuses that build afterwards.

## What it covers

What a compiler to Wasm GC needs, not the whole C API:

- modules: functions, host imports, function and tag exports, globals, passive data segments,
  custom sections, source locations and the source map;
- numbers (`i32`, `i64`, `f64`), locals, control flow, calls and tuples;
- Wasm GC: struct and array types, recursive ones included, and the struct, array and reference
  instructions;
- exception handling: tags, `throw`, `throw_ref`, `try_table`;
- validation, Binaryen's optimisation (`Optimization`: `wasm-opt`'s presets, whether traps may be
  assumed never to happen; fast math never), functions kept from inlining, and the binary, with or
  without its source map.

A module always has the same WebAssembly features, which wasmtime enables by default: Wasm GC,
exception handling, reference types, multiple values, tail calls, bulk memory, sign extension,
non-trapping float-to-int conversions, mutable globals. Reading an existing module, linear memories,
tables, strings, SIMD and threads aren't covered; an addition is welcome
([CONTRIBUTING.md](https://github.com/play-horizon/binaryen-next/blob/main/CONTRIBUTING.md)).

Binaryen optimises on a pool of threads, one for each processor. The environment variable
`BINARYEN_CORES` (`THREAD_COUNT_VARIABLE`), a positive integer set before the process starts, says
how many instead.

## What makes it safe

Every `unsafe` call to Binaryen is inside the crate, each block with the reason it is sound. What
Binaryen's C API leaves to its caller, the crate makes impossible or checks:

| Binaryen's contract | This crate |
|---|---|
| Expressions live in their module's arena; the IR is a tree. | A module exists only inside the closure of `with_module`, which brands it, its expressions and its tags with a fresh invariant lifetime: an expression can't reach another module, outlive its own, or (being neither `Copy` nor `Clone`) be placed twice. |
| A duplicate function, export or tag name, an export of a missing function, a GC access whose reference isn't of the type it reads, and a tuple access out of range end the process, or read out of bounds. | Checked first, returned as an `Error`: names are looked up (a function is exported once added), struct and array accesses check their reference's type, tuple accesses their index. |
| A `try_table` naming a missing tag ends the process, and validating one reads its tag's parameters. | Can't happen: tags are named by the `Tag` handle `add_tag` returns, and `optimize` adds back the tags Binaryen's passes removed as unused, so a handle always names its tag. |
| Validating a global's initial value that reads a local reads the function it has none of. | `add_global` takes constant expressions only. |
| The `flatten` pass, the first of `-O4`, ends the process on a `try_table`. | `optimize` never runs it. |
| Passes and the writer expect valid IR. | `optimize` and `to_binary` validate the module first, and refuse it with `Error::Invalid`. |
| The global options (optimisation and shrink levels, debug info) are unsynchronised process-wide variables. | Set and read under one lock, so modules can be built on several threads at once. |
| The type builder's temporary types die with it. | They never leave `rec_group`, which takes definitions whose fields name the group's types by place. |
| Names are C strings. | A `Name` holds no NUL byte, checked when it is made. |
| Binaryen indexes its source file names by a location's file, and writes each name into the source map's JSON unescaped. The map's lines and columns are differences between 32-bit signed integers. | `locate` refuses a file `add_source_file` didn't add, and a line or a column out of range, and `add_source_file` refuses a name holding `"`, `\` or a control character. |
| Writing a source map parses a custom section named `build_id` without a bounds check; writing a module parses the sections named `.debug_…` as DWARF, rewrites them, and leaves out one named `dylink`. | `add_custom_section` refuses those names. |

Everything else about the IR (operand types, labels, local indices, the functions called and
exported) is checked by validation. Binaryen keeps its assertions in release builds, so a broken
invariant inside it aborts the process rather than going on. Binaryen isn't hardened against
hostile input: a program that compiles code it doesn't trust runs it in a sandboxed process.

The lock covers this crate's own calls. A program that also calls `binaryen-sys-next` itself must
not read or set the global options while this crate optimises or writes a module.

## How its modules fit together

| Module | Holds |
|---|---|
| `module` | `with_module`, `Module` (functions, imports, exports, custom sections, source files and `locate`, validation, `never_inline_prefixed`, `optimize`, `to_binary`, `to_binary_with_source_map`), `Location`, `Optimization`, the features of a module, the brand |
| `globals` | `add_global`, `import_global`, `global.get`, `global.set` |
| `data` | `DataSegment`, `add_passive_data`, `array.new_data` |
| `expression` | `Expression`, an expression and its type |
| `types` | `Type`, `HeapType`, `AbstractHeapType`, `Nullability` |
| `type_group` | `rec_group`, `Definition`, `Field`, `Storage`: struct and array types |
| `numbers` | Constants, `unary` and `binary` |
| `operations` | `UnaryOperation`, `BinaryOperation`: the operations on `i32`, `i64` and `f64` |
| `locals` | `local.get`, `local.set`, `local.tee` |
| `control` | Blocks, `if`, loops, branches, `br_table`, `return`, calls, `drop`, `select`, `unreachable`, `nop` |
| `tuples` | `tuple.make`, `tuple.extract` |
| `gc` | Struct, array and reference instructions, and the checks of their references |
| `exceptions` | `Tag`, `Catch`, `add_tag`, `export_tag`, `throw`, `throw_ref`, `try_table` |
| `global_options` | The lock over Binaryen's global options |
| `name` | `Name` |
| `error` | `Error` |

## Versions

The major version is the Binaryen release, as `binaryen-sys-next`'s is: `134.x.y` is built on
`version_134`. A change of the crate on the same Binaryen release is a new minor or patch version, and
never a breaking one, by [semantic versioning](https://semver.org): a breaking change of its API waits
for the next Binaryen. Each version is built on one exact version of `binaryen-sys-next`, whose minor
and patch numbers can differ from this crate's. A newer Binaryen's version is released by itself, within
about a day of `binaryen-sys-next`'s, once every check has passed on it, unless it needs a change of
the crate
([CONTRIBUTING.md](https://github.com/play-horizon/binaryen-next/blob/main/CONTRIBUTING.md#moving-to-a-newer-binaryen)).

`binaryen-sys-next` links a native library, and Cargo accepts one version of it in a program: a
program that also depends on it directly names the same version.

## Building and testing

```sh
cargo test
```

The tests (`tests/`) build modules through the crate, validate them, write them, and run them in
[wasmtime](https://wasmtime.dev) with Wasm GC and exception handling enabled, checking their results
against values worked out by hand; they also check what the crate refuses. CI runs them on
Linux, Windows and macOS.
[CONTRIBUTING.md](https://github.com/play-horizon/binaryen-next/blob/main/CONTRIBUTING.md) has the
other checks, the releases and how the crate moves to a newer Binaryen.

## Licence

Licensed under either of the Apache License, Version 2.0
([LICENSE-APACHE](https://github.com/play-horizon/binaryen-next/blob/main/LICENSE-APACHE)) or the MIT
licence ([LICENSE-MIT](https://github.com/play-horizon/binaryen-next/blob/main/LICENSE-MIT)), at
your option. A program using the crate also links in Binaryen, under the Apache License 2.0, and the
code Binaryen bundles
([its licences](https://github.com/play-horizon/binaryen-sys-next#origin-and-licence)).
