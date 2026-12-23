//! The builders of numbers: constants, [`UnaryOperation`]s and [`BinaryOperation`]s.

#![expect(unsafe_code, reason = "builds expressions through Binaryen's C API")]

use binaryen_sys_next::{
    BinaryenBinary, BinaryenConst, BinaryenLiteralFloat64, BinaryenLiteralInt32,
    BinaryenLiteralInt64, BinaryenUnary,
};

use crate::{BinaryOperation, Expression, Module, UnaryOperation};

impl<'id> Module<'id> {
    /// `i32.const value`; booleans are `i32`s, `1` and `0`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     assert_eq!(module.i32(1).result_type(), Type::i32());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn i32(&self, value: i32) -> Expression<'id> {
        // SAFETY: the module is live and on this thread.
        self.expression(unsafe { BinaryenConst(self.raw(), BinaryenLiteralInt32(value)) })
    }

    /// `i64.const value`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     assert_eq!(module.i64(-7).result_type(), Type::i64());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn i64(&self, value: i64) -> Expression<'id> {
        // SAFETY: the module is live and on this thread.
        self.expression(unsafe { BinaryenConst(self.raw(), BinaryenLiteralInt64(value)) })
    }

    /// `f64.const value`, NaNs and infinities included, bit for bit.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     assert_eq!(module.f64(0.5).result_type(), Type::f64());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn f64(&self, value: f64) -> Expression<'id> {
        // SAFETY: the module is live and on this thread.
        self.expression(unsafe { BinaryenConst(self.raw(), BinaryenLiteralFloat64(value)) })
    }

    /// `operation` applied to `value`. That `value` has the type `operation` takes is checked when
    /// the module is validated.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Type, UnaryOperation};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let truncated = module.unary(UnaryOperation::I64TruncSatF64S, module.f64(2.5));
    ///     assert_eq!(truncated.result_type(), Type::i64());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn unary(&self, operation: UnaryOperation, value: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread, its operands are its own (their brand)
        // and move here, their one place; `operation` is one of Binaryen's unary operations.
        self.expression(unsafe { BinaryenUnary(self.raw(), operation.raw(), value.into_raw()) })
    }

    /// `operation` applied to `left` and `right`. That they have the type `operation` takes is
    /// checked when the module is validated.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::BinaryOperation;
    ///
    /// binaryen_next::with_module(|module| {
    ///     let sum = module.binary(BinaryOperation::I64Add, module.i64(2), module.i64(3));
    ///     assert_eq!(sum.result_type(), binaryen_next::Type::i64());
    /// });
    /// ```
    pub fn binary(
        &self,
        operation: BinaryOperation,
        left: Expression<'id>,
        right: Expression<'id>,
    ) -> Expression<'id> {
        // SAFETY: the module is live and on this thread, its operands are its own (their brand)
        // and move here, their one place; `operation` is one of Binaryen's binary operations.
        self.expression(unsafe {
            BinaryenBinary(
                self.raw(),
                operation.raw(),
                left.into_raw(),
                right.into_raw(),
            )
        })
    }
}
