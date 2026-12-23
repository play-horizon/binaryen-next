//! [`Error`], the one error type of the wrapper: every refusal of an operation, each made before
//! Binaryen sees the request, so a refused operation leaves the module as it was.

use thiserror::Error;

/// Why the wrapper refused an operation.
///
/// The checks are the ones Binaryen itself doesn't make before it acts on a request, and where
/// acting on a bad one would end the process or read out of bounds: names, duplicates, the
/// counts the C API takes as 32-bit numbers, the types a GC access reads its field from, the
/// initial values of globals, and the references inside a type group. Everything else about the IR (operand types, labels, local
/// indices, missing functions) is checked when the module is validated ([`Error::Invalid`]).
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// A name holds a NUL byte, which Binaryen's C strings can't carry.
    #[error("a name can't hold a NUL byte")]
    NulInName,
    /// The module already has a function, defined or imported, with this name.
    #[error("the module already has a function named `{0}`")]
    DuplicateFunction(String),
    /// The module has no function with this name, which an export names.
    #[error("the module has no function named `{0}`")]
    MissingFunction(String),
    /// The module already has an export with this name.
    #[error("the module already has an export named `{0}`")]
    DuplicateExport(String),
    /// The module already has a tag with this name.
    #[error("the module already has a tag named `{0}`")]
    DuplicateTag(String),
    /// The module already has a global, defined or imported, with this name.
    #[error("the module already has a global named `{0}`")]
    DuplicateGlobal(String),
    /// The module already has a data segment with this name.
    #[error("the module already has a data segment named `{0}`")]
    DuplicateDataSegment(String),
    /// A location names a source file the module wasn't given.
    #[error("no source file {0} was added to the module")]
    UnknownSourceFile(u32),
    /// A global's initial value isn't a constant expression: constants, null references,
    /// `global.get`, `struct.new`, `array.new` and `array.new_fixed`.
    #[error("the initial value of the global `{0}` isn't a constant expression")]
    GlobalNotConstant(String),
    /// A location's line is 0 (lines are counted from 1), or its line or column is above
    /// `i32::MAX`, the most a source map of Binaryen's holds.
    #[error("line {line}, column {column} is out of a source map's range")]
    LocationOutOfRange {
        /// The line given.
        line: u32,
        /// The column given.
        column: u32,
    },
    /// A custom section takes a name Binaryen reads a section of its own under (`build_id`,
    /// `dylink`, `.debug_…`).
    #[error("a custom section can't be named `{0}`, which Binaryen reads as its own")]
    ReservedSection(String),
    /// A source file's name holds what a JSON string must escape (`"`, `\`, a control
    /// character), which Binaryen's source map would write as it is.
    #[error("the source file name `{0}` holds a quote, a backslash or a control character")]
    SourceFileName(String),
    /// A prefix of functions' names holds Binaryen's wildcard, `*`, where it takes the text as
    /// it is.
    #[error("the name `{0}` holds a wildcard")]
    WildcardInName(String),
    /// A list (of operands, children, types, labels or bytes) has more than `u32::MAX` entries,
    /// the most Binaryen counts.
    #[error("a list of {what} is longer than Binaryen can count")]
    TooMany {
        /// What the list holds.
        what: &'static str,
    },
    /// A type that must be a value type (a number or a reference: the type of a parameter, a
    /// result, a local or a field) is `none`, `unreachable` or a tuple.
    #[error("{what} must be a number or a reference type")]
    NotAValueType {
        /// What the type is for.
        what: &'static str,
    },
    /// A struct access names a type that isn't a struct type.
    #[error("the type of a struct access isn't a struct type")]
    NotAStructType,
    /// An array access names a type that isn't an array type.
    #[error("the type of an array access isn't an array type")]
    NotAnArrayType,
    /// A struct access's reference is neither a reference to a struct type, nor a null
    /// reference, nor unreachable.
    #[error("the reference of a struct access isn't a struct reference")]
    NotAStructReference,
    /// An array access's reference is neither a reference to an array type, nor a null
    /// reference, nor unreachable.
    #[error("the reference of an array access isn't an array reference")]
    NotAnArrayReference,
    /// A struct access names a field its struct type, or the type of its reference, doesn't
    /// have.
    #[error("field {field} is out of range of a struct type with {fields} fields")]
    FieldOutOfRange {
        /// The field named.
        field: u32,
        /// The fields the struct type has.
        fields: u32,
    },
    /// A `tuple.extract` names a value its tuple doesn't have.
    #[error("value {index} is out of range of a tuple of {arity} values")]
    TupleIndexOutOfRange {
        /// The value named.
        index: u32,
        /// The values the tuple has.
        arity: u32,
    },
    /// A field of a type group refers to a type of the group the group doesn't have.
    #[error("type {index} of the group refers to type {target}, but the group has {len} types")]
    OutOfGroup {
        /// The type whose field refers outside the group.
        index: u32,
        /// The type it refers to.
        target: u32,
        /// The types the group has.
        len: u32,
    },
    /// Binaryen's type builder refused a type of a group: no definition is known to cause it, once
    /// the checks above passed.
    #[error("Binaryen refused type {index} of the group")]
    TypeRejected {
        /// The type refused.
        index: u32,
    },
    /// The module doesn't validate. Binaryen prints the reasons on standard error.
    #[error("the module doesn't validate (Binaryen printed the reasons on standard error)")]
    Invalid,
}

/// The length of a list as the 32-bit count the C API takes.
pub(crate) fn count(len: usize, what: &'static str) -> Result<u32, Error> {
    u32::try_from(len).map_err(|_| Error::TooMany { what })
}

#[cfg(test)]
mod tests {
    use super::{Error, count};

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_list_longer_than_32_bits_count_is_refused() {
        assert!(matches!(count(4_294_967_295, "bytes"), Ok(4_294_967_295)));
        assert!(matches!(
            count(4_294_967_296, "bytes"),
            Err(Error::TooMany { what: "bytes" })
        ));
    }
}
