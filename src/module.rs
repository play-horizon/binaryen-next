//! [`Module`], a Binaryen module being built, and [`with_module`], the only way to make one: its
//! functions, imports, exports and custom sections, its validation, its optimisation
//! ([`Optimization`]) and its binary.
//!
//! **Why a closure.** Binaryen allocates a module's expressions in the module's own arena, so an
//! expression placed in another module would dangle once its own module is gone, and one placed
//! twice would make the tree a graph Binaryen's passes don't expect. Every module therefore
//! carries a brand, an invariant lifetime `'id` that [`with_module`] gives each module afresh,
//! and every [`Expression`] carries its module's brand and moves into the one place it is used: an
//! expression of one module can't even be named in another's builders, nor used twice, and none
//! outlives its module.

#![expect(
    unsafe_code,
    reason = "builds, validates and writes modules through Binaryen's C API"
)]

use std::ffi::CStr;
use std::marker::PhantomData;
use std::ptr;
use std::slice;

use binaryen_sys_next::{
    BinaryenAddCustomSection, BinaryenAddDataSegment, BinaryenAddFunction,
    BinaryenAddFunctionExport, BinaryenAddFunctionImport, BinaryenAddPassToSkip, BinaryenAddTag,
    BinaryenClearPassArguments, BinaryenClearPassesToSkip, BinaryenExpressionRef,
    BinaryenFeatureBulkMemory, BinaryenFeatureExceptionHandling, BinaryenFeatureGC,
    BinaryenFeatureMultivalue, BinaryenFeatureMutableGlobals, BinaryenFeatureNontrappingFPToInt,
    BinaryenFeatureReferenceTypes, BinaryenFeatureSignExt, BinaryenFeatureTailCall,
    BinaryenFeatures, BinaryenFunctionSetDebugLocation, BinaryenGetDataSegment, BinaryenGetExport,
    BinaryenGetFunction, BinaryenGetTag, BinaryenModuleAddDebugInfoFileName,
    BinaryenModuleAllocateAndWrite, BinaryenModuleCreate, BinaryenModuleDispose,
    BinaryenModuleOptimize, BinaryenModuleRef, BinaryenModuleRunPasses, BinaryenModuleSetFeatures,
    BinaryenModuleValidate, BinaryenSetDebugInfo, BinaryenSetFastMath, BinaryenSetOptimizeLevel,
    BinaryenSetPassArgument, BinaryenSetShrinkLevel, BinaryenSetTrapsNeverHappen, BinaryenTypeNone,
    free,
};

use crate::error::count;
use crate::{Error, Expression, Name, Type, global_options};

/// The brand of a module and of its expressions and tags: an invariant lifetime, so two
/// modules' brands never unify.
pub(crate) type Brand<'id> = PhantomData<fn(&'id ()) -> &'id ()>;

/// A Binaryen module being built.
///
/// Made only by [`with_module`], and disposed of when the closure returns. Expressions are made
/// by the builders (`&self`); functions, imports, exports, tags and custom sections are added
/// with `&mut self`. A module is used on one thread: it is neither `Send` nor `Sync`.
pub struct Module<'id> {
    raw: BinaryenModuleRef,
    /// Every tag added, with its parameters: optimisation removes the tags nothing uses, and
    /// [`optimize`](Module::optimize) adds them back, so a [`Tag`](crate::Tag) handle always
    /// names a tag the module has, with the parameters it was made with.
    tags: Vec<(Name, Type)>,
    /// Every passive data segment added, with its bytes, which [`optimize`](Module::optimize)
    /// keeps the same way, so a [`DataSegment`](crate::DataSegment) always names one.
    data: Vec<(Name, Vec<u8>)>,
    /// The source locations of expressions made since the last function was added, which
    /// [`add_function`](Module::add_function) gives that function.
    locations: Vec<(BinaryenExpressionRef, Location)>,
    /// The number of source files added, which [`locate`](Module::locate) names by index.
    source_files: u32,
    /// The patterns (`prefix*`) of the functions [`optimize`](Module::optimize) never inlines.
    never_inlined: Vec<Name>,
    brand: Brand<'id>,
}

