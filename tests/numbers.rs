//! Numbers: integer arithmetic, and the conversions and roundings of floats, run in wasmtime.

use binaryen_next::{BinaryOperation, Name, Type, UnaryOperation};
use wasmtime::Trap;

use crate::support::{call, compile};

/// A module exporting `run`, which applies `operation` to its parameter.
fn unary(operation: UnaryOperation, parameter: Type, result: Type) -> Vec<u8> {
    compile(|module| {
        let run = Name::new("run")?;
        let body = module.unary(operation, module.local_get(0, parameter));
        module.add_function(&run, &[parameter], &[result], &[], body)?;
        module.export_function(&run, &run)
    })
}

/// A module exporting `run`, which applies `operation` to its two `i64` parameters.
fn binary_i64(operation: BinaryOperation) -> Vec<u8> {
    compile(|module| {
        let run = Name::new("run")?;
        let body = module.binary(
            operation,
            module.local_get(0, Type::i64()),
            module.local_get(1, Type::i64()),
        );
        module.add_function(&run, &[Type::i64(), Type::i64()], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    })
}

#[test]
fn integer_division_and_remainder_truncate_toward_zero() {
    let divide = binary_i64(BinaryOperation::I64DivS);
    let remainder = binary_i64(BinaryOperation::I64RemS);
    assert_eq!(call::<_, i64>(&divide, "run", (-7_i64, 2_i64)).unwrap(), -3);
    assert_eq!(
        call::<_, i64>(&remainder, "run", (-7_i64, 2_i64)).unwrap(),
        -1
    );
    assert_eq!(
        call::<_, i64>(&remainder, "run", (i64::MIN, -1_i64)).unwrap(),
        0
    );
    let overflow = call::<_, i64>(&divide, "run", (i64::MIN, -1_i64)).unwrap_err();
    assert_eq!(
        overflow.downcast_ref::<Trap>(),
        Some(&Trap::IntegerOverflow)
    );
}

#[test]
fn constants_and_arithmetic_compose() {
    // (7 - 2) * 3
    let wasm = compile(|module| {
        let run = Name::new("run")?;
        let difference = module.binary(BinaryOperation::I64Sub, module.i64(7), module.i64(2));
        let body = module.binary(BinaryOperation::I64Mul, difference, module.i64(3));
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 15);
}

#[test]
fn the_clamping_conversion_limits_to_the_range() {
    let wasm = unary(UnaryOperation::I64TruncSatF64S, Type::f64(), Type::i64());
    let to_int = |value: f64| call::<_, i64>(&wasm, "run", value).unwrap();
    assert_eq!(to_int(2.5), 2);
    assert_eq!(to_int(-2.5), -2);
    assert_eq!(to_int(1e19), i64::MAX);
    assert_eq!(to_int(1e30), i64::MAX);
    assert_eq!(to_int(-1e19), i64::MIN);
}

#[test]
fn the_raising_conversion_traps_out_of_range() {
    let wasm = unary(UnaryOperation::I64TruncF64S, Type::f64(), Type::i64());
    assert_eq!(call::<_, i64>(&wasm, "run", 2.7).unwrap(), 2);
    assert_eq!(call::<_, i64>(&wasm, "run", -2.7).unwrap(), -2);
    for out_of_range in [1e19, -1e19] {
        let error = call::<_, i64>(&wasm, "run", out_of_range).unwrap_err();
        assert_eq!(error.downcast_ref::<Trap>(), Some(&Trap::IntegerOverflow));
    }
    let error = call::<_, i64>(&wasm, "run", f64::NAN).unwrap_err();
    assert_eq!(
        error.downcast_ref::<Trap>(),
        Some(&Trap::BadConversionToInteger)
    );
}

#[test]
fn an_int_becomes_the_nearest_float() {
    let wasm = unary(UnaryOperation::F64ConvertI64S, Type::i64(), Type::f64());
    // 2^53 + 1 isn't a float: it lies halfway between 2^53 and 2^53 + 2, and ties go to even.
    let float = call::<_, f64>(&wasm, "run", 9_007_199_254_740_993_i64).unwrap();
    assert_eq!(float.to_bits(), 9_007_199_254_740_992_f64.to_bits());
}

#[test]
fn roundings_give_integral_floats() {
    let nearest = unary(UnaryOperation::F64Nearest, Type::f64(), Type::f64());
    let floor = unary(UnaryOperation::F64Floor, Type::f64(), Type::f64());
    let ceil = unary(UnaryOperation::F64Ceil, Type::f64(), Type::f64());
    let trunc = unary(UnaryOperation::F64Trunc, Type::f64(), Type::f64());
    let run = |wasm: &[u8], value: f64| call::<_, f64>(wasm, "run", value).unwrap();
    assert_eq!(run(&nearest, 2.5).to_bits(), 2.0_f64.to_bits());
    assert_eq!(run(&nearest, 3.5).to_bits(), 4.0_f64.to_bits());
    assert_eq!(run(&nearest, -2.5).to_bits(), (-2.0_f64).to_bits());
    assert_eq!(run(&floor, -2.5).to_bits(), (-3.0_f64).to_bits());
    assert_eq!(run(&ceil, -2.5).to_bits(), (-2.0_f64).to_bits());
    assert_eq!(run(&trunc, -2.7).to_bits(), (-2.0_f64).to_bits());
}
