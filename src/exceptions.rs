//! Exception handling: [`Tag`]s, `throw`, `throw_ref` and `try_table` with its [`Catch`]
//! clauses.
//!
//! A tag is the type of an exception: the values it carries. Throws and catches name a tag by
//! its [`Tag`] handle, which only [`add_tag`](Module::add_tag) gives, so a tag they name always
//! exists, with its parameters: Binaryen ends the process when a `try_table` names a missing
//! tag, and its validator reads the tag's parameters. Optimisation removes the tags nothing uses,
//! and [`optimize`](Module::optimize) adds them back, so a tag's name stays taken.

#![expect(
    unsafe_code,
    reason = "builds tags and expressions through Binaryen's C API"
)]

use std::ptr;

use binaryen_sys_next::{
    BinaryenAddTag, BinaryenAddTagExport, BinaryenGetExport, BinaryenGetTag, BinaryenThrow,
    BinaryenThrowRef, BinaryenTryTable, BinaryenTypeNone,
};

use crate::error::count;
use crate::module::Brand;
use crate::{Error, Expression, Module, Name, Type};

/// A tag of the module whose brand it carries.
pub struct Tag<'id> {
    name: Name,
    brand: Brand<'id>,
}

/// A catch clause of a `try_table`: which exceptions it catches and the block it branches to,
/// which receives the tag's values, and the `exnref` of the exception after them when
/// `with_reference` is set.
pub struct Catch<'a, 'id> {
    /// The tag caught, or `None` to catch every exception (`catch_all`, `catch_all_ref`).
    pub tag: Option<&'a Tag<'id>>,
    /// The label of the enclosing block the clause branches to.
    pub label: &'a Name,
    /// Whether the block also receives the exception's `exnref` (`catch_ref`,
    /// `catch_all_ref`), which `throw_ref` throws again.
    pub with_reference: bool,
}

