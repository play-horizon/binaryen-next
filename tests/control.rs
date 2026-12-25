//! Control flow and calls: loops, branches, `br_table`, `if`, `select`, calls between functions
//! and to the host, run in wasmtime.

use binaryen_next::{BinaryOperation, Error, Name, Type};
use wasmtime::{Caller, Linker};

use crate::support::{call, compile, engine, instantiate_with};

#[test]
fn a_tee_sets_its_local_and_gives_the_value() {
    // i64.add (local.tee 0 5) (local.get 0) = 5 + 5
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let body = module.binary(
            BinaryOperation::I64Add,
            module.local_tee(0, module.i64(5), Type::i64()),
            module.local_get(0, Type::i64()),
        );
        module.add_function(&run, &[], &[Type::i64()], &[Type::i64()], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 10);
}

#[test]
fn a_loop_sums_one_to_ten() {
    // local 0: n, from 10 down to 1; local 1: the sum.
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let again = Name::new("again")?;
        let add = module.local_set(
            1,
            module.binary(
                BinaryOperation::I64Add,
                module.local_get(1, Type::i64()),
                module.local_get(0, Type::i64()),
            ),
        );
        let decrement = module.local_set(
            0,
            module.binary(
                BinaryOperation::I64Sub,
                module.local_get(0, Type::i64()),
                module.i64(1),
            ),
        );
        let more = module.binary(
            BinaryOperation::I64GtS,
            module.local_get(0, Type::i64()),
            module.i64(0),
        );
        let step = module.block(
            None,
            [add, decrement, module.br_if(&again, more, None)],
            None,
        )?;
        let body = module.block(
            None,
            [
                module.local_set(0, module.i64(10)),
                module.loop_(&again, step),
                module.local_get(1, Type::i64()),
            ],
            None,
        )?;
        module.add_function(&run, &[], &[Type::i64()], &[Type::i64(), Type::i64()], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 55);
}

#[test]
fn a_branch_table_dispatches_on_its_index() {
    // block $other { block $one { block $zero { br_table $zero $one $other (index) }
    //   return 10 } return 20 } return 30
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let [zero, one, other] = ["zero", "one", "other"].map(Name::new);
        let (zero, one, other) = (zero?, one?, other?);
        let table = module.br_table(
            &[&zero, &one],
            &other,
            module.local_get(0, Type::i32()),
            None,
        )?;
        let zero_block = module.block(Some(&zero), [table], None)?;
        let one_block = module.block(
            Some(&one),
            [zero_block, module.return_(Some(module.i64(10)))],
            None,
        )?;
        let other_block = module.block(
            Some(&other),
            [one_block, module.return_(Some(module.i64(20)))],
            None,
        )?;
        let body = module.block(None, [other_block, module.i64(30)], None)?;
        module.add_function(&run, &[Type::i32()], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<_, i64>(&wasm, "run", 0_i32).unwrap(), 10);
    assert_eq!(call::<_, i64>(&wasm, "run", 1_i32).unwrap(), 20);
    assert_eq!(call::<_, i64>(&wasm, "run", 2_i32).unwrap(), 30);
    assert_eq!(call::<_, i64>(&wasm, "run", -1_i32).unwrap(), 30);
}

#[test]
fn if_and_select_choose_between_two_values() {
    let wasm = compile(|module| {
        let max = Name::new("max")?;
        let min = Name::new("min")?;
        let a = || module.local_get(0, Type::i64());
        let b = || module.local_get(1, Type::i64());
        let greater = module.binary(BinaryOperation::I64GtS, a(), b());
        let max_body = module.if_(greater, a(), Some(b()));
        let less = module.binary(BinaryOperation::I64LtS, a(), b());
        let min_body = module.select(less, a(), b());
        let params = [Type::i64(), Type::i64()];
        module.add_function(&max, &params, &[Type::i64()], &[], max_body)?;
        module.add_function(&min, &params, &[Type::i64()], &[], min_body)?;
        module.export_function(&max, &max)?;
        module.export_function(&min, &min)
    });
    assert_eq!(call::<_, i64>(&wasm, "max", (3_i64, 8_i64)).unwrap(), 8);
    assert_eq!(call::<_, i64>(&wasm, "max", (8_i64, 3_i64)).unwrap(), 8);
    assert_eq!(call::<_, i64>(&wasm, "min", (3_i64, 8_i64)).unwrap(), 3);
}

#[test]
fn a_function_calls_another() {
    // double(x) = x + x; run() = double(double(5))
    let wasm = compile(|module| {
        let double = Name::new("double")?;
        let run = Name::new("run")?;
        let body = module.binary(
            BinaryOperation::I64Add,
            module.local_get(0, Type::i64()),
            module.local_get(0, Type::i64()),
        );
        module.add_function(&double, &[Type::i64()], &[Type::i64()], &[], body)?;
        let inner = module.call(&double, [module.i64(5)], &[Type::i64()])?;
        let outer = module.call(&double, [inner], &[Type::i64()])?;
        module.add_function(&run, &[], &[Type::i64()], &[], outer)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 20);
}

#[test]
fn a_host_call_reaches_the_imported_function() {
    let wasm = compile(|module| {
        let record = Name::new("record")?;
        let run = Name::new("run")?;
        module.import_function(
            &record,
            &Name::new("host")?,
            &Name::new("record")?,
            &[Type::i64()],
            &[],
        )?;
        let first = module.call(&record, [module.i64(1)], &[])?;
        let second = module.call(&record, [module.i64(2)], &[])?;
        let body = module.block(None, [first, second], None)?;
        module.add_function(&run, &[], &[], &[], body)?;
        module.export_function(&run, &run)
    });
    let mut linker = Linker::new(&engine());
    linker
        .func_wrap(
            "host",
            "record",
            |mut caller: Caller<'_, Vec<i64>>, value: i64| {
                caller.data_mut().push(value);
            },
        )
        .unwrap();
    let (mut store, instance) = instantiate_with(&wasm, &linker, Vec::new());
    let run = instance
        .get_typed_func::<(), ()>(&mut store, "run")
        .unwrap();
    run.call(&mut store, ()).unwrap();
    assert_eq!(*store.data(), [1, 2]);
}

#[test]
fn a_function_returns_two_values_as_a_tuple() {
    // pair() = (1, 2); run() = tuple.extract 1 (pair())
    let wasm = compile(|module| {
        let pair = Name::new("pair")?;
        let run = Name::new("run")?;
        let both = module.tuple_make([module.i64(1), module.i64(2)])?;
        module.add_function(&pair, &[], &[Type::i64(), Type::i64()], &[], both)?;
        let called = module.call(&pair, [], &[Type::i64(), Type::i64()])?;
        let second = module.tuple_extract(called, 1)?;
        module.add_function(&run, &[], &[Type::i64()], &[], second)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 2);
}

#[test]
fn a_tuple_access_is_checked() {
    binaryen_next::with_module(|module| {
        assert!(matches!(
            module.tuple_extract(module.i64(1), 1),
            Err(Error::TupleIndexOutOfRange { index: 1, arity: 1 })
        ));
        assert!(matches!(
            module.tuple_extract(module.nop(), 0),
            Err(Error::TupleIndexOutOfRange { index: 0, arity: 0 })
        ));
        assert!(matches!(
            module.tuple_make([module.i64(1), module.nop()]),
            Err(Error::NotAValueType { .. })
        ));
        assert!(module.tuple_extract(module.unreachable(), 3).is_ok());
    });
}
