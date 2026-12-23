//! The numeric operations of [`unary`](crate::Module::unary) and
//! [`binary`](crate::Module::binary): [`UnaryOperation`] and [`BinaryOperation`], on `i32`, `i64`
//! and `f64`, each named after its WebAssembly instruction. Comparisons and `eqz` give an `i32`,
//! `1` or `0`.

#![expect(
    unsafe_code,
    reason = "reads Binaryen's operation ids through its C API"
)]

use binaryen_sys_next::{
    BinaryenAbsFloat64, BinaryenAddFloat64, BinaryenAddInt32, BinaryenAddInt64, BinaryenAndInt32,
    BinaryenAndInt64, BinaryenCeilFloat64, BinaryenClzInt32, BinaryenClzInt64,
    BinaryenConvertSInt32ToFloat64, BinaryenConvertSInt64ToFloat64, BinaryenConvertUInt32ToFloat64,
    BinaryenConvertUInt64ToFloat64, BinaryenCopySignFloat64, BinaryenCtzInt32, BinaryenCtzInt64,
    BinaryenDivFloat64, BinaryenDivSInt32, BinaryenDivSInt64, BinaryenDivUInt32, BinaryenDivUInt64,
    BinaryenEqFloat64, BinaryenEqInt32, BinaryenEqInt64, BinaryenEqZInt32, BinaryenEqZInt64,
    BinaryenExtendSInt32, BinaryenExtendUInt32, BinaryenFloorFloat64, BinaryenGeFloat64,
    BinaryenGeSInt32, BinaryenGeSInt64, BinaryenGeUInt32, BinaryenGeUInt64, BinaryenGtFloat64,
    BinaryenGtSInt32, BinaryenGtSInt64, BinaryenGtUInt32, BinaryenGtUInt64, BinaryenLeFloat64,
    BinaryenLeSInt32, BinaryenLeSInt64, BinaryenLeUInt32, BinaryenLeUInt64, BinaryenLtFloat64,
    BinaryenLtSInt32, BinaryenLtSInt64, BinaryenLtUInt32, BinaryenLtUInt64, BinaryenMaxFloat64,
    BinaryenMinFloat64, BinaryenMulFloat64, BinaryenMulInt32, BinaryenMulInt64, BinaryenNeFloat64,
    BinaryenNeInt32, BinaryenNeInt64, BinaryenNearestFloat64, BinaryenNegFloat64, BinaryenOp,
    BinaryenOrInt32, BinaryenOrInt64, BinaryenPopcntInt32, BinaryenPopcntInt64,
    BinaryenReinterpretFloat64, BinaryenReinterpretInt64, BinaryenRemSInt32, BinaryenRemSInt64,
    BinaryenRemUInt32, BinaryenRemUInt64, BinaryenShlInt32, BinaryenShlInt64, BinaryenShrSInt32,
    BinaryenShrSInt64, BinaryenShrUInt32, BinaryenShrUInt64, BinaryenSqrtFloat64,
    BinaryenSubFloat64, BinaryenSubInt32, BinaryenSubInt64, BinaryenTruncFloat64,
    BinaryenTruncSFloat64ToInt64, BinaryenTruncSatSFloat64ToInt64, BinaryenTruncSatUFloat64ToInt64,
    BinaryenTruncUFloat64ToInt64, BinaryenWrapInt64, BinaryenXorInt32, BinaryenXorInt64,
};

