//! The types of the IR: [`Type`] (value types, references, and `none` and `unreachable`) and
//! [`HeapType`] (what a reference points to), with [`AbstractHeapType`] and [`Nullability`].
//!
//! Both are Binaryen's own type ids, which live as long as the process (Binaryen's type store is
//! global and keeps every type it made), so they are `Copy` and belong to no module. They are
//! only ever made by Binaryen, from its basic types or from a type group, so every value is a
//! type Binaryen knows.

#![expect(unsafe_code, reason = "reads and makes types through Binaryen's C API")]

use binaryen_sys_next::{
    BinaryenHeapType, BinaryenHeapTypeAny, BinaryenHeapTypeArray, BinaryenHeapTypeEq,
    BinaryenHeapTypeExn, BinaryenHeapTypeExt, BinaryenHeapTypeFunc, BinaryenHeapTypeI31,
    BinaryenHeapTypeIsArray, BinaryenHeapTypeIsBottom, BinaryenHeapTypeIsStruct,
    BinaryenHeapTypeNoexn, BinaryenHeapTypeNoext, BinaryenHeapTypeNofunc, BinaryenHeapTypeNone,
    BinaryenHeapTypeStruct, BinaryenStructTypeGetFieldType, BinaryenStructTypeGetNumFields,
    BinaryenType, BinaryenTypeArity, BinaryenTypeCreate, BinaryenTypeFloat32, BinaryenTypeFloat64,
    BinaryenTypeFromHeapType, BinaryenTypeGetHeapType, BinaryenTypeInt32, BinaryenTypeInt64,
    BinaryenTypeNone, BinaryenTypeUnreachable, BinaryenTypeVec128,
};

use crate::Error;
use crate::error::count;

/// A type of the IR: a number type, a reference type, `none` (no value) or `unreachable` (the
/// type of an expression that never completes).
///
/// # Examples
///
/// ```
/// use binaryen_next::{AbstractHeapType, HeapType, Nullability, Type};
///
/// let any = Type::reference(HeapType::from(AbstractHeapType::Any), Nullability::Nullable);
/// assert_eq!(any.heap_type(), Some(HeapType::from(AbstractHeapType::Any)));
/// assert_eq!(Type::i64().heap_type(), None);
/// ```
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Type(BinaryenType);

/// What a reference points to: an abstract heap type ([`AbstractHeapType`]) or a struct or
/// array type made by [`rec_group`](crate::rec_group).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HeapType(BinaryenHeapType);

/// The abstract heap types of Wasm GC and exception handling, each a hierarchy's top or bottom
/// or a type between them.
pub enum AbstractHeapType {
    /// `any`, the top of the internal hierarchy.
    Any,
    /// `eq`, the internal references `ref.eq` compares.
    Eq,
    /// `i31`, unboxed 31-bit integers.
    I31,
    /// `struct`, every struct type.
    Struct,
    /// `array`, every array type.
    Array,
    /// `none`, the bottom of the internal hierarchy: only null.
    None,
    /// `func`, the top of the function hierarchy.
    Func,
    /// `nofunc`, its bottom.
    NoFunc,
    /// `extern`, the top of the external hierarchy (the host's references).
    Extern,
    /// `noextern`, its bottom.
    NoExtern,
    /// `exn`, the top of the exception hierarchy (`exnref`).
    Exn,
    /// `noexn`, its bottom.
    NoExn,
}

/// Whether a reference type includes null.
#[derive(Clone, Copy)]
pub enum Nullability {
    /// The reference may be null (`ref null $t`).
    Nullable,
    /// The reference is never null (`ref $t`).
    NonNullable,
}

impl Type {
    /// `none`: no value, the type of an expression that leaves nothing.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// assert_eq!(Type::none().heap_type(), None);
    /// ```
    #[must_use]
    pub fn none() -> Self {
        // SAFETY: the basic-type getters have no precondition.
        Self(unsafe { BinaryenTypeNone() })
    }

    /// `unreachable`: the type of an expression that never completes (a branch, a throw).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// binaryen_next::with_module(|module| {
    ///     assert_eq!(module.unreachable().result_type(), Type::unreachable());
    /// });
    /// ```
    #[must_use]
    pub fn unreachable() -> Self {
        // SAFETY: the basic-type getters have no precondition.
        Self(unsafe { BinaryenTypeUnreachable() })
    }

