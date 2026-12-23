//! Passive data segments ([`DataSegment`], [`Module::add_passive_data`]): bytes kept in the
//! module, from which `array.new_data` ([`Module::array_new_data`]) makes arrays (a module's text
//! and the encodings of its constants).

#![expect(
    unsafe_code,
    reason = "builds data segments and expressions through Binaryen's C API"
)]

use std::ptr;

use binaryen_sys_next::{BinaryenAddDataSegment, BinaryenArrayNewData, BinaryenGetDataSegment};

use crate::error::count;
use crate::module::Brand;
use crate::{Error, Expression, HeapType, Module, Name};

/// A passive data segment of a module, which `array.new_data` reads from.
///
/// Only [`Module::add_passive_data`] makes one, so it always names a segment of its module
/// (optimisation removes segments nothing reads; [`Module::optimize`] adds them back).
pub struct DataSegment<'id> {
    name: Name,
    brand: Brand<'id>,
}

impl<'id> Module<'id> {
    /// Adds a passive data segment named `name` holding `bytes`.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateDataSegment`] when the module has a segment of that name;
    /// [`Error::TooMany`] when there are more bytes than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Name;
    ///
    /// binaryen_next::with_module(|module| {
    ///     let text = Name::new("text")?;
    ///     module.add_passive_data(&text, b"hi")?;
    ///     assert!(module.add_passive_data(&text, b"again").is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_passive_data(
        &mut self,
        name: &Name,
        bytes: &[u8],
    ) -> Result<DataSegment<'id>, Error> {
        let len = count(bytes.len(), "data segment bytes")?;
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the calls; the lookup returns null when there is no such segment, which is
        // checked before the segment is added; a passive segment has no memory and no offset
        // (null), and `bytes` holds `len` bytes, which Binaryen copies.
        unsafe {
            if !BinaryenGetDataSegment(self.raw(), name.as_ptr()).is_null() {
                return Err(Error::DuplicateDataSegment(name.to_text()));
            }
            BinaryenAddDataSegment(
                self.raw(),
                name.as_ptr(),
                ptr::null(),
                true,
                ptr::null_mut(),
                bytes.as_ptr().cast(),
                len,
            );
        }
        self.record_data(name.clone(), bytes.to_vec());
        Ok(DataSegment {
            name: name.clone(),
            brand: self.brand(),
        })
    }

    /// `array.new_data`: a new array of `heap_type` whose `size` elements are read from
    /// `segment`, from byte `offset`; it traps when the segment holds fewer bytes.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayType`] when `heap_type` isn't an array type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Name, Nullability, Storage, Type};
    ///
    /// let bytes = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::I8,
    ///     mutable: true,
    /// })])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let text = module.add_passive_data(&Name::new("text")?, b"hello")?;
    ///     let hello = module.array_new_data(bytes, &text, module.i32(0), module.i32(5))?;
    ///     let length = module.array_len(hello);
    ///     module.add_function(&Name::new("length")?, &[], &[Type::i32()], &[], length)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_new_data(
        &self,
        heap_type: HeapType,
        segment: &DataSegment<'id>,
        offset: Expression<'id>,
        size: Expression<'id>,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_array() {
            return Err(Error::NotAnArrayType);
        }
        // SAFETY: the module is live and on this thread; `heap_type` is an array type; the
        // segment's name is a NUL-terminated string live for the call, naming a segment of this
        // module (a `DataSegment` always does); the operands are its own (their brand) and move
        // here, their one place.
        Ok(self.expression(unsafe {
            BinaryenArrayNewData(
                self.raw(),
                heap_type.raw(),
                segment.name.as_ptr(),
                offset.into_raw(),
                size.into_raw(),
            )
        }))
    }
}
