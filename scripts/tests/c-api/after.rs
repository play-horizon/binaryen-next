/* A bindings file, in the form binaryen-sys-next's have: the version after. */
pub type Handle = usize;
pub type OtherHandle = usize;
pub type Index = u64;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct Opaque {
    _unused: [u8; 0],
}
pub type OpaqueRef = *mut Opaque;
#[repr(C)]
pub struct Pair {
    pub first: *mut ::core::ffi::c_void,
    #[doc = " A field's documentation."]
    pub second: u32,
}
#[repr(C)]
pub struct UnusedPair {
    pub first: u32,
}
#[repr(C)]
pub union Value {
    pub integer: i32,
    pub number: f64,
}
pub const LIMIT: u32 = 5;
unsafe extern "C-unwind" {
    pub fn Added(module: OpaqueRef);
    pub fn AliasOfParameterChanged(count: Index);
    pub fn ParameterChanged(module: OpaqueRef, type_: OtherHandle) -> Handle;
    pub fn ParametersSwapped(module: OpaqueRef, right: Handle, left: Handle);
    #[doc = " Its line breaks and its documentation changed."]
    pub fn Reformatted(
        module: OpaqueRef,
        type_: Handle,
        name: *const ::core::ffi::c_char,
    ) -> Handle;
    pub fn Same(module: OpaqueRef) -> Pair;
    pub fn TakesUnion(value: Value);
    pub fn UnusedChanged(module: OpaqueRef, count: Index);
}