/// A place in a source file, which the source map of the binary gives the code of an
/// expression ([`Module::locate`], [`Module::to_binary_with_source_map`]).
#[derive(Clone, Copy)]
pub struct Location {
    /// The file, as [`Module::add_source_file`] numbered it.
    pub file: u32,
    /// The line, counted from 1, up to `i32::MAX`.
    pub line: u32,
    /// The column, counted from 0, up to `i32::MAX`.
    pub column: u32,
}

/// How Binaryen optimises a module: `wasm-opt`'s optimisation level (`-O0` to `-O4`, a higher
/// one taken as 4) and shrink level (0 to 2, `-Os` being shrink level 1 and `-Oz` 2, a higher one
/// taken as 2), and whether it may assume that no trap happens at run time (`wasm-opt`'s
/// `--traps-never-happen`). Floats always keep their exact WebAssembly semantics: Binaryen's
/// `--fast-math` is never set.
///
/// The constants are `wasm-opt`'s presets of the same names, but for its `flatten` pass, the first
/// of level 4, which is never run: it ends the process on a `try_table`. Level 0 still inlines, and
/// runs the passes Binaryen's default pipeline has at every level, where `wasm-opt -O0` runs none.
///
/// # Examples
///
/// ```
/// use binaryen_next::Optimization;
///
/// // `-O4 --traps-never-happen`.
/// let optimization = Optimization {
///     traps_never_happen: true,
///     ..Optimization::O4
/// };
/// assert_eq!((optimization.level, optimization.shrink), (4, 0));
/// let smaller = Optimization { shrink: 1, ..optimization };
/// assert_eq!((smaller.level, smaller.shrink), (4, 1));
/// ```
#[derive(Clone, Copy)]
pub struct Optimization {
    /// The optimisation level, 0 to 4.
    pub level: u8,
    /// The shrink level, 0 to 2.
    pub shrink: u8,
    /// Whether the optimiser may assume that no trap happens: code that would trap is taken as
    /// never reached, so it may remove or move it (an `if` whose arm traps, a load whose address
    /// may be out of bounds). Only for code that never relies on a trap.
    pub traps_never_happen: bool,
}

impl Optimization {
    /// `-O1`: quick optimisations.
    pub const O1: Self = Self::preset(1, 0);
    /// `-O2`: most optimisations.
    pub const O2: Self = Self::preset(2, 0);
    /// `-O3`: those of `-O2`, and some that take longer.
    pub const O3: Self = Self::preset(3, 0);
    /// `-O4`: those of `-O3`, with more work on locals, in two more passes.
    pub const O4: Self = Self::preset(4, 0);
    /// `-Os`: those of `-O2`, preferring smaller code.
    #[expect(non_upper_case_globals, reason = "`wasm-opt`'s name")]
    pub const Os: Self = Self::preset(2, 1);
    /// `-Oz`: those of `-O2`, preferring smaller code even more.
    #[expect(non_upper_case_globals, reason = "`wasm-opt`'s name")]
    pub const Oz: Self = Self::preset(2, 2);

    /// The preset of these levels, assuming nothing of traps.
    const fn preset(level: u8, shrink: u8) -> Self {
        Self {
            level,
            shrink,
            traps_never_happen: false,
        }
    }
}

