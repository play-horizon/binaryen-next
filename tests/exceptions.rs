//! Exception handling: tags, `throw`, `try_table` with its four kinds of clauses, and
//! `throw_ref`, run in wasmtime.

use binaryen_next::{
    AbstractHeapType, Catch, Error, HeapType, Name, Nullability, Optimization, Type,
};

use crate::support::{call, compile, instantiate};

/// The type of a reference to a caught exception.
fn exnref() -> Type {
    Type::reference(HeapType::from(AbstractHeapType::Exn), Nullability::Nullable)
}

#[test]
fn a_clause_naming_the_tag_catches_its_values() {
    // block $caught (result i64) { try_table (catch $fail $caught) { throw $fail 42 } unreachable }
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let caught = Name::new("caught")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(42)])?;
        let catch = Catch {
            tag: Some(&fail),
            label: &caught,
            with_reference: false,
        };
        let try_table = module.try_table(throw, &[catch])?;
        let body = module.block(
            Some(&caught),
            [try_table, module.unreachable()],
            Some(Type::i64()),
        )?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 42);
}

#[test]
fn an_exception_passes_a_clause_that_doesnt_name_its_tag() {
    // block $outer (result i64) {
    //   block $inner (result i64) {
    //     try_table (catch $fail $outer) { try_table (catch $other $inner) { throw $fail 7 } }
    //     unreachable }
    //   drop; return 0 }
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let outer = Name::new("outer")?;
        let inner = Name::new("inner")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let other = module.add_tag(&Name::new("other")?, &[Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(7)])?;
        let catch_other = Catch {
            tag: Some(&other),
            label: &inner,
            with_reference: false,
        };
        let inner_try = module.try_table(throw, &[catch_other])?;
        let catch_fail = Catch {
            tag: Some(&fail),
            label: &outer,
            with_reference: false,
        };
        let outer_try = module.try_table(inner_try, &[catch_fail])?;
        let inner_block = module.block(
            Some(&inner),
            [outer_try, module.unreachable()],
            Some(Type::i64()),
        )?;
        let body = module.block(
            Some(&outer),
            [
                module.drop_(inner_block),
                module.return_(Some(module.i64(0))),
            ],
            Some(Type::i64()),
        )?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 7);
}

#[test]
fn catch_all_catches_any_tag() {
    // block $caught { try_table (catch_all $caught) { throw $fail 1 } }; 5
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let caught = Name::new("caught")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(1)])?;
        let catch = Catch {
            tag: None,
            label: &caught,
            with_reference: false,
        };
        let try_table = module.try_table(throw, &[catch])?;
        let handler = module.block(Some(&caught), [try_table], None)?;
        let body = module.block(None, [handler, module.i64(5)], None)?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 5);
}

#[test]
fn a_caught_exception_is_thrown_again_by_reference() {
    // block $outer (result i64) {
    //   try_table (catch $fail $outer) {
    //     throw_ref (block $held (result exnref) {
    //       try_table (catch_all_ref $held) { throw $fail 9 } unreachable })
    //   } unreachable }
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let outer = Name::new("outer")?;
        let held = Name::new("held")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(9)])?;
        let catch_all_ref = Catch {
            tag: None,
            label: &held,
            with_reference: true,
        };
        let inner_try = module.try_table(throw, &[catch_all_ref])?;
        let exception = module.block(
            Some(&held),
            [inner_try, module.unreachable()],
            Some(exnref()),
        )?;
        let rethrow = module.throw_ref(exception);
        let catch_fail = Catch {
            tag: Some(&fail),
            label: &outer,
            with_reference: false,
        };
        let outer_try = module.try_table(rethrow, &[catch_fail])?;
        let body = module.block(
            Some(&outer),
            [outer_try, module.unreachable()],
            Some(Type::i64()),
        )?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 9);
}

#[test]
fn catch_ref_gives_the_values_and_the_reference() {
    // tuple.extract 0 (block $held (result i64 exnref) {
    //   try_table (catch_ref $fail $held) { throw $fail 3 } unreachable })
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let held = Name::new("held")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(3)])?;
        let catch_ref = Catch {
            tag: Some(&fail),
            label: &held,
            with_reference: true,
        };
        let try_table = module.try_table(throw, &[catch_ref])?;
        let both = Type::tuple(&[Type::i64(), exnref()])?;
        let caught = module.block(Some(&held), [try_table, module.unreachable()], Some(both))?;
        let body = module.tuple_extract(caught, 0)?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 3);
}

#[test]
fn an_uncaught_exception_reaches_the_host() {
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let fail = module.add_tag(&Name::new("fail")?, &[])?;
        let body = module.throw(&fail, [])?;
        module.add_function(&run, &[], &[], &[], body)?;
        module.export_function(&run, &run)
    });
    assert!(call::<(), ()>(&wasm, "run", ()).is_err());
}

