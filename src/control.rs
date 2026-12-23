//! The builders of control flow: blocks, `if`, loops, branches, `return`, calls, `drop`,
//! `select`, `unreachable` and `nop`. Labels are [`Name`]s; that a branch targets an enclosing
//! block or loop, with a value of its type, and that a call names a function of the module with
//! its parameters' types, is checked when the module is validated.

#![expect(unsafe_code, reason = "builds expressions through Binaryen's C API")]

use binaryen_sys_next::{
    BinaryenBlock, BinaryenBreak, BinaryenCall, BinaryenDrop, BinaryenIf, BinaryenLoop,
    BinaryenNop, BinaryenReturn, BinaryenSelect, BinaryenSwitch, BinaryenTypeAuto,
    BinaryenUnreachable,
};

use crate::error::count;
use crate::{Error, Expression, Module, Name, Type};

impl<'id> Module<'id> {
    /// A block of `children`, run in order, labelled `label` for the branches inside it that
    /// leave it. Its type is `result`, or, when `None`, the type Binaryen works out from the
    /// last child and the branches to the label.
    ///
    /// # Errors
    ///
    /// [`Error::TooMany`] when there are more children than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.block(None, [module.nop(), module.i64(1)], None)?;
    ///     assert_eq!(body.result_type(), Type::i64());
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn block(
        &self,
        label: Option<&Name>,
        children: impl IntoIterator<Item = Expression<'id>>,
        result: Option<Type>,
    ) -> Result<Expression<'id>, Error> {
        let (mut children, len) = Expression::into_raw_list(children, "children")?;
        let label = label.map_or(std::ptr::null(), Name::as_ptr);
        let result = match result {
            Some(result) => result.raw(),
            // SAFETY: the getter has no precondition.
            None => unsafe { BinaryenTypeAuto() },
        };
        // SAFETY: the module is live and on this thread; `children` holds `len` expressions of
        // its own (their brand), which move here, their one place; `label` is null or a
        // NUL-terminated string live for the call.
        Ok(self.expression(unsafe {
            BinaryenBlock(self.raw(), label, children.as_mut_ptr(), len, result)
        }))
    }

    /// `if condition then else otherwise`, with no `else` arm when `otherwise` is `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.if_(module.local_get(0, Type::i32()), module.i64(1), Some(module.i64(2)));
    ///     module.add_function(&Name::new("run")?, &[Type::i32()], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn if_(
        &self,
        condition: Expression<'id>,
        then: Expression<'id>,
        otherwise: Option<Expression<'id>>,
    ) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; a missing `else` is null, as the C API takes it.
        self.expression(unsafe {
            BinaryenIf(
                self.raw(),
                condition.into_raw(),
                then.into_raw(),
                Expression::into_raw_or_null(otherwise),
            )
        })
    }

    /// A loop running `body`, labelled `label`: a branch to the label starts the body again.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     // loop $again { br_if $again (local.get 0) }: runs while its parameter isn't zero.
    ///     let again = Name::new("again")?;
    ///     let body = module.loop_(&again, module.br_if(&again, module.local_get(0, Type::i32()), None));
    ///     module.add_function(&Name::new("spin")?, &[Type::i32()], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn loop_(&self, label: &Name, body: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; `body` is its own (its brand) and moves
        // here, its one place; `label` is a NUL-terminated string live for the call.
        self.expression(unsafe { BinaryenLoop(self.raw(), label.as_ptr(), body.into_raw()) })
    }

    /// `br label`, with the value the target takes, if any.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let done = Name::new("done")?;
    ///     let body = module.block(Some(&done), [module.br(&done, Some(module.i64(1))), module.i64(2)], None)?;
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn br(&self, label: &Name, value: Option<Expression<'id>>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place; `label` is a NUL-terminated string live for the call; no
        // condition is null, as the C API takes it.
        self.expression(unsafe {
            BinaryenBreak(
                self.raw(),
                label.as_ptr(),
                std::ptr::null_mut(),
                Expression::into_raw_or_null(value),
            )
        })
    }

    /// `br_if label`: branches when `condition` (an `i32`) isn't zero, with the value the
    /// target takes, if any.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let done = Name::new("done")?;
    ///     let leave = module.br_if(&done, module.local_get(0, Type::i32()), None);
    ///     let body = module.block(Some(&done), [leave, module.nop()], None)?;
    ///     module.add_function(&Name::new("run")?, &[Type::i32()], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn br_if(
        &self,
        label: &Name,
        condition: Expression<'id>,
        value: Option<Expression<'id>>,
    ) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; `label` is a NUL-terminated string live for the call.
        self.expression(unsafe {
            BinaryenBreak(
                self.raw(),
                label.as_ptr(),
                condition.into_raw(),
                Expression::into_raw_or_null(value),
            )
        })
    }

    /// `br_table`: branches to `labels[index]`, or to `default` when `index` (an `i32`) is out
    /// of range, with the value the targets take, if any.
    ///
    /// # Errors
    ///
    /// [`Error::TooMany`] when there are more labels than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let (zero, other) = (Name::new("zero")?, Name::new("other")?);
    ///     let table = module.br_table(&[&zero], &other, module.local_get(0, Type::i32()), None)?;
    ///     let inner = module.block(Some(&zero), [table], None)?;
    ///     let body = module.block(Some(&other), [inner], None)?;
    ///     module.add_function(&Name::new("run")?, &[Type::i32()], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn br_table(
        &self,
        labels: &[&Name],
        default: &Name,
        index: Expression<'id>,
        value: Option<Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        let len = count(labels.len(), "labels")?;
        let mut labels: Vec<_> = labels.iter().map(|label| label.as_ptr()).collect();
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; `labels` holds `len` NUL-terminated strings, live for
        // the call like `default`.
        Ok(self.expression(unsafe {
            BinaryenSwitch(
                self.raw(),
                labels.as_mut_ptr(),
                len,
                default.as_ptr(),
                index.into_raw(),
                Expression::into_raw_or_null(value),
            )
        }))
    }

    /// `return`, with the function's results, if any (a tuple of them for several).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.return_(Some(module.i64(3)));
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn return_(&self, value: Option<Expression<'id>>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place.
        self.expression(unsafe { BinaryenReturn(self.raw(), Expression::into_raw_or_null(value)) })
    }

    /// `call function`, a function of the module (defined or imported) with these operands and
    /// these results.
    ///
    /// # Errors
    ///
    /// [`Error::NotAValueType`] when a result isn't a number or a reference type;
    /// [`Error::TooMany`] when a list is longer than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let (one, run) = (Name::new("one")?, Name::new("run")?);
    ///     let body = module.i64(1);
    ///     module.add_function(&one, &[], &[Type::i64()], &[], body)?;
    ///     let body = module.call(&one, [], &[Type::i64()])?;
    ///     module.add_function(&run, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn call(
        &self,
        function: &Name,
        operands: impl IntoIterator<Item = Expression<'id>>,
        results: &[Type],
    ) -> Result<Expression<'id>, Error> {
        let results = Type::tuple_of(results, "results")?;
        let (mut operands, len) = Expression::into_raw_list(operands, "operands")?;
        // SAFETY: the module is live and on this thread; `operands` holds `len` expressions of
        // its own (their brand), which move here, their one place; `function` is a
        // NUL-terminated string live for the call.
        Ok(self.expression(unsafe {
            BinaryenCall(
                self.raw(),
                function.as_ptr(),
                operands.as_mut_ptr(),
                len,
                results.raw(),
            )
        }))
    }

    /// `drop value`: evaluates `value` and discards it.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.drop_(module.i64(1));
    ///     assert_eq!(body.result_type(), Type::none());
    ///     module.add_function(&Name::new("run")?, &[], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn drop_(&self, value: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place.
        self.expression(unsafe { BinaryenDrop(self.raw(), value.into_raw()) })
    }

    /// `select`: `if_true` when `condition` (an `i32`) isn't zero, `if_false` otherwise, both
    /// evaluated.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.select(module.local_get(0, Type::i32()), module.i64(1), module.i64(2));
    ///     module.add_function(&Name::new("run")?, &[Type::i32()], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn select(
        &self,
        condition: Expression<'id>,
        if_true: Expression<'id>,
        if_false: Expression<'id>,
    ) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        self.expression(unsafe {
            BinaryenSelect(
                self.raw(),
                condition.into_raw(),
                if_true.into_raw(),
                if_false.into_raw(),
            )
        })
    }

    /// `unreachable`: traps.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.unreachable();
    ///     assert_eq!(body.result_type(), Type::unreachable());
    ///     module.add_function(&Name::new("trap")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn unreachable(&self) -> Expression<'id> {
        // SAFETY: the module is live and on this thread.
        self.expression(unsafe { BinaryenUnreachable(self.raw()) })
    }

    /// `nop`: does nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.nop();
    ///     module.add_function(&Name::new("run")?, &[], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn nop(&self) -> Expression<'id> {
        // SAFETY: the module is live and on this thread.
        self.expression(unsafe { BinaryenNop(self.raw()) })
    }
}
