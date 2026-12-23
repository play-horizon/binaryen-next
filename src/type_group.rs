//! Struct and array types: [`rec_group`] makes the types of one recursion group from their
//! [`Definition`]s, whose [`Field`]s may refer to any type of the group, itself included.
//!
//! Binaryen's type builder hands out temporary types for the references inside a group, which
//! die with the builder. They never leave this module: a definition names a type of its group by
//! its place ([`Storage::Group`]), and only the finished types are returned.

#![expect(unsafe_code, reason = "makes types through Binaryen's type builder")]

use std::ffi::c_int;

use binaryen_sys_next::{
    BinaryenPackedType, BinaryenPackedTypeInt8, BinaryenPackedTypeInt16,
    BinaryenPackedTypeNotPacked, BinaryenType, TypeBuilderBuildAndDispose, TypeBuilderCreate,
    TypeBuilderCreateRecGroup, TypeBuilderGetTempHeapType, TypeBuilderGetTempRefType,
    TypeBuilderRef, TypeBuilderSetArrayType, TypeBuilderSetStructType,
};

use crate::error::count;
use crate::{Error, HeapType, Nullability, Type};

/// The definition of one type of a group.
pub enum Definition {
    /// A struct type with these fields, in order (field 0 first).
    Struct(Vec<Field>),
    /// An array type whose elements are this field.
    Array(Field),
}

/// A field of a struct type, or the element of an array type.
pub struct Field {
    /// What the field stores.
    pub storage: Storage,
    /// Whether `struct.set` or `array.set` may change it.
    pub mutable: bool,
}

/// What a field stores.
pub enum Storage {
    /// An 8-bit integer, read as an `i32` (signed or not, as the read says): text bytes.
    I8,
    /// A 16-bit integer, read as an `i32`.
    I16,
    /// A value of this type, which must be a number or a reference type.
    Value(Type),
    /// A reference to the type at place `index` of the same group (itself included).
    Group {
        /// The place of the type in the group, from 0.
        index: u32,
        /// Whether the reference may be null.
        nullability: Nullability,
    },
}

/// Makes the types `definitions` describe as one recursion group, and returns them in the same
/// order.
///
/// A type belongs to its group: two types with the same fields are distinct, and a cast tells them
/// apart, unless their whole groups are identical and they have the same place in them, in which
/// case they are the same type, even made in separate calls. Every type is final (no subtype can be declared of it).
///
/// # Errors
///
/// [`Error::OutOfGroup`] when a field names a place the group doesn't have,
/// [`Error::NotAValueType`] when a field stores `none`, `unreachable` or a tuple,
/// [`Error::TooMany`] when a list is longer than Binaryen counts, and [`Error::TypeRejected`]
/// when Binaryen's type builder refuses the group.
///
/// # Examples
///
/// A linked list of `i64`, whose node refers to itself, and a byte array:
///
/// ```
/// use binaryen_next::{Definition, Field, Nullability, Storage, Type};
///
/// let types = binaryen_next::rec_group(&[
///     Definition::Struct(vec![
///         Field { storage: Storage::Value(Type::i64()), mutable: false },
///         Field {
///             storage: Storage::Group { index: 0, nullability: Nullability::Nullable },
///             mutable: true,
///         },
///     ]),
///     Definition::Array(Field { storage: Storage::I8, mutable: false }),
/// ])?;
/// assert!(types[0].is_struct());
/// assert!(types[1].is_array());
/// # Ok::<(), binaryen_next::Error>(())
/// ```
pub fn rec_group(definitions: &[Definition]) -> Result<Vec<HeapType>, Error> {
    let len = count(definitions.len(), "types")?;
    // Everything is checked before the builder exists: the C API can only dispose of a builder
    // by building it.
    let checked = (0..len)
        .zip(definitions)
        .map(|(index, definition)| checked(definition, index, len))
        .collect::<Result<Vec<_>, _>>()?;
    if checked.is_empty() {
        return Ok(Vec::new());
    }

    // SAFETY: the builder has `len` places, every one set below before the builder is built,
    // and is used on this thread only; every place a field names is checked to be below `len`;
    // every array passed has the length passed with it.
    unsafe {
        let builder = TypeBuilderCreate(len);
        for (index, definition) in (0..len).zip(checked) {
            match definition {
                Checked::Struct(fields, field_count) => {
                    let mut types = Vec::with_capacity(fields.len());
                    let mut packed = Vec::with_capacity(fields.len());
                    let mut mutable = Vec::with_capacity(fields.len());
                    for field in fields {
                        let (field_type, packing) = storage(builder, &field.storage);
                        types.push(field_type);
                        packed.push(packing);
                        mutable.push(field.mutable);
                    }
                    TypeBuilderSetStructType(
                        builder,
                        index,
                        types.as_mut_ptr(),
                        packed.as_mut_ptr(),
                        mutable.as_mut_ptr(),
                        field_count,
                    );
                }
                Checked::Array(element) => {
                    let (element_type, packing) = storage(builder, &element.storage);
                    TypeBuilderSetArrayType(
                        builder,
                        index,
                        element_type,
                        packing,
                        c_int::from(element.mutable),
                    );
                }
            }
        }
        TypeBuilderCreateRecGroup(builder, 0, len);
        let mut heap_types = vec![0; definitions.len()];
        let mut error_index = 0;
        let mut error_reason = 0;
        let built = TypeBuilderBuildAndDispose(
            builder,
            heap_types.as_mut_ptr(),
            &raw mut error_index,
            &raw mut error_reason,
        );
        if !built {
            return Err(Error::TypeRejected { index: error_index });
        }
        Ok(heap_types.into_iter().map(HeapType::from_raw).collect())
    }
}