    /// `i32`, which also holds booleans (`0` and `1`).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// binaryen_next::with_module(|module| assert_eq!(module.i32(1).result_type(), Type::i32()));
    /// ```
    #[must_use]
    pub fn i32() -> Self {
        // SAFETY: the basic-type getters have no precondition.
        Self(unsafe { BinaryenTypeInt32() })
    }

    /// `i64`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// binaryen_next::with_module(|module| assert_eq!(module.i64(1).result_type(), Type::i64()));
    /// ```
    #[must_use]
    pub fn i64() -> Self {
        // SAFETY: the basic-type getters have no precondition.
        Self(unsafe { BinaryenTypeInt64() })
    }

    /// `f64`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// binaryen_next::with_module(|module| assert_eq!(module.f64(1.0).result_type(), Type::f64()));
    /// ```
    #[must_use]
    pub fn f64() -> Self {
        // SAFETY: the basic-type getters have no precondition.
        Self(unsafe { BinaryenTypeFloat64() })
    }

    /// The reference type to `heap_type`, nullable or not.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{AbstractHeapType, HeapType, Nullability, Type};
    ///
    /// let eq = HeapType::from(AbstractHeapType::Eq);
    /// let nullable = Type::reference(eq, Nullability::Nullable);
    /// let non_null = Type::reference(eq, Nullability::NonNullable);
    /// assert_ne!(nullable, non_null);
    /// assert_eq!(non_null.heap_type(), Some(eq));
    /// ```
    #[must_use]
    pub fn reference(heap_type: HeapType, nullability: Nullability) -> Self {
        let nullable = matches!(nullability, Nullability::Nullable);
        // SAFETY: `heap_type` is a heap type Binaryen made (see the module's documentation).
        Self(unsafe { BinaryenTypeFromHeapType(heap_type.0, nullable) })
    }

    /// The heap type of a reference type; `None` for every other type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{AbstractHeapType, HeapType, Nullability, Type};
    ///
    /// let any = HeapType::from(AbstractHeapType::Any);
    /// assert_eq!(Type::reference(any, Nullability::Nullable).heap_type(), Some(any));
    /// assert_eq!(Type::f64().heap_type(), None);
    /// ```
    #[must_use]
    pub fn heap_type(self) -> Option<HeapType> {
        if !self.is_reference() {
            return None;
        }
        // SAFETY: `self` is a reference type, the precondition of the getter.
        Some(HeapType(unsafe { BinaryenTypeGetHeapType(self.0) }))
    }

    /// Whether the type is a reference type. The C API has no query for it: a type is one of
    /// the basic types, a tuple (whose arity isn't one), or a reference.
    fn is_reference(self) -> bool {
        // SAFETY: the basic-type getters have no precondition, and every type has an arity.
        unsafe {
            let basic = [
                BinaryenTypeNone(),
                BinaryenTypeUnreachable(),
                BinaryenTypeInt32(),
                BinaryenTypeInt64(),
                BinaryenTypeFloat32(),
                BinaryenTypeFloat64(),
                BinaryenTypeVec128(),
            ];
            !basic.contains(&self.0) && BinaryenTypeArity(self.0) == 1
        }
    }

    /// Whether the type is a value type: a number type or a reference type, what a parameter,
    /// a result, a local or a field holds.
    pub(crate) fn is_value(self) -> bool {
        // SAFETY: the basic-type getters have no precondition.
        let number = unsafe {
            [
                BinaryenTypeInt32(),
                BinaryenTypeInt64(),
                BinaryenTypeFloat32(),
                BinaryenTypeFloat64(),
                BinaryenTypeVec128(),
            ]
        };
        number.contains(&self.0) || self.is_reference()
    }

    /// Whether the type is what a local may hold: a value type, or a tuple of them (which
    /// Binaryen's binary writer splits into one local per value).
    pub(crate) fn is_local(self) -> bool {
        // SAFETY: every type has an arity; one above one is a tuple, which only
        // `Type::tuple_of` makes, of value types.
        self.is_value() || unsafe { BinaryenTypeArity(self.0) } > 1
    }

    /// The type of a list of values: `none` for no value, the type itself for one, a tuple for
    /// more (the type of a block that gives several values, such as the tag's values and the
    /// `exnref` a `catch_ref` clause branches with).
    ///
    /// # Errors
    ///
    /// [`Error::NotAValueType`] when a type isn't a number or a reference type;
    /// [`Error::TooMany`] when there are more types than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Type;
    ///
    /// assert_eq!(Type::tuple(&[])?, Type::none());
    /// assert_eq!(Type::tuple(&[Type::i64()])?, Type::i64());
    /// assert!(Type::tuple(&[Type::none(), Type::i64()]).is_err());
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn tuple(types: &[Type]) -> Result<Self, Error> {
        Self::tuple_of(types, "values")
    }

