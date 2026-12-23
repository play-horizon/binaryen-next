//! Globals: [`Module::add_global`] and [`Module::import_global`], read with
//! [`Module::global_get`] and written with [`Module::global_set`].

#![expect(
    unsafe_code,
    reason = "builds globals and expressions through Binaryen's C API"
)]

use binaryen_sys_next::{
    BinaryenAddGlobal, BinaryenAddGlobalImport, BinaryenArrayNewFixedGetNumValues,
    BinaryenArrayNewFixedGetValueAt, BinaryenArrayNewFixedId, BinaryenArrayNewGetInit,
    BinaryenArrayNewGetSize, BinaryenArrayNewId, BinaryenConstId, BinaryenExpressionGetId,
    BinaryenExpressionRef, BinaryenGetGlobal, BinaryenGlobalGet, BinaryenGlobalGetId,
    BinaryenGlobalSet, BinaryenRefNullId, BinaryenStructNewGetNumOperands,
    BinaryenStructNewGetOperandAt, BinaryenStructNewId,
};

use crate::{Error, Expression, Module, Name, Type};

impl<'id> Module<'id> {
    /// Adds a global named `name` of `global_type`, set to `init` when the module is instantiated,
    /// and changed by `global.set` when `mutable`. `init` is a constant expression, made of
    /// constants, null references, `global.get`, `struct.new`, `array.new` and `array.new_fixed`;
    /// validation checks that the globals it reads are immutable and added before this one.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateGlobal`] when the module has a global of that name;
    /// [`Error::NotAValueType`] when the type isn't a number or a reference type;
    /// [`Error::GlobalNotConstant`] when `init` isn't a constant expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let count = Name::new("count")?;
    ///     let zero = module.i64(0);
    ///     module.add_global(&count, Type::i64(), true, zero)?;
    ///     let one = module.i64(1);
    ///     assert!(module.add_global(&count, Type::i64(), true, one).is_err());
    ///     let body = module.global_get(&count, Type::i64());
    ///     module.add_function(&Name::new("read")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_global(
        &mut self,
        name: &Name,
        global_type: Type,
        mutable: bool,
        init: Expression<'id>,
    ) -> Result<(), Error> {
        self.check_new_global(name, global_type)?;
        let init = init.into_raw();
        if !is_constant(init) {
            return Err(Error::GlobalNotConstant(name.to_text()));
        }
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call, which Binaryen copies; no global has that name (checked: Binaryen
        // ends the process on a duplicate); `init` belongs to this module (its brand) and moves
        // here, its one place.
        unsafe {
            BinaryenAddGlobal(self.raw(), name.as_ptr(), global_type.raw(), mutable, init);
        }
        Ok(())
    }

    /// Adds a global named `name` that the module imports as `base` from the host's module
    /// `module`, of `global_type`, changed by `global.set` when `mutable`.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateGlobal`] when the module has a global of that name;
    /// [`Error::NotAValueType`] when the type isn't a number or a reference type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let seed = Name::new("seed")?;
    ///     module.import_global(&seed, &Name::new("host")?, &Name::new("seed")?, Type::i64(), false)?;
    ///     let body = module.global_get(&seed, Type::i64());
    ///     module.add_function(&Name::new("read")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn import_global(
        &mut self,
        name: &Name,
        module: &Name,
        base: &Name,
        global_type: Type,
        mutable: bool,
    ) -> Result<(), Error> {
        self.check_new_global(name, global_type)?;
        // SAFETY: the module is live and used on this thread; the names are NUL-terminated
        // strings live for the call, which Binaryen copies; no global has that name (checked).
        unsafe {
            BinaryenAddGlobalImport(
                self.raw(),
                name.as_ptr(),
                module.as_ptr(),
                base.as_ptr(),
                global_type.raw(),
                mutable,
            );
        }
        Ok(())
    }

    /// `global.get`: the value of the global `name`, of `global_type`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let seed = Name::new("seed")?;
    ///     module.import_global(&seed, &Name::new("host")?, &Name::new("seed")?, Type::i64(), false)?;
    ///     let body = module.global_get(&seed, Type::i64());
    ///     module.add_function(&Name::new("read")?, &[], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn global_get(&self, name: &Name, global_type: Type) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; `name` is a NUL-terminated string live
        // for the call; which global it names, and its type, are checked by validation.
        self.expression(unsafe { BinaryenGlobalGet(self.raw(), name.as_ptr(), global_type.raw()) })
    }

    /// `global.set`: sets the global `name` to `value`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let count = Name::new("count")?;
    ///     module.add_global(&count, Type::i64(), true, module.i64(0))?;
    ///     let body = module.global_set(&count, module.i64(5));
    ///     module.add_function(&Name::new("reset")?, &[], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn global_set(&self, name: &Name, value: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; `name` is a NUL-terminated string live
        // for the call; `value` is its own (its brand) and moves here, its one place.
        self.expression(unsafe { BinaryenGlobalSet(self.raw(), name.as_ptr(), value.into_raw()) })
    }

    /// Refuses a global name the module already has (Binaryen ends the process on a
    /// duplicate), and a type no global can have.
    fn check_new_global(&self, name: &Name, global_type: Type) -> Result<(), Error> {
        if !global_type.is_value() {
            return Err(Error::NotAValueType { what: "a global" });
        }
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call; the lookup returns null when there is no such global.
        if unsafe { BinaryenGetGlobal(self.raw(), name.as_ptr()) }.is_null() {
            Ok(())
        } else {
            Err(Error::DuplicateGlobal(name.to_text()))
        }
    }
}

/// Whether `init`, and every expression in it, is one a constant expression is made of. Binaryen
/// validates a global's initial value as the body of no function, and reads that missing function
/// for a local's access.
fn is_constant(init: BinaryenExpressionRef) -> bool {
    let mut left = vec![init];
    while let Some(expression) = left.pop() {
        // SAFETY: `expression` is live, being `init` or inside it, which its module's arena holds;
        // the ids have no precondition; each getter is called on an expression of the kind it
        // reads, with an index below the count it gives.
        unsafe {
            let id = BinaryenExpressionGetId(expression);
            if id == BinaryenStructNewId() {
                let count = BinaryenStructNewGetNumOperands(expression);
                left.extend((0..count).map(|at| BinaryenStructNewGetOperandAt(expression, at)));
            } else if id == BinaryenArrayNewFixedId() {
                let count = BinaryenArrayNewFixedGetNumValues(expression);
                left.extend((0..count).map(|at| BinaryenArrayNewFixedGetValueAt(expression, at)));
            } else if id == BinaryenArrayNewId() {
                left.push(BinaryenArrayNewGetSize(expression));
                let init = BinaryenArrayNewGetInit(expression);
                // Null for `array.new_default`.
                if !init.is_null() {
                    left.push(init);
                }
            } else if id != BinaryenConstId()
                && id != BinaryenRefNullId()
                && id != BinaryenGlobalGetId()
            {
                return false;
            }
        }
    }
    true
}
