//! The builders of Wasm GC: structs, arrays and references.
//!
//! A struct or array access names its type, as the instruction does (`struct.get $t i`), and is
//! checked before Binaryen sees it: Binaryen reads the accessed field from the type of the
//! access's reference without checking it, so the wrapper requires that type to be a reference
//! to a struct (or array) type with that field, a null reference, or unreachable. Whether the
//! reference's type is the named type or a subtype of it, and the types of the values, are
//! checked when the module is validated.

#![expect(unsafe_code, reason = "builds expressions through Binaryen's C API")]

use binaryen_sys_next::{
    BinaryenArrayCopy, BinaryenArrayGet, BinaryenArrayLen, BinaryenArrayNew, BinaryenArrayNewFixed,
    BinaryenArraySet, BinaryenArrayTypeGetElementType, BinaryenRefCast, BinaryenRefEq,
    BinaryenRefIsNull, BinaryenRefNull, BinaryenRefTest, BinaryenStructGet, BinaryenStructNew,
    BinaryenStructSet,
};

use crate::{Error, Expression, HeapType, Module, Nullability, Type};

impl<'id> Module<'id> {
    /// `struct.new heap_type` with a value for each field, in order; with no operands,
    /// `struct.new_default heap_type`, every field zero or null.
    ///
    /// # Errors
    ///
    /// [`Error::NotAStructType`] when `heap_type` isn't a struct type; [`Error::TooMany`] when
    /// there are more operands than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.struct_new(point, [module.i64(1)])?;
    ///     assert_eq!(new.result_type().heap_type(), Some(point));
    ///     assert!(module.struct_new(numbers, []).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn struct_new(
        &self,
        heap_type: HeapType,
        operands: impl IntoIterator<Item = Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_struct() {
            return Err(Error::NotAStructType);
        }
        let (mut operands, len) = Expression::into_raw_list(operands, "operands")?;
        // SAFETY: the module is live and on this thread; `operands` holds `len` expressions of
        // its own (their brand), which move here, their one place; `heap_type` is a struct type.
        Ok(self.expression(unsafe {
            BinaryenStructNew(self.raw(), operands.as_mut_ptr(), len, heap_type.raw())
        }))
    }

    /// `struct.get heap_type field`: the field of the struct `reference` points to, a packed field
    /// sign-extended when `signed` and zero-extended otherwise.
    ///
    /// # Errors
    ///
    /// [`Error::NotAStructType`] when `heap_type` isn't a struct type;
    /// [`Error::NotAStructReference`] when `reference` is neither a reference to a struct, nor a
    /// null reference, nor unreachable; [`Error::FieldOutOfRange`] when `heap_type`, or the type of
    /// `reference`, has no such field.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Nullability, Storage, Type};
    ///
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: false,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.struct_new(point, [module.i64(7)])?;
    ///     let field = module.struct_get(point, 0, new, false)?;
    ///     assert_eq!(field.result_type(), Type::i64());
    ///     assert!(module.struct_get(point, 1, module.ref_null(point), false).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn struct_get(
        &self,
        heap_type: HeapType,
        field: u32,
        reference: Expression<'id>,
        signed: bool,
    ) -> Result<Expression<'id>, Error> {
        let field_type = heap_type.field_type(field)?;
        check_struct_reference(&reference, field)?;
        // SAFETY: the module is live and on this thread; `reference` is its own (its brand) and
        // moves here, its one place; its type is a struct reference with the field, a null
        // reference or unreachable, the cases Binaryen's typing of the access handles.
        Ok(self.expression(unsafe {
            BinaryenStructGet(
                self.raw(),
                field,
                reference.into_raw(),
                field_type.raw(),
                signed,
            )
        }))
    }

    /// `struct.set heap_type field`: sets the field of the struct `reference` points to.
    ///
    /// # Errors
    ///
    /// [`Error::NotAStructType`] when `heap_type` isn't a struct type;
    /// [`Error::NotAStructReference`] when `reference` is neither a reference to a struct, nor a
    /// null reference, nor unreachable; [`Error::FieldOutOfRange`] when `heap_type`, or the type of
    /// `reference`, has no such field.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.struct_new(point, [module.i64(1)])?;
    ///     let set = module.struct_set(point, 0, new, module.i64(2))?;
    ///     assert_eq!(set.result_type(), Type::none());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn struct_set(
        &self,
        heap_type: HeapType,
        field: u32,
        reference: Expression<'id>,
        value: Expression<'id>,
    ) -> Result<Expression<'id>, Error> {
        heap_type.field_type(field)?;
        check_struct_reference(&reference, field)?;
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; the reference is checked as for `struct.get`.
        Ok(self.expression(unsafe {
            BinaryenStructSet(self.raw(), field, reference.into_raw(), value.into_raw())
        }))
    }

    /// `array.new heap_type`: an array of `size` (an `i32`) elements, each `initial_value`; with no
    /// `initial_value`, `array.new_default heap_type`, every element zero or null.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayType`] when `heap_type` isn't an array type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let zeros = module.array_new(numbers, module.i32(3), None)?;
    ///     let sevens = module.array_new(numbers, module.i32(3), Some(module.i64(7)))?;
    ///     assert_eq!(zeros.result_type(), sevens.result_type());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_new(
        &self,
        heap_type: HeapType,
        size: Expression<'id>,
        initial_value: Option<Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_array() {
            return Err(Error::NotAnArrayType);
        }
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; a missing `initial_value` is null, as the C API takes it.
        Ok(self.expression(unsafe {
            BinaryenArrayNew(
                self.raw(),
                heap_type.raw(),
                size.into_raw(),
                Expression::into_raw_or_null(initial_value),
            )
        }))
    }

    /// `array.new_fixed heap_type`: an array of `values`, in order.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayType`] when `heap_type` isn't an array type; [`Error::TooMany`] when
    /// there are more values than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.array_new_fixed(numbers, [module.i64(1), module.i64(2)])?;
    ///     assert_eq!(new.result_type().heap_type(), Some(numbers));
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_new_fixed(
        &self,
        heap_type: HeapType,
        values: impl IntoIterator<Item = Expression<'id>>,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_array() {
            return Err(Error::NotAnArrayType);
        }
        let (mut values, len) = Expression::into_raw_list(values, "values")?;
        // SAFETY: the module is live and on this thread; `values` holds `len` expressions of
        // its own (their brand), which move here, their one place.
        Ok(self.expression(unsafe {
            BinaryenArrayNewFixed(self.raw(), heap_type.raw(), values.as_mut_ptr(), len)
        }))
    }

    /// `array.get heap_type`: the element at `index` (an `i32`) of the array `reference` points to,
    /// a packed element sign-extended when `signed` and zero-extended otherwise; traps when
    /// out of bounds.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayType`] and [`Error::NotAnArrayReference`] (see the module's
    /// documentation).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.array_new_fixed(numbers, [module.i64(1)])?;
    ///     let first = module.array_get(numbers, new, module.i32(0), false)?;
    ///     assert_eq!(first.result_type(), Type::i64());
    ///     assert!(module.array_get(point, module.ref_null(point), module.i32(0), false).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_get(
        &self,
        heap_type: HeapType,
        reference: Expression<'id>,
        index: Expression<'id>,
        signed: bool,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_array() {
            return Err(Error::NotAnArrayType);
        }
        check_array_reference(&reference)?;
        // SAFETY: `heap_type` is an array type, the getter's precondition.
        let element = unsafe { BinaryenArrayTypeGetElementType(heap_type.raw()) };
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; the reference's type is an array reference, a null
        // reference or unreachable, the cases Binaryen's typing of the access handles.
        Ok(self.expression(unsafe {
            BinaryenArrayGet(
                self.raw(),
                reference.into_raw(),
                index.into_raw(),
                element,
                signed,
            )
        }))
    }

    /// `array.set heap_type`: sets the element at `index` (an `i32`) of the array `reference`
    /// points to; traps when out of bounds.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayType`] and [`Error::NotAnArrayReference`] (see the module's
    /// documentation).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.array_new_fixed(numbers, [module.i64(1)])?;
    ///     let set = module.array_set(numbers, new, module.i32(0), module.i64(2))?;
    ///     assert_eq!(set.result_type(), Type::none());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_set(
        &self,
        heap_type: HeapType,
        reference: Expression<'id>,
        index: Expression<'id>,
        value: Expression<'id>,
    ) -> Result<Expression<'id>, Error> {
        if !heap_type.is_array() {
            return Err(Error::NotAnArrayType);
        }
        check_array_reference(&reference)?;
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        Ok(self.expression(unsafe {
            BinaryenArraySet(
                self.raw(),
                reference.into_raw(),
                index.into_raw(),
                value.into_raw(),
            )
        }))
    }

    /// `array.len`: the length (an `i32`) of the array `reference` points to.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.array_new_fixed(numbers, [module.i64(1)])?;
    ///     assert_eq!(module.array_len(new).result_type(), Type::i32());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_len(&self, reference: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place.
        self.expression(unsafe { BinaryenArrayLen(self.raw(), reference.into_raw()) })
    }

    /// `array.copy`: copies `length` elements of `source` from `source_index` into
    /// `destination` from `destination_index` (all three `i32`s), overlapping or not; traps
    /// when out of bounds.
    ///
    /// # Errors
    ///
    /// [`Error::NotAnArrayReference`] when `destination` or `source` is neither an array
    /// reference, nor a null reference, nor unreachable (Binaryen reads their array types when
    /// it prints the expression, as validation does when it refuses it).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let source = module.array_new_fixed(numbers, [module.i64(1), module.i64(2)])?;
    ///     let destination = module.array_new(numbers, module.i32(2), None)?;
    ///     let copy = module.array_copy(destination, module.i32(0), source, module.i32(0), module.i32(2))?;
    ///     assert_eq!(copy.result_type(), Type::none());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn array_copy(
        &self,
        destination: Expression<'id>,
        destination_index: Expression<'id>,
        source: Expression<'id>,
        source_index: Expression<'id>,
        length: Expression<'id>,
    ) -> Result<Expression<'id>, Error> {
        check_array_reference(&destination)?;
        check_array_reference(&source)?;
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place; both references are array references, null
        // references or unreachable.
        Ok(self.expression(unsafe {
            BinaryenArrayCopy(
                self.raw(),
                destination.into_raw(),
                destination_index.into_raw(),
                source.into_raw(),
                source_index.into_raw(),
                length.into_raw(),
            )
        }))
    }

    /// `ref.null`: the null reference of `heap_type`'s hierarchy.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let null = module.ref_null(point);
    ///     assert!(null.result_type().heap_type().is_some());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn ref_null(&self, heap_type: HeapType) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; `heap_type` is a heap type Binaryen
        // made.
        self.expression(unsafe { BinaryenRefNull(self.raw(), heap_type.raw()) })
    }

    /// `ref.is_null`: `1` when `value` is null, `0` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let test = module.ref_is_null(module.ref_null(point));
    ///     assert_eq!(test.result_type(), Type::i32());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn ref_is_null(&self, value: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place.
        self.expression(unsafe { BinaryenRefIsNull(self.raw(), value.into_raw()) })
    }

    /// `ref.eq`: `1` when `left` and `right` are the same reference (or both null), `0`
    /// otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let same = module.ref_eq(module.ref_null(point), module.ref_null(point));
    ///     assert_eq!(same.result_type(), Type::i32());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn ref_eq(&self, left: Expression<'id>, right: Expression<'id>) -> Expression<'id> {
        // SAFETY: the module is live and on this thread; its operands are its own (their brand)
        // and move here, their one place.
        self.expression(unsafe { BinaryenRefEq(self.raw(), left.into_raw(), right.into_raw()) })
    }

    /// `ref.test`: `1` when `value` is a reference of the type `heap_type` and `nullability`
    /// make, `0` otherwise.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Nullability, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let new = module.struct_new(point, [module.i64(1)])?;
    ///     let test = module.ref_test(new, point, Nullability::NonNullable);
    ///     assert_eq!(test.result_type(), Type::i32());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn ref_test(
        &self,
        value: Expression<'id>,
        heap_type: HeapType,
        nullability: Nullability,
    ) -> Expression<'id> {
        let reference_type = Type::reference(heap_type, nullability);
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place; the cast type is a reference type.
        self.expression(unsafe {
            BinaryenRefTest(self.raw(), value.into_raw(), reference_type.raw())
        })
    }

    /// `ref.cast`: `value` as a reference of the type `heap_type` and `nullability` make;
    /// traps when it isn't one.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{AbstractHeapType, Definition, Field, HeapType, Nullability, Storage, Type};
    ///
    /// let numbers = binaryen_next::rec_group(&[Definition::Array(Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// })])?[0];
    /// let point = binaryen_next::rec_group(&[Definition::Struct(vec![Field {
    ///     storage: Storage::Value(Type::i64()),
    ///     mutable: true,
    /// }])])?[0];
    /// binaryen_next::with_module(|module| {
    ///     let any = Type::reference(HeapType::from(AbstractHeapType::Any), Nullability::Nullable);
    ///     let cast = module.ref_cast(module.local_get(0, any), point, Nullability::NonNullable);
    ///     assert_eq!(cast.result_type().heap_type(), Some(point));
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn ref_cast(
        &self,
        value: Expression<'id>,
        heap_type: HeapType,
        nullability: Nullability,
    ) -> Expression<'id> {
        let reference_type = Type::reference(heap_type, nullability);
        // SAFETY: the module is live and on this thread; the operand is its own (its brand) and
        // moves here, its one place; the cast type is a reference type.
        self.expression(unsafe {
            BinaryenRefCast(self.raw(), value.into_raw(), reference_type.raw())
        })
    }
}

/// Checks the reference of a struct access: Binaryen reads field `field` from its type.
fn check_struct_reference(reference: &Expression<'_>, field: u32) -> Result<(), Error> {
    let reference_type = reference.result_type();
    if reference_type == Type::unreachable() {
        return Ok(());
    }
    let Some(heap_type) = reference_type.heap_type() else {
        return Err(Error::NotAStructReference);
    };
    if heap_type.is_bottom() {
        return Ok(());
    }
    match heap_type.field_type(field) {
        Ok(_) => Ok(()),
        Err(Error::NotAStructType) => Err(Error::NotAStructReference),
        Err(error) => Err(error),
    }
}

/// Checks the reference of an array access: Binaryen reads the element type from its type.
fn check_array_reference(reference: &Expression<'_>) -> Result<(), Error> {
    let reference_type = reference.result_type();
    if reference_type == Type::unreachable() {
        return Ok(());
    }
    match reference_type.heap_type() {
        Some(heap_type) if heap_type.is_bottom() || heap_type.is_array() => Ok(()),
        _ => Err(Error::NotAnArrayReference),
    }
}
