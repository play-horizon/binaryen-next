//! The builders of locals: `local.get`, `local.set` and `local.tee`. A function's locals are its
//! parameters, then the locals [`add_function`](crate::Module::add_function) declares; that an
//! index names one, of the type given, is checked when the module is validated.

#![expect(unsafe_code, reason = "builds expressions through Binaryen's C API")]

use binaryen_sys_next::{BinaryenLocalGet, BinaryenLocalSet, BinaryenLocalTee};

use crate::{Expression, Module, Type};

impl<'id> Module<'id> {
    /// `local.get index`, a local of type `local_type`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.local_get(0, Type::i64());
    ///     module.add_function(&Name::new("identity")?, &[Type::i64()], &[Type::i64()], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn local_get(&self, index: u32, local_type: Type) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        self.expression(unsafe { BinaryenLocalGet(self.raw(), index, local_type.raw()) })
    }

    /// `local.set index value`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     // local 0 (the first after the no parameters) = 5
    ///     let body = module.local_set(0, module.i64(5));
    ///     module.add_function(&Name::new("run")?, &[], &[], &[Type::i64()], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn local_set(&self, index: u32, value: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        self.expression(unsafe { BinaryenLocalSet(self.raw(), index, value.into_raw()) })
    }

    /// `local.tee index value`: sets the local, of type `local_type`, and gives the value.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.local_tee(0, module.i64(5), Type::i64());
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[Type::i64()], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn local_tee(
        &self,
        index: u32,
        value: Expression<'id>,
        local_type: Type,
    ) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        self.expression(unsafe {
            BinaryenLocalTee(self.raw(), index, value.into_raw(), local_type.raw())
        })
    }
}
