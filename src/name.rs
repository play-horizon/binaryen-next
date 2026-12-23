//! [`Name`], a name Binaryen can take: of a function, an import, an export, a tag, a label or a
//! custom section.

use std::ffi::{CString, c_char};

use crate::Error;

/// A name: any text without a NUL byte, checked once, when it is made, so the builders that take
/// one can't fail on it.
///
/// Binaryen copies every name it is given into its own interned strings, so a `Name` only needs
/// to live for the call it is passed to.
///
/// # Examples
///
/// ```
/// use binaryen_next::Name;
///
/// assert!(Name::new("on_start").is_ok());
/// assert!(Name::new("a\0b").is_err());
/// ```
#[derive(Clone)]
pub struct Name(CString);

impl Name {
    /// Makes a name of `text`.
    ///
    /// # Errors
    ///
    /// [`Error::NulInName`] when `text` holds a NUL byte.
    pub fn new(text: &str) -> Result<Self, Error> {
        CString::new(text).map(Self).map_err(|_| Error::NulInName)
    }

    /// The name as the NUL-terminated string the C API takes, valid while `self` lives.
    pub(crate) fn as_ptr(&self) -> *const c_char {
        self.0.as_ptr()
    }

    /// The name's text.
    ///
    /// # Examples
    ///
    /// ```
    /// assert_eq!(binaryen_next::Name::new("on_start")?.to_text(), "on_start");
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    #[must_use]
    pub fn to_text(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}
