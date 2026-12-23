//! Wasm GC: structs, arrays, recursive types and references, run in wasmtime; and the checks
//! the wrapper makes on GC accesses.

use binaryen_next::{
    AbstractHeapType, BinaryOperation, Definition, Error, Field, HeapType, Name, Nullability,
    Storage, Type,
};

use crate::support::{call, compile};

/// `$point`: `x`, a mutable `i64`, and `y`, an immutable `i64`.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn point() -> HeapType {
    let fields = vec![
        Field {
            storage: Storage::Value(Type::i64()),
            mutable: true,
        },
        Field {
            storage: Storage::Value(Type::i64()),
            mutable: false,
        },
    ];
    binaryen_next::rec_group(&[Definition::Struct(fields)]).unwrap()[0]
}

/// An array of mutable `i64`s.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn numbers() -> HeapType {
    let element = Field {
        storage: Storage::Value(Type::i64()),
        mutable: true,
    };
    binaryen_next::rec_group(&[Definition::Array(element)]).unwrap()[0]
}

#[test]
fn a_struct_is_made_changed_and_read() {
    // p = $point { x: 1, y: 7 }; p.x = 5; p.x + p.y
    let point = point();
    let point_reference = Type::reference(point, Nullability::NonNullable);
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let p = || module.local_get(0, point_reference);
        let new = module.struct_new(point, [module.i64(1), module.i64(7)])?;
        let set = module.struct_set(point, 0, p(), module.i64(5))?;
        let sum = module.binary(
            BinaryOperation::I64Add,
            module.struct_get(point, 0, p(), false)?,
            module.struct_get(point, 1, p(), false)?,
        );
        let body = module.block(None, [module.local_set(0, new), set, sum], None)?;
        module.add_function(&run, &[], &[Type::i64()], &[point_reference], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 12);
}

#[test]
fn an_array_is_made_changed_measured_and_read() {
    // a = [3, 4, 5]; a[1] = 10; len(a) * 100 + a[0] + a[1] + a[2]
    let numbers = numbers();
    let numbers_reference = Type::reference(numbers, Nullability::NonNullable);
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let a = || module.local_get(0, numbers_reference);
        let get = |index| module.array_get(numbers, a(), module.i32(index), false);
        let new = module.array_new_fixed(numbers, [module.i64(3), module.i64(4), module.i64(5)])?;
        let set = module.array_set(numbers, a(), module.i32(1), module.i64(10))?;
        let length = module.unary(
            binaryen_next::UnaryOperation::I64ExtendI32U,
            module.array_len(a()),
        );
        let hundreds = module.binary(BinaryOperation::I64Mul, length, module.i64(100));
        let sum = module.binary(
            BinaryOperation::I64Add,
            module.binary(BinaryOperation::I64Add, hundreds, get(0)?),
            module.binary(BinaryOperation::I64Add, get(1)?, get(2)?),
        );
        let body = module.block(None, [module.local_set(0, new), set, sum], None)?;
        module.add_function(&run, &[], &[Type::i64()], &[numbers_reference], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 318);
}

#[test]
fn an_array_is_filled_and_copied() {
    // a = array.new 4 of 2; b = array.new_default 4; copy a[1..3] into b[0..2]; b[0] + b[1] + b[3]
    let numbers = numbers();
    let numbers_reference = Type::reference(numbers, Nullability::NonNullable);
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let a = || module.local_get(0, numbers_reference);
        let b = || module.local_get(1, numbers_reference);
        let get = |index| module.array_get(numbers, b(), module.i32(index), false);
        let new_a = module.array_new(numbers, module.i32(4), Some(module.i64(2)))?;
        let new_b = module.array_new(numbers, module.i32(4), None)?;
        let copy = module.array_copy(b(), module.i32(0), a(), module.i32(1), module.i32(2))?;
        let sum = module.binary(
            BinaryOperation::I64Add,
            module.binary(BinaryOperation::I64Add, get(0)?, get(1)?),
            get(3)?,
        );
        let body = module.block(
            None,
            [
                module.local_set(0, new_a),
                module.local_set(1, new_b),
                copy,
                sum,
            ],
            None,
        )?;
        module.add_function(
            &run,
            &[],
            &[Type::i64()],
            &[numbers_reference, numbers_reference],
            body,
        )?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 4);
}

#[test]
fn a_recursive_list_is_walked() {
    // $node { value: i64, next: ref null $node }; list = node(1, node(2, null));
    // sum = 0; while list != null { sum += list.value; list = list.next }; sum
    let node = binaryen_next::rec_group(&[Definition::Struct(vec![
        Field {
            storage: Storage::Value(Type::i64()),
            mutable: false,
        },
        Field {
            storage: Storage::Group {
                index: 0,
                nullability: Nullability::Nullable,
            },
            mutable: false,
        },
    ])])
    .unwrap()[0];
    let node_reference = Type::reference(node, Nullability::Nullable);
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let done = Name::new("done")?;
        let next = Name::new("next")?;
        let list = || module.local_get(0, node_reference);
        let sum = || module.local_get(1, Type::i64());
        let tail = module.struct_new(node, [module.i64(2), module.ref_null(node)])?;
        let head = module.struct_new(node, [module.i64(1), tail])?;
        let add = module.local_set(
            1,
            module.binary(
                BinaryOperation::I64Add,
                sum(),
                module.struct_get(node, 0, list(), false)?,
            ),
        );
        let advance = module.local_set(0, module.struct_get(node, 1, list(), false)?);
        let step = module.block(
            None,
            [
                module.br_if(&done, module.ref_is_null(list()), None),
                add,
                advance,
                module.br(&next, None),
            ],
            None,
        )?;
        let walk = module.block(Some(&done), [module.loop_(&next, step)], None)?;
        let body = module.block(None, [module.local_set(0, head), walk, sum()], None)?;
        module.add_function(
            &run,
            &[],
            &[Type::i64()],
            &[node_reference, Type::i64()],
            body,
        )?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 3);
}