    /// [`Type::tuple`], naming what the types are for in its errors.
    pub(crate) fn tuple_of(types: &[Type], what: &'static str) -> Result<Self, Error> {
        if !types.iter().all(|element_type| element_type.is_value()) {
            return Err(Error::NotAValueType { what });
        }
        let len = count(types.len(), what)?;
        let mut raw: Vec<BinaryenType> = types.iter().map(|element_type| element_type.0).collect();
        // SAFETY: `raw` holds `len` value types; Binaryen copies them.
        Ok(Self(unsafe { BinaryenTypeCreate(raw.as_mut_ptr(), len) }))
    }

    pub(crate) fn from_raw(raw: BinaryenType) -> Self {
        Self(raw)
    }

    pub(crate) fn raw(self) -> BinaryenType {
        self.0
    }
}

impl HeapType {
    /// Whether the heap type is a struct type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{AbstractHeapType, Definition, Field, HeapType, Storage};
    ///
    /// let field = Field { storage: Storage::I8, mutable: false };
    /// let bytes = binaryen_next::rec_group(&[Definition::Array(field)])?[0];
    /// assert!(!bytes.is_struct());
    /// assert!(!HeapType::from(AbstractHeapType::Struct).is_struct()); // abstract, not a struct type
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    #[must_use]
    pub fn is_struct(self) -> bool {
        // SAFETY: `self` is a heap type Binaryen made.
        unsafe { BinaryenHeapTypeIsStruct(self.0) }
    }

    /// Whether the heap type is an array type.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Definition, Field, Storage};
    ///
    /// let field = Field { storage: Storage::I8, mutable: false };
    /// let bytes = binaryen_next::rec_group(&[Definition::Array(field)])?[0];
    /// assert!(bytes.is_array());
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    #[must_use]
    pub fn is_array(self) -> bool {
        // SAFETY: `self` is a heap type Binaryen made.
        unsafe { BinaryenHeapTypeIsArray(self.0) }
    }

    /// Whether the heap type is the bottom of its hierarchy (`none`, `nofunc`, `noextern`,
    /// `noexn`): a reference to it can only be null.
    pub(crate) fn is_bottom(self) -> bool {
        // SAFETY: `self` is a heap type Binaryen made.
        unsafe { BinaryenHeapTypeIsBottom(self.0) }
    }

    /// The type of field `field` of a struct type, or the reason there is none.
    pub(crate) fn field_type(self, field: u32) -> Result<Type, Error> {
        if !self.is_struct() {
            return Err(Error::NotAStructType);
        }
        // SAFETY: `self` is a struct type, the getters' precondition, and `field` is checked
        // against the number of fields before it is read.
        unsafe {
            let fields = BinaryenStructTypeGetNumFields(self.0);
            if field >= fields {
                return Err(Error::FieldOutOfRange { field, fields });
            }
            Ok(Type(BinaryenStructTypeGetFieldType(self.0, field)))
        }
    }

    pub(crate) fn from_raw(raw: BinaryenHeapType) -> Self {
        Self(raw)
    }

    pub(crate) fn raw(self) -> BinaryenHeapType {
        self.0
    }
}

impl From<AbstractHeapType> for HeapType {
    fn from(abstract_type: AbstractHeapType) -> Self {
        // SAFETY: the abstract heap type getters have no precondition.
        Self(unsafe {
            match abstract_type {
                AbstractHeapType::Any => BinaryenHeapTypeAny(),
                AbstractHeapType::Eq => BinaryenHeapTypeEq(),
                AbstractHeapType::I31 => BinaryenHeapTypeI31(),
                AbstractHeapType::Struct => BinaryenHeapTypeStruct(),
                AbstractHeapType::Array => BinaryenHeapTypeArray(),
                AbstractHeapType::None => BinaryenHeapTypeNone(),
                AbstractHeapType::Func => BinaryenHeapTypeFunc(),
                AbstractHeapType::NoFunc => BinaryenHeapTypeNofunc(),
                AbstractHeapType::Extern => BinaryenHeapTypeExt(),
                AbstractHeapType::NoExtern => BinaryenHeapTypeNoext(),
                AbstractHeapType::Exn => BinaryenHeapTypeExn(),
                AbstractHeapType::NoExn => BinaryenHeapTypeNoexn(),
            }
        })
    }
}
