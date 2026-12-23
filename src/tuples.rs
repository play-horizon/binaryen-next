//! The builders of tuples, the IR's several values in one expression: what a block that a
//! `catch_ref` clause branches to holds (the tag's values and the `exnref`), and the results of
//! a function with several.

#![expect(unsafe_code, reason = "builds expressions through Binaryen's C API")]

use binaryen_sys_next::{BinaryenTupleExtract, BinaryenTupleMake, BinaryenTypeArity};

use crate::{Error, Expression, Module, Type};

impl<'id> Module<'id> {
    /// `tuple.make`: the tuple of `operands`, in order.
    ///
    /// # Errors
    ///
    /// [`Error::NotAValueType`] when an operand's type is neither a value type nor
    /// `unreachable` (Binaryen can only make a tuple of values); [`Error::TooMany`] when there
    /// are more operands than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let pair = module.tuple_make([module.i64(1), module.f64(2.0)])?;
    ///     assert_eq!(pair.result_type(), Type::tuple(&[Type::i64(), Type::f64()])?);
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn tuple_make(
        &self,
        operands: impl IntoIterator<Item = Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        let operands: Vec<_> = operands.into_iter().collect();
        let fits = |operand: &Expression<'id>| {
            let operand_type = operand.result_type();
            operand_type.is_value() || operand_type == Type::unreachable()
        };
        if !operands.iter().all(fits) {
            return Err(Error::NotAValueType {
                what: "a tuple's operand",
            });
        }
        let (mut operands, len) = Expression::into_raw_list(operands, "operands")?;
        // SAFETY: the module is live and on this thread; `operands` holds `len` expressions of
        // its own (their brand), each a value or unreachable, which move here, their one place.
        Ok(self.expression(unsafe { BinaryenTupleMake(self.raw(), operands.as_mut_ptr(), len) }))
    }

    /// `tuple.extract index`: value `index` (from 0) of `tuple`.
    ///
    /// # Errors
    ///
    /// [`Error::TupleIndexOutOfRange`] when `tuple`'s type has no value `index` (Binaryen reads
    /// the value's type from it).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let pair = module.tuple_make([module.i64(1), module.f64(2.0)])?;
    ///     let second = module.tuple_extract(pair, 1)?;
    ///     assert_eq!(second.result_type(), Type::f64());
    ///     assert!(module.tuple_extract(module.i64(1), 1).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn tuple_extract(
        &self,
        tuple: Expression<'id>,
        index: u32,
    ) -> Result<Expression<'id>, Error> {
        let tuple_type = tuple.result_type();
        if tuple_type != Type::unreachable() {
            // SAFETY: every type has an arity.
            let arity = unsafe { BinaryenTypeArity(tuple_type.raw()) };
            if index >= arity {
                return Err(Error::TupleIndexOutOfRange { index, arity });
            }
        }
        // SAFETY: the module is live and on this thread; `tuple` is its own (its brand) and
        // moves here, its one place; its type has value `index`, or is unreachable.
        Ok(self.expression(unsafe { BinaryenTupleExtract(self.raw(), tuple.into_raw(), index) }))
    }
}