/// A definition whose fields are checked, with a struct's field count as the `int` the type
/// builder takes.
enum Checked<'a> {
    Struct(&'a [Field], c_int),
    Array(&'a Field),
}

/// Checks the definition of the type at place `index` of a group of `len` types.
fn checked(definition: &Definition, index: u32, len: u32) -> Result<Checked<'_>, Error> {
    match definition {
        Definition::Struct(fields) => {
            let field_count =
                c_int::try_from(fields.len()).map_err(|_| Error::TooMany { what: "fields" })?;
            for field in fields {
                check(&field.storage, index, len)?;
            }
            Ok(Checked::Struct(fields, field_count))
        }
        Definition::Array(element) => {
            check(&element.storage, index, len)?;
            Ok(Checked::Array(element))
        }
    }
}

/// Checks a field of the type at place `index` of a group of `len` types.
fn check(storage: &Storage, index: u32, len: u32) -> Result<(), Error> {
    match *storage {
        Storage::I8 | Storage::I16 => Ok(()),
        Storage::Value(value_type) if value_type.is_value() => Ok(()),
        Storage::Value(_) => Err(Error::NotAValueType { what: "a field" }),
        Storage::Group { index: target, .. } if target < len => Ok(()),
        Storage::Group { index: target, .. } => Err(Error::OutOfGroup { index, target, len }),
    }
}

/// The type and the packing the type builder takes for a field: packed integers are `i32`s.
///
/// # Safety
///
/// `builder` is a live type builder, and a [`Storage::Group`] names one of its places.
unsafe fn storage(
    builder: TypeBuilderRef,
    storage: &Storage,
) -> (BinaryenType, BinaryenPackedType) {
    // SAFETY: the getters have no precondition; the caller guarantees the builder and the place.
    unsafe {
        match *storage {
            Storage::I8 => (Type::i32().raw(), BinaryenPackedTypeInt8()),
            Storage::I16 => (Type::i32().raw(), BinaryenPackedTypeInt16()),
            Storage::Value(value_type) => (value_type.raw(), BinaryenPackedTypeNotPacked()),
            Storage::Group { index, nullability } => {
                let heap_type = TypeBuilderGetTempHeapType(builder, index);
                let nullable = c_int::from(matches!(nullability, Nullability::Nullable));
                (
                    TypeBuilderGetTempRefType(builder, heap_type, nullable),
                    BinaryenPackedTypeNotPacked(),
                )
            }
        }
    }
}
