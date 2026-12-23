//! The tests' helpers: building a module's binary, and instantiating it in wasmtime with Wasm GC
//! and exception handling enabled.

use binaryen_next::{Error, Module};
use wasmtime::{Config, Engine, Instance, Linker, Store};

/// The binary of the module `build` fills.
#[expect(clippy::unwrap_used, reason = "test helper")]
pub fn compile(build: impl for<'id> FnOnce(&mut Module<'id>) -> Result<(), Error>) -> Vec<u8> {
    binaryen_next::with_module(|module| {
        build(module)?;
        module.to_binary()
    })
    .unwrap()
}

/// A wasmtime engine with the features the wrapper's modules use, enabled explicitly.
#[expect(clippy::unwrap_used, reason = "test helper")]
pub fn engine() -> Engine {
    let mut config = Config::new();
    config
        .wasm_gc(true)
        .wasm_function_references(true)
        .wasm_exceptions(true)
        .wasm_tail_call(true);
    Engine::new(&config).unwrap()
}

/// `wasm` instantiated with `linker`'s imports, in a store holding `data`.
#[expect(clippy::unwrap_used, reason = "test helper")]
pub fn instantiate_with<T: 'static>(
    wasm: &[u8],
    linker: &Linker<T>,
    data: T,
) -> (Store<T>, Instance) {
    let module = wasmtime::Module::new(linker.engine(), wasm).unwrap();
    let mut store = Store::new(linker.engine(), data);
    let instance = linker.instantiate(&mut store, &module).unwrap();
    (store, instance)
}

/// `wasm`, which imports nothing, instantiated.
pub fn instantiate(wasm: &[u8]) -> (Store<()>, Instance) {
    instantiate_with(wasm, &Linker::new(&engine()), ())
}

/// Calls the export `name` of `wasm`, which imports nothing, with `params`.
#[expect(clippy::unwrap_used, reason = "test helper")]
pub fn call<Params, Results>(wasm: &[u8], name: &str, params: Params) -> wasmtime::Result<Results>
where
    Params: wasmtime::WasmParams,
    Results: wasmtime::WasmResults,
{
    let (mut store, instance) = instantiate(wasm);
    let function = instance
        .get_typed_func::<Params, Results>(&mut store, name)
        .unwrap();
    function.call(&mut store, params)
}
