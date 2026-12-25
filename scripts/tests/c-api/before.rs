/* A bindings file, in the form binaryen-sys-next's have: the version before. */
pub type Handle = usize;
pub type OtherHandle = usize;
pub type Index = u32;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct Opaque {
    _unused: [u8; 0],
}
pub type OpaqueRef = *mut Opaque;
#[repr(C)]
pub struct Pair {
    pub first: *mut ::core::ffi::c_void,
    pub second: usize,
}
#[repr(C)]
pub struct UnusedPair {
    pub first: usize,
}
#[repr(C)]
pub union Value {
    pub integer: i32,
    pub number: i64,
}
pub const LIMIT: u32 = 4;
unsafe extern "C-unwind" {
    pub fn AliasOfParameterChanged(count: Index);
    pub fn ParameterChanged(module: OpaqueRef, type_: Handle) -> Handle;
    pub fn ParametersSwapped(module: OpaqueRef, left: Handle, right: Handle);
    pub fn Reformatted(module: OpaqueRef, type_: Handle, name: *const ::core::ffi::c_char)
    -> Handle;
    pub fn Removed(module: OpaqueRef);
    pub fn Same(module: OpaqueRef) -> Pair;
    pub fn TakesUnion(value: Value);
    pub fn UnusedChanged(module: OpaqueRef);
}