impl<'id> Module<'id> {
    /// Adds a tag named `name` whose exceptions carry values of these types.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateTag`] when the module has a tag of that name;
    /// [`Error::NotAValueType`] when a type isn't a number or a reference type;
    /// [`Error::TooMany`] when there are more types than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let fail = Name::new("fail")?;
    ///     module.add_tag(&fail, &[Type::i64()])?;
    ///     assert!(module.add_tag(&fail, &[]).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_tag(&mut self, name: &Name, params: &[Type]) -> Result<Tag<'id>, Error> {
        let params = Type::tuple_of(params, "tag parameters")?;
        // SAFETY: the module is live and on this thread; `name` is a NUL-terminated string live
        // for the calls, which Binaryen copies; the lookup returns null when there is no such
        // tag, which is checked before the tag is added (Binaryen ends the process on a
        // duplicate); the getter has no precondition.
        unsafe {
            if !BinaryenGetTag(self.raw(), name.as_ptr()).is_null() {
                return Err(Error::DuplicateTag(name.to_text()));
            }
            BinaryenAddTag(self.raw(), name.as_ptr(), params.raw(), BinaryenTypeNone());
        }
        self.record_tag(name.clone(), params);
        Ok(Tag {
            name: name.clone(),
            brand: self.brand(),
        })
    }

    /// Exports `tag` as `export`, so the host can tell its exceptions.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateExport`] when the module has an export of that name.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// let wasm = binaryen_next::with_module(|module| {
    ///     let trap = module.add_tag(&Name::new("trap")?, &[Type::i32()])?;
    ///     module.export_tag(&trap, &Name::new("trap")?)?;
    ///     assert!(module.export_tag(&trap, &Name::new("trap")?).is_err());
    ///     module.to_binary()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn export_tag(&mut self, tag: &Tag<'id>, export: &Name) -> Result<(), Error> {
        // SAFETY: the module is live and on this thread; the names are NUL-terminated strings
        // live for the calls; the lookup returns null when there is no such export, which is
        // checked before the export is added (Binaryen ends the process on a duplicate); the
        // tag is the module's (a `Tag` always names one).
        unsafe {
            if !BinaryenGetExport(self.raw(), export.as_ptr()).is_null() {
                return Err(Error::DuplicateExport(export.to_text()));
            }
            BinaryenAddTagExport(self.raw(), tag.name.as_ptr(), export.as_ptr());
        }
        Ok(())
    }

    /// `throw tag`: throws an exception of `tag` carrying `operands`.
    ///
    /// # Errors
    ///
    /// [`Error::TooMany`] when there are more operands than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
    ///     let body = module.throw(&fail, [module.i64(1)])?;
    ///     module.add_function(&Name::new("run")?, &[], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn throw(
        &self,
        tag: &Tag<'id>,
        operands: impl IntoIterator<Item = Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        let (mut operands, len) = Expression::into_raw_list(operands, "operands")?;
        // SAFETY: the module is live and on this thread; `operands` holds `len` expressions of
        // its own (their brand), which move here, their one place; the tag's name is a
        // NUL-terminated string live for the call.
        Ok(self.expression(unsafe {
            BinaryenThrow(self.raw(), tag.name.as_ptr(), operands.as_mut_ptr(), len)
        }))
    }

    /// `throw_ref`: throws again the exception `exception` (an `exnref`) refers to.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{AbstractHeapType, HeapType, Name, Nullability, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let exnref = Type::reference(HeapType::from(AbstractHeapType::Exn), Nullability::Nullable);
    ///     let body = module.throw_ref(module.local_get(0, exnref));
    ///     module.add_function(&Name::new("rethrow")?, &[exnref], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn throw_ref(&self, exception: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place.
        self.expression(unsafe { BinaryenThrowRef(self.raw(), exception.into_raw()) })
    }

    /// `try_table`: runs `body`; an exception it throws that a clause of `catches` catches (the
    /// first that does) branches to that clause's label, and any other goes on up. The
    /// `try_table` has `body`'s type.
    ///
    /// # Errors
    ///
    /// [`Error::TooMany`] when there are more clauses than Binaryen counts.
    ///
    /// # Examples
    ///
    /// A function that throws 42 with a tag and catches it, giving the value:
    ///
    /// ```
    /// use binaryen_next::{Catch, Name, Type};
    ///
    /// let wasm = binaryen_next::with_module(|module| {
    ///     let fail = module.add_tag(&Name::new("fail")?, &[Type::i64()])?;
    ///     let caught = Name::new("caught")?;
    ///     let throw = module.throw(&fail, [module.i64(42)])?;
    ///     let catch = Catch { tag: Some(&fail), label: &caught, with_reference: false };
    ///     let try_table = module.try_table(throw, &[catch])?;
    ///     let body = module.block(
    ///         Some(&caught),
    ///         [try_table, module.unreachable()],
    ///         Some(Type::i64()),
    ///     )?;
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     module.to_binary()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn try_table(
        &self,
        body: Expression<'id>,
        catches: &[Catch<'_, 'id>],
    ) -> Result<Expression<'id>, Error> {
        let len = count(catches.len(), "catch clauses")?;
        let mut tags: Vec<_> = catches
            .iter()
            .map(|catch| catch.tag.map_or(ptr::null(), |tag| tag.name.as_ptr()))
            .collect();
        let mut labels: Vec<_> = catches.iter().map(|catch| catch.label.as_ptr()).collect();
        let references: Vec<_> = catches.iter().map(|catch| catch.with_reference).collect();
        // SAFETY: the module is live and on this thread; `body` is its own (its brand) and moves
        // here, its one place; the three arrays hold `len` entries each; every tag is null
        // (catch every exception) or the name of one of the module's tags (a `Tag` names a tag
        // the module has: `optimize` keeps them), and every label a NUL-terminated string, all
        // live for the call.
        Ok(self.expression(unsafe {
            BinaryenTryTable(
                self.raw(),
                body.into_raw(),
                tags.as_mut_ptr(),
                labels.as_mut_ptr(),
                references.as_ptr(),
                len,
            )
        }))
    }
}