/// An operation on one number.
#[derive(Clone, Copy, PartialEq)]
pub enum UnaryOperation {
    /// `i32.clz`: leading zero bits.
    I32Clz,
    /// `i32.ctz`: trailing zero bits.
    I32Ctz,
    /// `i32.popcnt`: bits set.
    I32Popcnt,
    /// `i32.eqz`: 1 if zero, 0 otherwise (an `i32`).
    I32Eqz,
    /// `i64.clz`: leading zero bits.
    I64Clz,
    /// `i64.ctz`: trailing zero bits.
    I64Ctz,
    /// `i64.popcnt`: bits set.
    I64Popcnt,
    /// `i64.eqz`: 1 if zero, 0 otherwise (an `i32`).
    I64Eqz,
    /// `f64.abs`: absolute value.
    F64Abs,
    /// `f64.neg`: negation.
    F64Neg,
    /// `f64.sqrt`: square root.
    F64Sqrt,
    /// `f64.ceil`: rounded up to an integral value.
    F64Ceil,
    /// `f64.floor`: rounded down to an integral value.
    F64Floor,
    /// `f64.trunc`: rounded toward zero to an integral value.
    F64Trunc,
    /// `f64.nearest`: rounded to the nearest integral value, ties to even.
    F64Nearest,
    /// `i32.wrap_i64`: the low 32 bits of an `i64`.
    I32WrapI64,
    /// `i64.extend_i32_s`: an `i32` sign-extended to an `i64`.
    I64ExtendI32S,
    /// `i64.extend_i32_u`: an `i32` zero-extended to an `i64`.
    I64ExtendI32U,
    /// `i64.trunc_f64_s`: an `f64` truncated toward zero to a signed `i64`; traps when out of range or NaN.
    I64TruncF64S,
    /// `i64.trunc_f64_u`: an `f64` truncated toward zero to an unsigned `i64`; traps when out of range or NaN.
    I64TruncF64U,
    /// `i64.trunc_sat_f64_s`: an `f64` truncated toward zero to a signed `i64`, limited to its range (NaN gives 0).
    I64TruncSatF64S,
    /// `i64.trunc_sat_f64_u`: an `f64` truncated toward zero to an unsigned `i64`, limited to its range (NaN gives 0).
    I64TruncSatF64U,
    /// `f64.convert_i32_s`: a signed `i32` as an `f64`.
    F64ConvertI32S,
    /// `f64.convert_i32_u`: an unsigned `i32` as an `f64`.
    F64ConvertI32U,
    /// `f64.convert_i64_s`: a signed `i64` as the nearest `f64`, ties to even.
    F64ConvertI64S,
    /// `f64.convert_i64_u`: an unsigned `i64` as the nearest `f64`, ties to even.
    F64ConvertI64U,
    /// `i64.reinterpret_f64`: the bits of an `f64` as an `i64`.
    I64ReinterpretF64,
    /// `f64.reinterpret_i64`: the bits of an `i64` as an `f64`.
    F64ReinterpretI64,
}