#[test]
fn a_tag_name_is_used_once() {
    binaryen_next::with_module(|module| {
        let fail = Name::new("fail").unwrap();
        module.add_tag(&fail, &[Type::i64()]).unwrap();
        assert!(matches!(
            module.add_tag(&fail, &[]),
            Err(Error::DuplicateTag(name)) if name == "fail"
        ));
        assert!(matches!(
            module.add_tag(&Name::new("other").unwrap(), &[Type::none()]),
            Err(Error::NotAValueType { .. })
        ));
    });
}

#[test]
fn a_tag_outlives_an_optimisation_that_doesnt_use_it() {
    // A `try_table` catching `fail` is built, then the module is optimised while nothing uses
    // `fail` yet, then the `try_table` is placed: `fail` is still there, with its parameter.
    let wasm = compile(|module| {
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
        let caught = Name::new("caught")?;
        let throw = module.throw(&fail, [module.i64(6)])?;
        let catch = Catch {
            tag: Some(&fail),
            label: &caught,
            with_reference: false,
        };
        let try_table = module.try_table(throw, &[catch])?;
        let held = module.block(
            Some(&caught),
            [try_table, module.unreachable()],
            Some(Type::i64()),
        )?;

        let other = Name::new("other")?;
        let nop = module.nop();
        module.add_function(&other, &[], &[], &[], nop)?;
        module.export_function(&other, &other)?;
        module.optimize(Optimization::O2)?;
        assert!(matches!(
            module.add_tag(&Name::new("fail")?, &[Type::i64(), Type::i64()]),
            Err(Error::DuplicateTag(_))
        ));

        let run = Name::new("run")?;
        module.add_function(&run, &[], &[Type::i64()], &[], held)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 6);
}

#[test]
fn every_preset_optimises_a_try_table() {
    // run(x) = block $caught (result i64) { try_table (catch $fail $caught) { throw $fail x }
    //   unreachable }, so run(42) = 42.
    for optimization in [
        Optimization::O1,
        Optimization::O2,
        Optimization::O3,
        Optimization::O4,
        Optimization::Os,
        Optimization::Oz,
    ] {
        let wasm = compile(|module| {
            let run = Name::new("run")?;
            let caught = Name::new("caught")?;
            let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
            let throw = module.throw(&fail, [module.local_get(0, Type::i64())])?;
            let catch = Catch {
                tag: Some(&fail),
                label: &caught,
                with_reference: false,
            };
            let try_table = module.try_table(throw, &[catch])?;
            let body = module.block(
                Some(&caught),
                [try_table, module.unreachable()],
                Some(Type::i64()),
            )?;
            module.add_function(&run, &[Type::i64()], &[Type::i64()], &[], body)?;
            module.export_function(&run, &run)?;
            module.optimize(optimization)
        });
        assert_eq!(call::<i64, i64>(&wasm, "run", 42).unwrap(), 42);
    }
}

#[test]
fn a_tuple_local_holds_a_caught_exceptions_values() {
    // (local $both (tuple i64 i64))
    // local.set $both (block $held (result i64 i64) {
    //   try_table (catch $fail $held) { throw $fail 3 4 } unreachable })
    // i64.sub (tuple.extract 0 $both) (tuple.extract 1 $both)
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let held = Name::new("held")?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64(), Type::i64()])?;
        let throw = module.throw(&fail, [module.i64(3), module.i64(4)])?;
        let catch = Catch {
            tag: Some(&fail),
            label: &held,
            with_reference: false,
        };
        let try_table = module.try_table(throw, &[catch])?;
        let both = Type::tuple(&[Type::i64(), Type::i64()])?;
        let caught = module.block(Some(&held), [try_table, module.unreachable()], Some(both))?;
        let part = |index| module.tuple_extract(module.local_get(0, both), index);
        let difference = module.binary(binaryen_next::BinaryOperation::I64Sub, part(0)?, part(1)?);
        let body = module.block(None, [module.local_set(0, caught), difference], None)?;
        module.add_function(&run, &[], &[Type::i64()], &[both], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), -1);
}

#[test]
fn an_exported_tag_is_the_one_named() {
    let wasm = compile(|module| {
        module.add_tag(&Name::new("other")?, &[])?;
        let fail = module.add_tag(&Name::new("fail")?, &[Type::i64(), Type::i32()])?;
        module.export_tag(&fail, &Name::new("failure")?)
    });
    let (mut store, instance) = instantiate(&wasm);
    assert!(instance.get_tag(&mut store, "fail").is_none());
    let tag = instance.get_tag(&mut store, "failure").unwrap();
    let values: Vec<String> = tag
        .ty(&store)
        .ty()
        .params()
        .map(|value| value.to_string())
        .collect();
    assert_eq!(values, ["i64", "i32"]);
}