#[test]
fn references_are_compared_tested_and_cast() {
    // a = new $point; b = new $point; held as eqref:
    // ref.eq(a, a) * 1000 + ref.eq(a, b) * 100 + ref.test $point (a) * 10 + (ref.cast $point a).y
    let point = point();
    let eq_reference = Type::reference(HeapType::from(AbstractHeapType::Eq), Nullability::Nullable);
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let a = || module.local_get(0, eq_reference);
        let b = || module.local_get(1, eq_reference);
        let widen = |value| module.unary(binaryen_next::UnaryOperation::I64ExtendI32U, value);
        let same = widen(module.ref_eq(a(), a()));
        let different = widen(module.ref_eq(a(), b()));
        let is_point = widen(module.ref_test(a(), point, Nullability::NonNullable));
        let cast = module.ref_cast(a(), point, Nullability::NonNullable);
        let y = module.struct_get(point, 1, cast, false)?;
        let total = [(same, 1000), (different, 100), (is_point, 10)]
            .into_iter()
            .fold(y, |total, (flag, weight)| {
                let weighted = module.binary(BinaryOperation::I64Mul, flag, module.i64(weight));
                module.binary(BinaryOperation::I64Add, total, weighted)
            });
        let new_a = module.struct_new(point, [module.i64(0), module.i64(7)])?;
        let new_b = module.struct_new(point, [module.i64(0), module.i64(7)])?;
        let body = module.block(
            None,
            [
                module.local_set(0, new_a),
                module.local_set(1, new_b),
                total,
            ],
            None,
        )?;
        module.add_function(
            &run,
            &[],
            &[Type::i64()],
            &[eq_reference, eq_reference],
            body,
        )?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 1017);
}

#[test]
fn a_packed_byte_is_read_signed_or_not() {
    // bytes = [0xff]; signed read * 1000 + unsigned read
    let bytes = binaryen_next::rec_group(&[Definition::Array(Field {
        storage: Storage::I8,
        mutable: false,
    })])
    .unwrap()[0];
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let read = |signed| {
            let array = module.array_new_fixed(bytes, [module.i32(0xff)])?;
            module.array_get(bytes, array, module.i32(0), signed)
        };
        let signed = module.binary(BinaryOperation::I32Mul, read(true)?, module.i32(1000));
        let body = module.binary(BinaryOperation::I32Add, signed, read(false)?);
        module.add_function(&run, &[], &[Type::i32()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i32>(&wasm, "run", ()).unwrap(), -1000 + 255);
}

#[test]
fn a_struct_access_is_checked_against_its_reference() {
    let point = point();
    let numbers = numbers();
    binaryen_next::with_module(|module| {
        let new = || {
            module
                .struct_new(point, [module.i64(1), module.i64(2)])
                .unwrap()
        };
        assert!(matches!(
            module.struct_get(point, 2, new(), false),
            Err(Error::FieldOutOfRange {
                field: 2,
                fields: 2
            })
        ));
        assert!(matches!(
            module.struct_get(numbers, 0, new(), false),
            Err(Error::NotAStructType)
        ));
        let array = module.array_new(numbers, module.i32(1), None).unwrap();
        assert!(matches!(
            module.struct_get(point, 0, array, false),
            Err(Error::NotAStructReference)
        ));
        assert!(matches!(
            module.struct_set(point, 0, module.i64(3), module.i64(4)),
            Err(Error::NotAStructReference)
        ));
        assert!(matches!(
            module.struct_new(numbers, []),
            Err(Error::NotAStructType)
        ));
        // A null reference and an unreachable one are accesses Binaryen types on its own.
        assert!(
            module
                .struct_get(point, 0, module.ref_null(point), false)
                .is_ok()
        );
        assert!(
            module
                .struct_get(point, 0, module.unreachable(), false)
                .is_ok()
        );
    });
}

#[test]
fn an_array_access_is_checked_against_its_reference() {
    let point = point();
    let numbers = numbers();
    binaryen_next::with_module(|module| {
        let new = module
            .struct_new(point, [module.i64(1), module.i64(2)])
            .unwrap();
        assert!(matches!(
            module.array_get(numbers, new, module.i32(0), false),
            Err(Error::NotAnArrayReference)
        ));
        assert!(matches!(
            module.array_get(point, module.ref_null(point), module.i32(0), false),
            Err(Error::NotAnArrayType)
        ));
        assert!(matches!(
            module.array_new_fixed(point, []),
            Err(Error::NotAnArrayType)
        ));
        assert!(
            module
                .array_get(numbers, module.ref_null(numbers), module.i32(0), false)
                .is_ok()
        );
        let copy = |destination, source| {
            module.array_copy(
                destination,
                module.i32(0),
                source,
                module.i32(0),
                module.i32(0),
            )
        };
        assert!(matches!(
            copy(module.i64(1), module.ref_null(numbers)),
            Err(Error::NotAnArrayReference)
        ));
        let a_point = module
            .struct_new(point, [module.i64(1), module.i64(2)])
            .unwrap();
        assert!(matches!(
            copy(module.ref_null(numbers), a_point),
            Err(Error::NotAnArrayReference)
        ));
        assert!(copy(module.ref_null(numbers), module.unreachable()).is_ok());
    });
}