/// An operation on two numbers of the same type.
#[derive(Clone, Copy, PartialEq)]
pub enum BinaryOperation {
    /// `i32.add`: addition, wrapping.
    I32Add,
    /// `i32.sub`: subtraction, wrapping.
    I32Sub,
    /// `i32.mul`: multiplication, wrapping.
    I32Mul,
    /// `i32.div_s`: signed division, toward zero; traps on division by zero and on overflow.
    I32DivS,
    /// `i32.div_u`: unsigned division; traps on division by zero.
    I32DivU,
    /// `i32.rem_s`: signed remainder, with the dividend's sign; traps on division by zero.
    I32RemS,
    /// `i32.rem_u`: unsigned remainder; traps on division by zero.
    I32RemU,
    /// `i32.and`: bitwise and.
    I32And,
    /// `i32.or`: bitwise or.
    I32Or,
    /// `i32.xor`: bitwise exclusive or.
    I32Xor,
    /// `i32.shl`: shift left.
    I32Shl,
    /// `i32.shr_s`: arithmetic shift right.
    I32ShrS,
    /// `i32.shr_u`: logical shift right.
    I32ShrU,
    /// `i32.eq`: equal.
    I32Eq,
    /// `i32.ne`: not equal.
    I32Ne,
    /// `i32.lt_s`: signed less than.
    I32LtS,
    /// `i32.lt_u`: unsigned less than.
    I32LtU,
    /// `i32.le_s`: signed less than or equal.
    I32LeS,
    /// `i32.le_u`: unsigned less than or equal.
    I32LeU,
    /// `i32.gt_s`: signed greater than.
    I32GtS,
    /// `i32.gt_u`: unsigned greater than.
    I32GtU,
    /// `i32.ge_s`: signed greater than or equal.
    I32GeS,
    /// `i32.ge_u`: unsigned greater than or equal.
    I32GeU,
    /// `i64.add`: addition, wrapping.
    I64Add,
    /// `i64.sub`: subtraction, wrapping.
    I64Sub,
    /// `i64.mul`: multiplication, wrapping.
    I64Mul,
    /// `i64.div_s`: signed division, toward zero; traps on division by zero and on overflow.
    I64DivS,
    /// `i64.div_u`: unsigned division; traps on division by zero.
    I64DivU,
    /// `i64.rem_s`: signed remainder, with the dividend's sign; traps on division by zero.
    I64RemS,
    /// `i64.rem_u`: unsigned remainder; traps on division by zero.
    I64RemU,
    /// `i64.and`: bitwise and.
    I64And,
    /// `i64.or`: bitwise or.
    I64Or,
    /// `i64.xor`: bitwise exclusive or.
    I64Xor,
    /// `i64.shl`: shift left.
    I64Shl,
    /// `i64.shr_s`: arithmetic shift right.
    I64ShrS,
    /// `i64.shr_u`: logical shift right.
    I64ShrU,
    /// `i64.eq`: equal.
    I64Eq,
    /// `i64.ne`: not equal.
    I64Ne,
    /// `i64.lt_s`: signed less than.
    I64LtS,
    /// `i64.lt_u`: unsigned less than.
    I64LtU,
    /// `i64.le_s`: signed less than or equal.
    I64LeS,
    /// `i64.le_u`: unsigned less than or equal.
    I64LeU,
    /// `i64.gt_s`: signed greater than.
    I64GtS,
    /// `i64.gt_u`: unsigned greater than.
    I64GtU,
    /// `i64.ge_s`: signed greater than or equal.
    I64GeS,
    /// `i64.ge_u`: unsigned greater than or equal.
    I64GeU,
    /// `f64.add`: addition.
    F64Add,
    /// `f64.sub`: subtraction.
    F64Sub,
    /// `f64.mul`: multiplication.
    F64Mul,
    /// `f64.div`: division.
    F64Div,
    /// `f64.min`: the smaller operand (NaN if either is).
    F64Min,
    /// `f64.max`: the larger operand (NaN if either is).
    F64Max,
    /// `f64.copysign`: the first operand with the second's sign.
    F64Copysign,
    /// `f64.eq`: equal.
    F64Eq,
    /// `f64.ne`: not equal.
    F64Ne,
    /// `f64.lt`: less than.
    F64Lt,
    /// `f64.le`: less than or equal.
    F64Le,
    /// `f64.gt`: greater than.
    F64Gt,
    /// `f64.ge`: greater than or equal.
    F64Ge,
}

impl UnaryOperation {
    /// Binaryen's id of the operation.
    pub(crate) fn raw(self) -> BinaryenOp {
        // SAFETY: the operation getters have no precondition.
        unsafe {
            match self {
                Self::I32Clz => BinaryenClzInt32(),
                Self::I32Ctz => BinaryenCtzInt32(),
                Self::I32Popcnt => BinaryenPopcntInt32(),
                Self::I32Eqz => BinaryenEqZInt32(),
                Self::I64Clz => BinaryenClzInt64(),
                Self::I64Ctz => BinaryenCtzInt64(),
                Self::I64Popcnt => BinaryenPopcntInt64(),
                Self::I64Eqz => BinaryenEqZInt64(),
                Self::F64Abs => BinaryenAbsFloat64(),
                Self::F64Neg => BinaryenNegFloat64(),
                Self::F64Sqrt => BinaryenSqrtFloat64(),
                Self::F64Ceil => BinaryenCeilFloat64(),
                Self::F64Floor => BinaryenFloorFloat64(),
                Self::F64Trunc => BinaryenTruncFloat64(),
                Self::F64Nearest => BinaryenNearestFloat64(),
                Self::I32WrapI64 => BinaryenWrapInt64(),
                Self::I64ExtendI32S => BinaryenExtendSInt32(),
                Self::I64ExtendI32U => BinaryenExtendUInt32(),
                Self::I64TruncF64S => BinaryenTruncSFloat64ToInt64(),
                Self::I64TruncF64U => BinaryenTruncUFloat64ToInt64(),
                Self::I64TruncSatF64S => BinaryenTruncSatSFloat64ToInt64(),
                Self::I64TruncSatF64U => BinaryenTruncSatUFloat64ToInt64(),
                Self::F64ConvertI32S => BinaryenConvertSInt32ToFloat64(),
                Self::F64ConvertI32U => BinaryenConvertUInt32ToFloat64(),
                Self::F64ConvertI64S => BinaryenConvertSInt64ToFloat64(),
                Self::F64ConvertI64U => BinaryenConvertUInt64ToFloat64(),
                Self::I64ReinterpretF64 => BinaryenReinterpretFloat64(),
                Self::F64ReinterpretI64 => BinaryenReinterpretInt64(),
            }
        }
    }
}

