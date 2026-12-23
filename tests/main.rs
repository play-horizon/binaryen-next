//! The integration tests of `binaryen-next`, one binary: modules built through the wrapper,
//! validated, written, and run in wasmtime, whose results are checked against values worked out
//! by hand; and the wrapper's refusals.

mod control;
mod exceptions;
mod gc;
mod globals_and_data;
mod module;
mod numbers;
mod support;
mod type_group;
