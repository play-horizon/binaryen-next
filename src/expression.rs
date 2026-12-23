//! [`Expression`], an expression of a module: a node of Binaryen's IR, made by the module's
//! builders and moved into the one place it is used.

#![expect(
    unsafe_code,
    reason = "reads an expression's type through Binaryen's C API"
)]

use binaryen_sys_next::{BinaryenExpressionGetType, BinaryenExpressionRef};

use crate::error::count;
use crate::module::Brand;
use crate::{Error, Type};

/// An expression of the module whose brand it carries ([module](crate::Module)): a value, an
/// effect or control flow, which becomes part of the module once it is placed in a function's
/// body, directly or inside another expression.
///
/// It is neither `Copy` nor `Clone`: each expression has one place in the tree.
#[must_use = "an expression is part of the module only once it is placed in a function"]
pub struct Expression<'id> {
    raw: BinaryenExpressionRef,
    brand: Brand<'id>,
}

impl<'id> Expression<'id> {
    pub(crate) fn new(raw: BinaryenExpressionRef, brand: Brand<'id>) -> Self {
        Self { raw, brand }
    }

    /// The expression's type, as Binaryen worked it out from its operands: `unreachable` for
    /// one that never completes.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{BinaryOperation, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let less = module.binary(BinaryOperation::I64LtS, module.i64(1), module.i64(2));
    ///     assert_eq!(less.result_type(), Type::i32());
    ///     let branch = module.br_if(&binaryen_next::Name::new("l")?, less, None);
    ///     assert_eq!(branch.result_type(), Type::none());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    #[must_use]
    pub fn result_type(&self) -> Type {
        // SAFETY: the expression lives in its module's arena, and the module outlives it (its
        // brand).
        Type::from_raw(unsafe { BinaryenExpressionGetType(self.raw) })
    }

    /// The raw expression, given up to the builder it is placed in.
    pub(crate) fn into_raw(self) -> BinaryenExpressionRef {
        self.raw
    }

    /// The raw pointer of an optional expression: null for none, as the C API takes it.
    pub(crate) fn into_raw_or_null(expression: Option<Self>) -> BinaryenExpressionRef {
        expression.map_or(std::ptr::null_mut(), Self::into_raw)
    }

    /// The raw expressions of a list, with their count, for a builder that takes an array.
    pub(crate) fn into_raw_list(
        expressions: impl IntoIterator<Item = Self>,
        what: &'static str,
    ) -> Result<(Vec<BinaryenExpressionRef>, u32), Error> {
        let raw: Vec<_> = expressions.into_iter().map(Self::into_raw).collect();
        let len = count(raw.len(), what)?;
        Ok((raw, len))
    }
}