/// Builds a module with `build`, which receives it empty, and returns what `build` returns
/// (the module's binary, typically). The module is disposed of when `build` returns.
///
/// Every module has the same WebAssembly features, which wasmtime enables by default: mutable
/// globals, non-trapping float-to-int conversions, sign extension, bulk memory, reference types,
/// multiple values, tail calls, garbage collection (Wasm GC) and exception handling
/// (`try_table`, `throw`, `throw_ref`). Validation refuses everything else, and the optimiser
/// never introduces it.
///
/// # Examples
///
/// ```
/// use binaryen_next::{BinaryOperation, Name, Optimization, Type};
///
/// let wasm = binaryen_next::with_module(|module| {
///     let add = Name::new("add")?;
///     let body = module.binary(
///         BinaryOperation::I64Add,
///         module.local_get(0, Type::i64()),
///         module.local_get(1, Type::i64()),
///     );
///     module.add_function(&add, &[Type::i64(), Type::i64()], &[Type::i64()], &[], body)?;
///     module.export_function(&add, &add)?;
///     module.optimize(Optimization::O2)?;
///     module.to_binary()
/// })?;
/// assert_eq!(wasm[..4], *b"\0asm");
/// # Ok::<(), binaryen_next::Error>(())
/// ```
///
/// An expression of one module can't be used in another:
///
/// ```compile_fail,E0521
/// binaryen_next::with_module(|first| {
///     binaryen_next::with_module(|second| {
///         let value = first.i64(1);
///         let _ = second.drop_(value);
///     });
/// });
/// ```
///
/// nor placed twice:
///
/// ```compile_fail,E0382
/// binaryen_next::with_module(|module| {
///     let value = module.i64(1);
///     let first = module.drop_(value);
///     let second = module.drop_(value);
/// });
/// ```
///
/// nor outlive its module:
///
/// ```compile_fail
/// let escaped = binaryen_next::with_module(|module| module.i64(1));
/// ```
pub fn with_module<R>(build: impl for<'id> FnOnce(&mut Module<'id>) -> R) -> R {
    // SAFETY: creating a module and setting its features have no precondition. The module is
    // disposed of once, when `module` is dropped (also if `build` panics).
    let raw = unsafe {
        let raw = BinaryenModuleCreate();
        BinaryenModuleSetFeatures(raw, features());
        raw
    };
    let mut module = Module {
        raw,
        tags: Vec::new(),
        data: Vec::new(),
        locations: Vec::new(),
        source_files: 0,
        never_inlined: Vec::new(),
        brand: PhantomData,
    };
    build(&mut module)
}

/// The features of every module ([`with_module`]).
fn features() -> BinaryenFeatures {
    // SAFETY: the feature getters have no precondition.
    unsafe {
        BinaryenFeatureMutableGlobals()
            | BinaryenFeatureNontrappingFPToInt()
            | BinaryenFeatureSignExt()
            | BinaryenFeatureBulkMemory()
            | BinaryenFeatureReferenceTypes()
            | BinaryenFeatureMultivalue()
            | BinaryenFeatureTailCall()
            | BinaryenFeatureGC()
            | BinaryenFeatureExceptionHandling()
    }
}

impl<'id> Module<'id> {
    /// Adds a function named `name`, with these parameters (locals `0..params.len()`) and
    /// results, `locals` as its further locals (numbered after the parameters), and `body`.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateFunction`] when the module has a function, defined or imported, of
    /// that name; [`Error::NotAValueType`] when a parameter or a result isn't a number or a
    /// reference type, or a local isn't one nor a [tuple](Type::tuple) of them;
    /// [`Error::TooMany`] when a list is longer than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let double = Name::new("double")?;
    ///     let x = || module.local_get(0, Type::i64());
    ///     let body = module.binary(binaryen_next::BinaryOperation::I64Add, x(), x());
    ///     module.add_function(&double, &[Type::i64()], &[Type::i64()], &[], body)?;
    ///     assert!(module.add_function(&double, &[], &[], &[], module.nop()).is_err());
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_function(
        &mut self,
        name: &Name,
        params: &[Type],
        results: &[Type],
        locals: &[Type],
        body: Expression<'id>,
    ) -> Result<(), Error> {
        self.check_new_function(name)?;
        let params = Type::tuple_of(params, "parameters")?;
        let results = Type::tuple_of(results, "results")?;
        if !locals.iter().all(|local| local.is_local()) {
            return Err(Error::NotAValueType { what: "a local" });
        }
        let local_count = count(locals.len(), "locals")?;
        let mut locals: Vec<_> = locals.iter().map(|local| local.raw()).collect();
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call, which Binaryen copies; `locals` holds `local_count` types; `body`
        // belongs to this module (its brand) and is placed nowhere else (it moves here). The
        // locations recorded are of expressions of this module; one that isn't part of the
        // function's body is an entry of its location map that nothing reads.
        unsafe {
            let function = BinaryenAddFunction(
                self.raw,
                name.as_ptr(),
                params.raw(),
                results.raw(),
                locals.as_mut_ptr(),
                local_count,
                body.into_raw(),
            );
            for (expression, location) in self.locations.drain(..) {
                BinaryenFunctionSetDebugLocation(
                    function,
                    expression,
                    location.file,
                    location.line,
                    location.column,
                );
            }
        }
        Ok(())
    }

