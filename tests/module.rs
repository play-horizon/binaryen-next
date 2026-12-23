//! Modules: validation, and the refusals of optimising and writing an invalid module;
//! duplicate names; the types functions take; optimisation; custom sections; names.

use std::sync::Barrier;

use binaryen_next::{BinaryOperation, Error, Name, Optimization, Type};

use crate::support::{call, compile};

/// A function `run` returning an `i64` whose body is the `i32` 1: a type error.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn add_invalid_function(module: &mut binaryen_next::Module<'_>) {
    let body = module.i32(1);
    module
        .add_function(&Name::new("run").unwrap(), &[], &[Type::i64()], &[], body)
        .unwrap();
}

#[test]
fn an_invalid_module_is_refused_by_validation_optimisation_and_writing() {
    binaryen_next::with_module(|module| {
        add_invalid_function(module);
        assert!(matches!(module.validate(), Err(Error::Invalid)));
        assert!(matches!(
            module.optimize(Optimization::O2),
            Err(Error::Invalid)
        ));
        assert!(matches!(module.to_binary(), Err(Error::Invalid)));
    });
}

#[test]
fn an_export_names_a_function_of_the_module() {
    binaryen_next::with_module(|module| {
        let missing = Name::new("missing").unwrap();
        assert!(matches!(
            module.export_function(&missing, &missing),
            Err(Error::MissingFunction(name)) if name == "missing"
        ));
        assert!(module.validate().is_ok());
    });
}

#[test]
fn a_call_to_a_missing_function_doesnt_validate() {
    binaryen_next::with_module(|module| {
        let body = module
            .call(&Name::new("missing").unwrap(), [], &[])
            .unwrap();
        module
            .add_function(&Name::new("run").unwrap(), &[], &[], &[], body)
            .unwrap();
        assert!(matches!(module.validate(), Err(Error::Invalid)));
    });
}

#[test]
fn names_are_used_once() {
    binaryen_next::with_module(|module| {
        let run = Name::new("run").unwrap();
        let host = Name::new("host").unwrap();
        let nop = module.nop();
        module.add_function(&run, &[], &[], &[], nop).unwrap();
        let nop = module.nop();
        assert!(matches!(
            module.add_function(&run, &[], &[], &[], nop),
            Err(Error::DuplicateFunction(name)) if name == "run"
        ));
        assert!(matches!(
            module.import_function(&run, &host, &run, &[], &[]),
            Err(Error::DuplicateFunction(name)) if name == "run"
        ));
        module.export_function(&run, &run).unwrap();
        assert!(matches!(
            module.export_function(&run, &run),
            Err(Error::DuplicateExport(name)) if name == "run"
        ));
        assert!(module.validate().is_ok());
    });
}

#[test]
fn parameters_results_and_locals_are_values() {
    binaryen_next::with_module(|module| {
        let run = Name::new("run").unwrap();
        for (params, results, locals) in [
            (&[Type::none()][..], &[][..], &[][..]),
            (&[], &[Type::unreachable()], &[]),
            (&[], &[], &[Type::none()]),
        ] {
            let nop = module.nop();
            assert!(matches!(
                module.add_function(&run, params, results, locals, nop),
                Err(Error::NotAValueType { .. })
            ));
        }
        let host = Name::new("host").unwrap();
        assert!(matches!(
            module.import_function(&run, &host, &run, &[Type::none()], &[]),
            Err(Error::NotAValueType { .. })
        ));
        assert!(matches!(
            module.call(&run, [], &[Type::none()]),
            Err(Error::NotAValueType { .. })
        ));
    });
}

#[test]
fn optimisation_keeps_the_result_and_shrinks_the_code() {
    // run() = ((2 + 3) * 4) - 6, which the optimiser folds into one constant.
    let build = |optimization: Option<Optimization>| {
        compile(|module| {
            let run = Name::new("run")?;
            let sum = module.binary(BinaryOperation::I64Add, module.i64(2), module.i64(3));
            let product = module.binary(BinaryOperation::I64Mul, sum, module.i64(4));
            let body = module.binary(BinaryOperation::I64Sub, product, module.i64(6));
            module.add_function(&run, &[], &[Type::i64()], &[], body)?;
            module.export_function(&run, &run)?;
            if let Some(optimization) = optimization {
                module.optimize(optimization)?;
            }
            Ok(())
        })
    };
    let plain = build(None);
    assert_eq!(call::<(), i64>(&plain, "run", ()).unwrap(), 14);
    for optimization in [
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
        Optimization::O4,
        Optimization::Os,
        Optimization::Oz,
    ] {
        let optimized = build(Some(optimization));
        assert!(optimized.len() < plain.len());
        assert_eq!(call::<(), i64>(&optimized, "run", ()).unwrap(), 14);
    }
}

#[test]
fn traps_never_happen_lets_the_optimiser_remove_a_trap() {
    // run(x) = 7, trapping first when x isn't 0: the optimiser keeps the trap, unless it may
    // assume that no trap happens.
    let build = |traps_never_happen: bool| {
        compile(|module| {
            let run = Name::new("run")?;
            let trap = module.if_(module.local_get(0, Type::i32()), module.unreachable(), None);
            let body = module.block(None, [trap, module.i32(7)], None)?;
            module.add_function(&run, &[Type::i32()], &[Type::i32()], &[], body)?;
            module.export_function(&run, &run)?;
            module.optimize(Optimization {
                traps_never_happen,
                ..Optimization::O4
            })
        })
    };
    let kept = build(false);
    assert_eq!(call::<i32, i32>(&kept, "run", 0).unwrap(), 7);
    assert!(call::<i32, i32>(&kept, "run", 1).is_err());
    let assumed = build(true);
    assert_eq!(call::<i32, i32>(&assumed, "run", 1).unwrap(), 7);
}

#[test]
fn modules_are_built_on_several_threads_at_once() {
    // The threads start building together, so their optimisations and writes overlap.
    const THREADS: usize = 4;
    let start = Barrier::new(THREADS);
    let results: Vec<i64> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|index| {
                let start = &start;
                scope.spawn(move || {
                    let value = i64::try_from(index).unwrap();
                    start.wait();
                    let wasm = compile(|module| {
                        let run = Name::new("run")?;
                        let mut body = module.i64(value);
                        for _ in 0..100 {
                            body = module.binary(BinaryOperation::I64Add, body, module.i64(0));
                        }
                        let body = module.binary(BinaryOperation::I64Add, body, module.i64(1));
                        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
                        module.export_function(&run, &run)?;
                        module.optimize(Optimization::O3)
                    });
                    call::<(), i64>(&wasm, "run", ()).unwrap()
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    });
    assert_eq!(results, [1, 2, 3, 4]);
}

#[test]
fn custom_sections_are_written_last_in_order() {
    let wasm = compile(|module| {
        module.add_custom_section(&Name::new("example.features")?, &[1, 2, 3])?;
        module.add_custom_section(&Name::new("example.version")?, &[7])
    });
    // Each: id 0, the section's size, the name's length, the name, the contents.
    let mut expected = vec![0, 20, 16];
    expected.extend_from_slice(b"example.features");
    expected.extend_from_slice(&[1, 2, 3]);
    expected.extend_from_slice(&[0, 17, 15]);
    expected.extend_from_slice(b"example.version");
    expected.push(7);
    assert!(wasm.ends_with(&expected), "{wasm:?}");
}

#[test]
fn a_name_holds_no_nul_byte() {
    assert!(matches!(Name::new("on\0start"), Err(Error::NulInName)));
    assert!(Name::new("").is_ok());
}