impl BinaryOperation {
    /// Binaryen's id of the operation.
    pub(crate) fn raw(self) -> BinaryenOp {
        // SAFETY: the operation getters have no precondition.
        unsafe {
            match self {
                Self::I32Add => BinaryenAddInt32(),
                Self::I32Sub => BinaryenSubInt32(),
                Self::I32Mul => BinaryenMulInt32(),
                Self::I32DivS => BinaryenDivSInt32(),
                Self::I32DivU => BinaryenDivUInt32(),
                Self::I32RemS => BinaryenRemSInt32(),
                Self::I32RemU => BinaryenRemUInt32(),
                Self::I32And => BinaryenAndInt32(),
                Self::I32Or => BinaryenOrInt32(),
                Self::I32Xor => BinaryenXorInt32(),
                Self::I32Shl => BinaryenShlInt32(),
                Self::I32ShrS => BinaryenShrSInt32(),
                Self::I32ShrU => BinaryenShrUInt32(),
                Self::I32Eq => BinaryenEqInt32(),
                Self::I32Ne => BinaryenNeInt32(),
                Self::I32LtS => BinaryenLtSInt32(),
                Self::I32LtU => BinaryenLtUInt32(),
                Self::I32LeS => BinaryenLeSInt32(),
                Self::I32LeU => BinaryenLeUInt32(),
                Self::I32GtS => BinaryenGtSInt32(),
                Self::I32GtU => BinaryenGtUInt32(),
                Self::I32GeS => BinaryenGeSInt32(),
                Self::I32GeU => BinaryenGeUInt32(),
                Self::I64Add => BinaryenAddInt64(),
                Self::I64Sub => BinaryenSubInt64(),
                Self::I64Mul => BinaryenMulInt64(),
                Self::I64DivS => BinaryenDivSInt64(),
                Self::I64DivU => BinaryenDivUInt64(),
                Self::I64RemS => BinaryenRemSInt64(),
                Self::I64RemU => BinaryenRemUInt64(),
                Self::I64And => BinaryenAndInt64(),
                Self::I64Or => BinaryenOrInt64(),
                Self::I64Xor => BinaryenXorInt64(),
                Self::I64Shl => BinaryenShlInt64(),
                Self::I64ShrS => BinaryenShrSInt64(),
                Self::I64ShrU => BinaryenShrUInt64(),
                Self::I64Eq => BinaryenEqInt64(),
                Self::I64Ne => BinaryenNeInt64(),
                Self::I64LtS => BinaryenLtSInt64(),
                Self::I64LtU => BinaryenLtUInt64(),
                Self::I64LeS => BinaryenLeSInt64(),
                Self::I64LeU => BinaryenLeUInt64(),
                Self::I64GtS => BinaryenGtSInt64(),
                Self::I64GtU => BinaryenGtUInt64(),
                Self::I64GeS => BinaryenGeSInt64(),
                Self::I64GeU => BinaryenGeUInt64(),
                Self::F64Add => BinaryenAddFloat64(),
                Self::F64Sub => BinaryenSubFloat64(),
                Self::F64Mul => BinaryenMulFloat64(),
                Self::F64Div => BinaryenDivFloat64(),
                Self::F64Min => BinaryenMinFloat64(),
                Self::F64Max => BinaryenMaxFloat64(),
                Self::F64Copysign => BinaryenCopySignFloat64(),
                Self::F64Eq => BinaryenEqFloat64(),
                Self::F64Ne => BinaryenNeFloat64(),
                Self::F64Lt => BinaryenLtFloat64(),
                Self::F64Le => BinaryenLeFloat64(),
                Self::F64Gt => BinaryenGtFloat64(),
                Self::F64Ge => BinaryenGeFloat64(),
            }
        }
    }
}
