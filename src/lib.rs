//! A safe wrapper over the C API of [Binaryen](https://github.com/WebAssembly/binaryen), the
//! WebAssembly compiler and optimizer library, with which a compiler builds, validates, optimises
//! and writes modules that use Wasm GC and exception handling. The raw bindings are
//! [`binaryen-sys-next`](https://docs.rs/binaryen-sys-next)'s, which builds Binaryen from source.
//!
//! It covers what such a compiler needs, not the whole C API:
//!
//! - **modules** ([`with_module`], [`Module`]): functions, host imports, exports, globals,
//!   passive data segments ([`DataSegment`]) and custom sections, with one fixed set of features
//!   (Wasm GC and exception handling among them), and the source locations of expressions
//!   ([`Location`]), which a source map gives;
//! - **expressions** ([`Expression`]): numbers ([`UnaryOperation`], [`BinaryOperation`]), locals,
//!   control flow, calls and tuples;
//! - **GC types** ([`rec_group`]): struct and array types, recursive ones included, and the
//!   struct, array and reference instructions;
//! - **exception handling**: [`Tag`]s, `throw`, `throw_ref` and `try_table` ([`Catch`]);
//! - **validation**, **optimisation** ([`Optimization`]) and the **binary**, with or without
//!   its source map.
//!
//! **What makes it safe.** Every `unsafe` call to Binaryen is inside the crate, each with the
//! reason it is sound. What Binaryen's C API leaves to its caller, the crate makes impossible or
//! checks:
//!
//! - An expression lives in its module's arena: modules and expressions are branded with a
//!   lifetime, so an expression can't move to another module, be used twice, or outlive its
//!   module ([`with_module`]).
//! - Binaryen ends the process, rather than returning an error, on a duplicate name, on an
//!   export of a missing function, on a GC access whose reference isn't of the type it reads,
//!   and on a tuple access out of range: the wrapper checks those first and returns an
//!   [`Error`]. So does [`Module::add_global`] on an initial value that isn't a constant
//!   expression, as validating one that reads a local reads a function that isn't there. Binaryen
//!   also ends the process on a `try_table` that names a missing tag, which can't happen: a
//!   [`Tag`] always names a tag of its module (optimisation removes unused tags;
//!   [`Module::optimize`] adds them back); and on any `try_table` in its `flatten` pass, which
//!   [`Module::optimize`] never runs. Everything else about the IR is checked by validation,
//!   which optimising and writing a module run first, as Binaryen's passes and writer expect
//!   valid IR.
//! - Binaryen's global options are set and read under one lock (optimising and writing). A program
//!   that also calls `binaryen-sys-next` itself must not set or read them while this crate does:
//!   that is part of what its own `unsafe` blocks answer for.
//! - Types and names: [`Type`] and [`HeapType`] are only made by Binaryen; a [`Name`] holds no
//!   NUL byte; the temporary types of Binaryen's type builder never leave [`rec_group`].
//!
//! # Examples
//!
//! A function that adds two `i64`s, optimised and written:
//!
//! ```
//! use binaryen_next::{BinaryOperation, Name, Optimization, Type};
//!
//! let wasm = binaryen_next::with_module(|module| {
//!     let add = Name::new("add")?;
//!     let sum = module.binary(
//!         BinaryOperation::I64Add,
//!         module.local_get(0, Type::i64()),
//!         module.local_get(1, Type::i64()),
//!     );
//!     module.add_function(&add, &[Type::i64(), Type::i64()], &[Type::i64()], &[], sum)?;
//!     module.export_function(&add, &add)?;
//!     module.optimize(Optimization::O2)?;
//!     module.to_binary()
//! })?;
//! assert_eq!(wasm[..4], *b"\0asm");
//! # Ok::<(), binaryen_next::Error>(())
//! ```

#![warn(clippy::pedantic)]

mod control;
mod data;
mod error;
mod exceptions;
mod expression;
mod gc;
mod global_options;
mod globals;
mod locals;
mod module;
mod name;
mod numbers;
mod operations;
mod tuples;
mod type_group;
mod types;

pub use data::DataSegment;
pub use error::Error;
pub use exceptions::{Catch, Tag};
pub use expression::Expression;
pub use module::{Location, Module, Optimization, with_module};
pub use name::Name;
pub use operations::{BinaryOperation, UnaryOperation};
pub use type_group::{Definition, Field, Storage, rec_group};
pub use types::{AbstractHeapType, HeapType, Nullability, Type};

/// The environment variable Binaryen reads, once, the first time it validates or optimises a
/// module, for how many threads its pool holds: a positive integer. `1` makes it work on the
/// calling thread alone, with no pool. Unset, the pool has a thread for each processor the process
/// may run on. Give it nothing else: Binaryen reads only the number the value starts with (`4abc`
/// is 4), takes `0` as `1`, and ends the process on a value that starts with no number.
/// Binaryen has no other way to set it, so a process sets it in its environment before it
/// starts (a child, when it is spawned).
pub const THREAD_COUNT_VARIABLE: &str = "BINARYEN_CORES";