    /// Adds a source file named `name` to the module's debug information, numbered from 0 in
    /// the order files are added, for the [`Location`]s of its expressions.
    ///
    /// # Errors
    ///
    /// [`Error::SourceFileName`] when the name holds `"`, `\` or a control character: Binaryen
    /// writes it into the source map's JSON as it is, where those would break the JSON.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Name;
    ///
    /// binaryen_next::with_module(|module| {
    ///     assert_eq!(module.add_source_file(&Name::new("main")?)?, 0);
    ///     assert_eq!(module.add_source_file(&Name::new("more")?)?, 1);
    ///     assert!(module.add_source_file(&Name::new("a\"b")?).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_source_file(&mut self, name: &Name) -> Result<u32, Error> {
        let text = name.to_text();
        if text
            .chars()
            .any(|character| character == '"' || character == '\\' || character.is_control())
        {
            return Err(Error::SourceFileName(text));
        }
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call, which Binaryen copies.
        let file = unsafe { BinaryenModuleAddDebugInfoFileName(self.raw, name.as_ptr()) };
        self.source_files = file + 1;
        Ok(file)
    }

    /// Gives `expression` the source location `location`, which the source map of the binary
    /// maps its code to. The location is given to the next function added
    /// ([`add_function`](Module::add_function)), so it is recorded for an expression of that
    /// function's body, built before it is added.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownSourceFile`] when `location`'s file isn't one
    /// [`add_source_file`](Module::add_source_file) added; [`Error::LocationOutOfRange`] when its
    /// line is 0, or its line or column is above `i32::MAX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Location, Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let file = module.add_source_file(&Name::new("main")?)?;
    ///     let body = module.locate(module.i64(1), Location { file, line: 2, column: 0 })?;
    ///     let unknown = Location { file: file + 1, line: 2, column: 0 };
    ///     assert!(module.locate(module.i64(1), unknown).is_err());
    ///     module.add_function(&Name::new("one")?, &[], &[Type::i64()], &[], body)?;
    ///     let (_, source_map) = module.to_binary_with_source_map()?;
    ///     assert!(!source_map.contains("\"mappings\":\"\""));
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn locate(
        &mut self,
        expression: Expression<'id>,
        location: Location,
    ) -> Result<Expression<'id>, Error> {
        // Binaryen indexes its file names by the location's file without a check (its printer
        // and its source map writer): only a file added is named.
        if location.file >= self.source_files {
            return Err(Error::UnknownSourceFile(location.file));
        }
        // The source map holds the differences between locations, which Binaryen computes in 32-bit
        // signed integers, from a line it takes as counted from 1.
        let Location { line, column, .. } = location;
        if line == 0 || i32::try_from(line).is_err() || i32::try_from(column).is_err() {
            return Err(Error::LocationOutOfRange { line, column });
        }
        let raw = expression.into_raw();
        self.locations.push((raw, location));
        Ok(self.expression(raw))
    }

    /// Adds a function named `name` that the module imports as `base` from the host's module
    /// `module`: a host call, with these parameters and results.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateFunction`] when the module has a function of that name;
    /// [`Error::NotAValueType`] when a parameter or a result isn't a number or a reference type;
    /// [`Error::TooMany`] when a list is longer than Binaryen counts.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let log = Name::new("log")?;
    ///     module.import_function(&log, &Name::new("host")?, &Name::new("log")?, &[Type::i64()], &[])?;
    ///     let body = module.call(&log, [module.i64(7)], &[])?;
    ///     module.add_function(&Name::new("run")?, &[], &[], &[], body)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn import_function(
        &mut self,
        name: &Name,
        module: &Name,
        base: &Name,
        params: &[Type],
        results: &[Type],
    ) -> Result<(), Error> {
        self.check_new_function(name)?;
        let params = Type::tuple_of(params, "parameters")?;
        let results = Type::tuple_of(results, "results")?;
        // SAFETY: the module is live and used on this thread; the names are NUL-terminated
        // strings live for the call, which Binaryen copies.
        unsafe {
            BinaryenAddFunctionImport(
                self.raw,
                name.as_ptr(),
                module.as_ptr(),
                base.as_ptr(),
                params.raw(),
                results.raw(),
            );
        }
        Ok(())
    }

    /// Exports the function `function`, defined or imported, as `export`.
    ///
    /// # Errors
    ///
    /// [`Error::MissingFunction`] when the module has no function of that name (add it first);
    /// [`Error::DuplicateExport`] when the module has an export of that name.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Name;
    ///
    /// binaryen_next::with_module(|module| {
    ///     let run = Name::new("run")?;
    ///     assert!(module.export_function(&run, &run).is_err()); // no such function yet
    ///     let nop = module.nop();
    ///     module.add_function(&run, &[], &[], &[], nop)?;
    ///     module.export_function(&run, &Name::new("on_start")?)?;
    ///     module.validate()
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn export_function(&mut self, function: &Name, export: &Name) -> Result<(), Error> {
        // SAFETY: the module is live and used on this thread; the names are NUL-terminated
        // strings live for the calls; the lookups return null when there is no such function or
        // export, which is checked before the export is added (Binaryen ends the process on a
        // duplicate export, and on an export of a missing function).
        unsafe {
            if BinaryenGetFunction(self.raw, function.as_ptr()).is_null() {
                return Err(Error::MissingFunction(function.to_text()));
            }
            if !BinaryenGetExport(self.raw, export.as_ptr()).is_null() {
                return Err(Error::DuplicateExport(export.to_text()));
            }
            BinaryenAddFunctionExport(self.raw, function.as_ptr(), export.as_ptr());
        }
        Ok(())
    }

    /// Adds a custom section named `name` holding `contents`, written after the module's other
    /// sections, in the order they were added. Several may have the same name.
    ///
    /// # Errors
    ///
    /// [`Error::TooMany`] when `contents` is longer than Binaryen counts;
    /// [`Error::ReservedSection`] for the names Binaryen reads as its own: `build_id`, whose
    /// contents it parses without a check when it writes a source map; those starting with
    /// `.debug_`, which it parses and rewrites as DWARF; and `dylink`, which it doesn't write.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Name;
    ///
    /// let wasm = binaryen_next::with_module(|module| {
    ///     module.add_custom_section(&Name::new("example.version")?, &[1])?;
    ///     module.to_binary()
    /// })?;
    /// assert!(wasm.ends_with(b"example.version\x01"));
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn add_custom_section(&mut self, name: &Name, contents: &[u8]) -> Result<(), Error> {
        let text = name.to_text();
        if matches!(text.as_str(), "build_id" | "dylink") || text.starts_with(".debug_") {
            return Err(Error::ReservedSection(text));
        }
        let len = count(contents.len(), "custom section bytes")?;
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call; `contents` holds `len` bytes, which Binaryen copies.
        unsafe {
            BinaryenAddCustomSection(self.raw, name.as_ptr(), contents.as_ptr().cast(), len);
        }
        Ok(())
    }

    /// Validates the module against its features: the types of every expression, the labels
    /// branched to, the locals, the functions called and exported, the tags.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when it doesn't validate; Binaryen prints the reasons on standard
    /// error.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     // A function declared to give an `i64` whose body gives an `i32`.
    ///     let body = module.i32(1);
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     assert!(module.validate().is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn validate(&self) -> Result<(), Error> {
        // SAFETY: the module is live and used on this thread; the validator reads options of
        // the module only.
        if unsafe { BinaryenModuleValidate(self.raw) } {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }

    /// Keeps every function whose name starts with `prefix` from being inlined by
    /// [`optimize`](Module::optimize), so each keeps a frame of its own in a stack trace. The
    /// prefix is applied when the module is optimised, to the functions it has then, in one pass
    /// over them.
    ///
    /// # Errors
    ///
    /// [`Error::WildcardInName`] when the prefix holds `*`, which Binaryen's pass would read as
    /// a wildcard (its only one).
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::Name;
    ///
    /// binaryen_next::with_module(|module| {
    ///     module.never_inline_prefixed(&Name::new("framed.")?)?;
    ///     assert!(module.never_inline_prefixed(&Name::new("a*")?).is_err());
    ///     Ok::<(), binaryen_next::Error>(())
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn never_inline_prefixed(&mut self, prefix: &Name) -> Result<(), Error> {
        let text = prefix.to_text();
        if text.contains('*') {
            return Err(Error::WildcardInName(text));
        }
        self.never_inlined.push(Name::new(&format!("{text}*"))?);
        Ok(())
    }

    /// Runs Binaryen's default optimisation passes on the module, at the levels of
    /// `optimization`. The functions are inlined first, before the other passes fold the located
    /// expressions away: Binaryen's inliner gives the location of a call, when it has one of its
    /// own, to the block that replaces it, and the inlined code keeps its own locations. Then, and
    /// once the passes ran, each expression a located expression holds that has no location of
    /// its own takes its parent's (or its previous sibling's), so the code inlined into a located
    /// expression maps to its location, unless the code is located itself. Functions named by
    /// [`never_inline_prefixed`](Module::never_inline_prefixed) are kept from inlining first.
    /// The module is validated first: Binaryen's passes expect valid IR. The
    /// passes remove the tags nothing uses; they are added back, so every [`Tag`](crate::Tag)
    /// handle still names its tag (an expression built before and placed after, a `try_table`
    /// naming one, stays valid).
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when the module doesn't validate; it is then left as it was.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Name, Type};
    ///
    /// binaryen_next::with_module(|module| {
    ///     let body = module.binary(
    ///         binaryen_next::BinaryOperation::I64Add,
    ///         module.i64(2),
    ///         module.i64(3),
    ///     );
    ///     let run = Name::new("run")?;
    ///     module.add_function(&run, &[], &[Type::i64()], &[], body)?;
    ///     module.export_function(&run, &run)?;
    ///     module.optimize(binaryen_next::Optimization::Oz)
    /// })?;
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn optimize(&mut self, optimization: Optimization) -> Result<(), Error> {
        self.validate()?;
        let optimize_level = i32::from(optimization.level.min(4));
        let shrink_level = i32::from(optimization.shrink.min(2));
        let _options = global_options::lock();
        let mut no_inline = [c"no-inline".as_ptr()];
        for pattern in &self.never_inlined {
            // SAFETY: the module is live, valid, and used on this thread; the global options
            // (the pass argument) are set, read and cleared under their lock; the pass's name and
            // its argument, a pattern whose only wildcard is its last `*`, are NUL-terminated
            // strings live for the calls, and `no_inline` holds one pass.
            unsafe {
                BinaryenSetPassArgument(c"no-inline".as_ptr(), pattern.as_ptr());
                BinaryenModuleRunPasses(self.raw, no_inline.as_mut_ptr(), 1);
                BinaryenClearPassArguments();
            }
        }
        // SAFETY: the module is live, valid, and used on this thread; the global options are
        // set, read and cleared under their lock; `first` and `last` hold passes' NUL-terminated
        // names, two and one; `flatten`, which ends the process on a `try_table`, is skipped:
        // neither of the two passes of level 4 after it (`simplify-locals-notee-nostructure` and
        // `local-cse`) needs flat IR to be right, only to find more.
        unsafe {
            BinaryenSetOptimizeLevel(optimize_level);
            BinaryenSetShrinkLevel(shrink_level);
            BinaryenSetTrapsNeverHappen(optimization.traps_never_happen);
            BinaryenSetFastMath(false);
            BinaryenSetDebugInfo(false);
            let mut first = [c"inlining".as_ptr(), c"propagate-debug-locs".as_ptr()];
            BinaryenModuleRunPasses(self.raw, first.as_mut_ptr(), 2);
            BinaryenAddPassToSkip(c"flatten".as_ptr());
            BinaryenModuleOptimize(self.raw);
            BinaryenClearPassesToSkip();
            let mut last = [c"propagate-debug-locs".as_ptr()];
            BinaryenModuleRunPasses(self.raw, last.as_mut_ptr(), 1);
        }
        for (name, bytes) in &self.data {
            // SAFETY: the module is live and on this thread; `name` is a NUL-terminated string
            // live for the calls; the lookup returns null when the passes removed the segment,
            // which is then added back as it was made: passive, with its bytes (`bytes.len()` was
            // counted in a `u32` when it was first added).
            unsafe {
                if BinaryenGetDataSegment(self.raw, name.as_ptr()).is_null() {
                    BinaryenAddDataSegment(
                        self.raw,
                        name.as_ptr(),
                        ptr::null(),
                        true,
                        ptr::null_mut(),
                        bytes.as_ptr().cast(),
                        count(bytes.len(), "data segment bytes")?,
                    );
                }
            }
        }
        for (name, params) in &self.tags {
            // SAFETY: the module is live and on this thread; `name` is a NUL-terminated string
            // live for the calls; the lookup returns null when the passes removed the tag, which
            // is then added back as it was made (with no duplicate, which would end the process).
            unsafe {
                if BinaryenGetTag(self.raw, name.as_ptr()).is_null() {
                    BinaryenAddTag(self.raw, name.as_ptr(), params.raw(), BinaryenTypeNone());
                }
            }
        }
        Ok(())
    }

    /// The module as a WebAssembly binary, without a name section. The module is validated
    /// first: Binaryen's writer expects valid IR.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when the module doesn't validate.
    ///
    /// # Examples
    ///
    /// ```
    /// let wasm = binaryen_next::with_module(|module| module.to_binary())?;
    /// assert_eq!(wasm, b"\0asm\x01\0\0\0");
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn to_binary(&self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let _options = global_options::lock();
        // SAFETY: the module is live, valid, and used on this thread; the global options are
        // set and read under their lock; with no source map URL, Binaryen returns the binary in
        // a buffer it allocated with `malloc` (`binaryBytes` long) and no source map; the bytes
        // are copied before the buffer is freed, once.
        unsafe {
            BinaryenSetDebugInfo(false);
            let written = BinaryenModuleAllocateAndWrite(self.raw, ptr::null());
            let binary = if written.binary.is_null() {
                Vec::new()
            } else {
                slice::from_raw_parts(written.binary.cast::<u8>(), written.binaryBytes).to_vec()
            };
            free(written.binary);
            free(written.sourceMap.cast());
            Ok(binary)
        }
    }

    /// The module as a WebAssembly binary, without a name section, with its source map: the
    /// JSON of a source map (version 3) whose `mappings` give, for the byte offsets of the code
    /// of each located expression ([`locate`](Module::locate)), its [`Location`] (the files are
    /// the names [`add_source_file`](Module::add_source_file) added). The module is validated
    /// first.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] when the module doesn't validate.
    ///
    /// # Examples
    ///
    /// ```
    /// use binaryen_next::{Location, Name, Type};
    ///
    /// let (wasm, source_map) = binaryen_next::with_module(|module| {
    ///     let file = module.add_source_file(&Name::new("main")?)?;
    ///     let body = module.binary(binaryen_next::BinaryOperation::I64Add, module.i64(1), module.i64(2));
    ///     let body = module.locate(body, Location { file, line: 3, column: 4 })?;
    ///     module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
    ///     module.to_binary_with_source_map()
    /// })?;
    /// assert_eq!(wasm[..4], *b"\0asm");
    /// assert!(source_map.contains("\"sources\":[\"main\"]"));
    /// # Ok::<(), binaryen_next::Error>(())
    /// ```
    pub fn to_binary_with_source_map(&self) -> Result<(Vec<u8>, String), Error> {
        self.validate()?;
        let _options = global_options::lock();
        // An empty URL: the binary names no source map file, and Binaryen writes the map.
        let url = c"";
        // SAFETY: the module is live, valid, and used on this thread; the global options are
        // set and read under their lock; with a source map URL, Binaryen returns the binary in
        // a buffer it allocated with `malloc` (`binaryBytes` long) and the source map as a
        // NUL-terminated string it allocated with `malloc`; both are copied before they are
        // freed, once each.
        unsafe {
            BinaryenSetDebugInfo(false);
            let written = BinaryenModuleAllocateAndWrite(self.raw, url.as_ptr());
            let binary = if written.binary.is_null() {
                Vec::new()
            } else {
                slice::from_raw_parts(written.binary.cast::<u8>(), written.binaryBytes).to_vec()
            };
            let source_map = if written.sourceMap.is_null() {
                String::new()
            } else {
                // All of its text is ASCII but the files' names, which are UTF-8.
                CStr::from_ptr(written.sourceMap)
                    .to_string_lossy()
                    .into_owned()
            };
            free(written.binary);
            free(written.sourceMap.cast());
            Ok((binary, source_map))
        }
    }

    /// The module's raw handle, for the builders.
    pub(crate) fn raw(&self) -> BinaryenModuleRef {
        self.raw
    }

    /// Wraps an expression this module's builder made.
    pub(crate) fn expression(
        &self,
        raw: binaryen_sys_next::BinaryenExpressionRef,
    ) -> Expression<'id> {
        Expression::new(raw, self.brand)
    }

    /// The brand of the module, for the handles made from it.
    pub(crate) fn brand(&self) -> Brand<'id> {
        self.brand
    }

    /// Records a passive data segment just added, for [`optimize`](Module::optimize) to keep.
    pub(crate) fn record_data(&mut self, name: Name, bytes: Vec<u8>) {
        self.data.push((name, bytes));
    }

    /// Records a tag just added, for [`optimize`](Module::optimize) to keep.
    pub(crate) fn record_tag(&mut self, name: Name, params: Type) {
        self.tags.push((name, params));
    }

    /// Refuses a function name the module already has: Binaryen ends the process on a
    /// duplicate.
    fn check_new_function(&self, name: &Name) -> Result<(), Error> {
        // SAFETY: the module is live and used on this thread; `name` is a NUL-terminated string
        // live for the call; the lookup returns null when there is no such function.
        if unsafe { BinaryenGetFunction(self.raw, name.as_ptr()) }.is_null() {
            Ok(())
        } else {
            Err(Error::DuplicateFunction(name.to_text()))
        }
    }
}

impl Drop for Module<'_> {
    fn drop(&mut self) {
        // SAFETY: the module is live, and disposed of only here, once; no expression of it
        // outlives it (their brand ties them to the closure of `with_module`).
        unsafe { BinaryenModuleDispose(self.raw) }
    }
}
