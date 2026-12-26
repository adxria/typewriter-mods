//! The parts of REFramework's plugin interface that the mods need.
//!
//! The tables follow `include/reframework/API.h` of REFramework, version 1.17.
//! Entries that are not used are only there to keep the others in place.
//!
//! Objects belong to the game. They may only be used inside a callback of
//! REFramework, and [`Kept`] is needed to use one again in a later callback.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_void},
    mem::size_of,
    ptr, slice,
    sync::OnceLock,
};

use crate::Result;

type Handle = *mut c_void;
type Unused<const N: usize> = [usize; N];

#[repr(C)]
pub struct Version {
    major: c_int,
    minor: c_int,
    patch: c_int,
    game: *const c_char,
}

impl Version {
    /// What a mod for `game` needs. REFramework does not load it otherwise.
    pub const fn required(game: &'static CStr) -> Self {
        Self {
            major: 1,
            minor: 17,
            patch: 0,
            game: game.as_ptr(),
        }
    }
}

#[repr(C)]
pub struct Param {
    _module: usize,
    _version: usize,
    functions: *const Functions,
    _renderer: usize,
    sdk: *const Sdk,
}

pub type EntryCallback = extern "C" fn();
/// Window, message and its two parameters. The game sees the message only if
/// this returns true.
pub type MessageCallback = extern "C" fn(*mut c_void, c_uint, usize, isize) -> bool;
type LogFunction = unsafe extern "C" fn(*const c_char, ...);

#[repr(C)]
struct Functions {
    _lua_and_present: Unused<3>,
    on_pre_application_entry: extern "C" fn(*const c_char, EntryCallback) -> bool,
    _until_message: Unused<4>,
    on_message: extern "C" fn(MessageCallback) -> bool,
    log_error: LogFunction,
    _log_warn: usize,
    log_info: LogFunction,
}

#[repr(C)]
struct Sdk {
    functions: *const SdkFunctions,
    tdb: *const TdbFunctions,
    types: *const TypeFunctions,
    methods: *const MethodFunctions,
    fields: *const FieldFunctions,
    _properties: usize,
    objects: *const ObjectFunctions,
}

/// What a hook returns so that the game continues as usual.
pub const CALL_ORIGINAL: c_int = 0;

type PreHook = extern "C" fn(c_int, *const usize, *const Handle, u64) -> c_int;
type PostHook = extern "C" fn(*mut usize, Handle, u64);

#[repr(C)]
struct SdkFunctions {
    get_tdb: extern "C" fn() -> Handle,
    _until_typeof: Unused<2>,
    typeof_: extern "C" fn(*const c_char) -> Handle,
    get_managed_singleton: extern "C" fn(*const c_char) -> Handle,
    get_native_singleton: extern "C" fn(*const c_char) -> Handle,
    _until_hooks: Unused<4>,
    add_hook: extern "C" fn(Handle, Option<PreHook>, Option<PostHook>, bool) -> c_uint,
}

#[repr(C)]
struct TdbFunctions {
    _until_find_type: Unused<9>,
    find_type: extern "C" fn(Handle, *const c_char) -> Handle,
}

#[repr(C)]
struct TypeFunctions {
    _until_is_derived: Unused<13>,
    is_derived_from: extern "C" fn(Handle, *const c_char) -> bool,
    _until_find: Unused<6>,
    find_method: extern "C" fn(Handle, *const c_char) -> Handle,
    find_field: extern "C" fn(Handle, *const c_char) -> Handle,
}

#[repr(C)]
struct MethodFunctions {
    invoke: extern "C" fn(Handle, Handle, *const usize, c_uint, *mut Value, c_uint) -> c_int,
}

#[repr(C)]
struct FieldFunctions {
    _until_data: Unused<9>,
    get_data: extern "C" fn(Handle, Handle, bool) -> *const c_void,
}

#[repr(C)]
struct ObjectFunctions {
    add_reference: extern "C" fn(Handle),
    release: extern "C" fn(Handle),
    get_type: extern "C" fn(Handle) -> Handle,
    is_object: extern "C" fn(Handle) -> bool,
}

struct Api {
    functions: &'static Functions,
    sdk: &'static SdkFunctions,
    tdb: &'static TdbFunctions,
    types: &'static TypeFunctions,
    methods: &'static MethodFunctions,
    fields: &'static FieldFunctions,
    objects: &'static ObjectFunctions,
}

static API: OnceLock<Api> = OnceLock::new();

/// Must be called first.
///
/// # Safety
///
/// `param` must come from REFramework, which has checked [`Version::required`].
pub unsafe fn initialize(param: *const Param) {
    unsafe {
        let sdk = &*(*param).sdk;
        let _ = API.set(Api {
            functions: &*(*param).functions,
            sdk: &*sdk.functions,
            tdb: &*sdk.tdb,
            types: &*sdk.types,
            methods: &*sdk.methods,
            fields: &*sdk.fields,
            objects: &*sdk.objects,
        });
    }
}

fn api() -> Result<&'static Api> {
    API.get().ok_or_else(|| "not initialized".to_owned())
}

fn c_string(text: &str) -> Result<CString> {
    CString::new(text).map_err(|error| error.to_string())
}

pub fn log_info(message: &str) {
    log(|functions| functions.log_info, message);
}

pub fn log_error(message: &str) {
    log(|functions| functions.log_error, message);
}

fn log(function: impl Fn(&Functions) -> LogFunction, message: &str) {
    if let (Ok(api), Ok(message)) = (api(), c_string(&format!("[typewriter] {message}"))) {
        unsafe { function(api.functions)(c"%s".as_ptr(), message.as_ptr()) };
    }
}

/// Calls `callback` on the game's thread before every step named `entry`.
pub fn on_application_entry(entry: &CStr, callback: EntryCallback) -> Result<()> {
    let added = (api()?.functions.on_pre_application_entry)(entry.as_ptr(), callback);
    added
        .then_some(())
        .ok_or_else(|| format!("no callback for {entry:?}"))
}

/// Calls `callback` for every message to the game window.
pub fn on_message(callback: MessageCallback) -> Result<()> {
    let added = (api()?.functions.on_message)(callback);
    added
        .then_some(())
        .ok_or_else(|| "no callback for messages".to_owned())
}

/// The `System.Type` with this name, which some methods want as an argument.
pub fn type_of(name: &str) -> Result<Object> {
    Object::new((api()?.sdk.typeof_)(c_string(name)?.as_ptr()))
        .ok_or_else(|| format!("there is no type {name}"))
}

/// The only object of a type that the game manages.
pub fn managed_singleton(name: &str) -> Result<Option<Object>> {
    Ok(Object::new((api()?.sdk.get_managed_singleton)(
        c_string(name)?.as_ptr(),
    )))
}

/// Calls a method of an engine object that has no type of its own.
pub fn call_native_singleton(type_name: &str, method: &str) -> Result<Value> {
    let singleton = (api()?.sdk.get_native_singleton)(c_string(type_name)?.as_ptr());
    if singleton.is_null() {
        return Err(format!("there is no {type_name}"));
    }
    Method::find(type_name, method)?.invoke(singleton, &[])
}

/// A method of a type. It stays valid until the game exits.
#[derive(Clone, Copy)]
pub struct Method(Handle);

// Methods are descriptions that the engine never changes.
unsafe impl Send for Method {}
unsafe impl Sync for Method {}

impl Method {
    /// `method` needs its parameter types, such as `get(System.Guid)`, only if
    /// several methods have the same name.
    pub fn find(type_name: &str, method: &str) -> Result<Self> {
        let api = api()?;
        let tdb = (api.sdk.get_tdb)();
        let owner = (api.tdb.find_type)(tdb, c_string(type_name)?.as_ptr());
        if owner.is_null() {
            return Err(format!("there is no type {type_name}"));
        }
        Self::of(owner, method).map_err(|error| format!("{type_name}: {error}"))
    }

    fn of(owner: Handle, method: &str) -> Result<Self> {
        let found = (api()?.types.find_method)(owner, c_string(method)?.as_ptr());
        if found.is_null() {
            return Err(format!("there is no method {method}"));
        }
        Ok(Self(found))
    }

    pub fn call(self, this: Object, arguments: &[Argument]) -> Result<Value> {
        self.invoke(this.0, arguments)
    }

    pub fn call_static(self, arguments: &[Argument]) -> Result<Value> {
        self.invoke(ptr::null_mut(), arguments)
    }

    fn invoke(self, this: Handle, arguments: &[Argument]) -> Result<Value> {
        let mut value = Value::default();
        let slots: Vec<usize> = arguments.iter().map(Argument::slot).collect();
        let result = (api()?.methods.invoke)(
            self.0,
            this,
            slots.as_ptr(),
            size_of::<usize>() as c_uint * slots.len() as c_uint,
            &mut value,
            size_of::<Value>() as c_uint,
        );
        if result != 0 {
            return Err(format!("a method of the game failed with {result}"));
        }
        Ok(value)
    }

    /// Calls `before` and `after` around every call of this method. They cannot
    /// be removed.
    pub fn hook(self, before: Option<PreHook>, after: Option<PostHook>) -> Result<()> {
        (api()?.sdk.add_hook)(self.0, before, after, false);
        Ok(())
    }
}

/// An argument of a hooked method: 1 is the object whose method was called, 2 the
/// first parameter. The game can use the same code for unrelated methods, so
/// objects of other types are left out.
///
/// # Safety
///
/// `arguments` must come from a hook of a method that has this argument.
pub unsafe fn hooked_object(
    arguments: *const usize,
    index: usize,
    type_name: &str,
) -> Result<Option<Object>> {
    let object = unsafe { *arguments.add(index) } as Handle;
    let expected = (api()?.objects.is_object)(object) && Object(object).is_a(type_name)?;
    Ok(expected.then_some(Object(object)))
}

/// Like [`hooked_object`], for the name of a message.
///
/// # Safety
///
/// The argument must really be a `System.Guid`. Check an object among the other
/// arguments first.
pub unsafe fn hooked_guid(arguments: *const usize, index: usize) -> Guid {
    unsafe { (*arguments.add(index) as *const Guid).read_unaligned() }
}

/// An object that the game cannot delete until this is dropped, which must
/// happen inside a callback of REFramework.
pub struct Kept(Object);

// The engine counts references safely on all of its threads.
unsafe impl Send for Kept {}

impl Kept {
    pub fn new(object: Object) -> Result<Self> {
        (api()?.objects.add_reference)(object.0);
        Ok(Self(object))
    }

    pub fn object(&self) -> Object {
        self.0
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if let Ok(api) = api() {
            (api.objects.release)(self.0.0);
        }
    }
}

pub enum Argument<'a> {
    Object(Object),
    Guid(&'a Guid),
    Int(i32),
}

impl Argument<'_> {
    fn slot(&self) -> usize {
        match self {
            Self::Object(object) => object.0 as usize,
            Self::Guid(guid) => ptr::from_ref(*guid) as usize,
            Self::Int(number) => *number as u32 as usize,
        }
    }
}

/// The name of a message.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Guid([u64; 2]);

impl Guid {
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// What a method returned.
#[repr(C)]
#[derive(Default)]
pub struct Value {
    data: [u64; 16],
    exception: bool,
}

impl Value {
    pub fn object(&self) -> Option<Object> {
        Object::new(self.data[0] as Handle)
    }

    pub fn string(&self) -> Option<String> {
        self.object().map(Object::to_text)
    }

    pub fn int(&self) -> i32 {
        self.data[0] as i32
    }

    pub fn bool(&self) -> bool {
        self.data[0] as u8 != 0
    }

    /// The width in a `via.Size`.
    pub fn width(&self) -> f32 {
        f32::from_bits(self.data[0] as u32)
    }

    pub fn guid(&self) -> Guid {
        Guid([self.data[0], self.data[1]])
    }
}

/// An object of the game.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Object(Handle);

impl Object {
    fn new(object: Handle) -> Option<Self> {
        (!object.is_null()).then_some(Self(object))
    }

    fn type_handle(self) -> Result<Handle> {
        let owner = (api()?.objects.get_type)(self.0);
        if owner.is_null() {
            return Err("an object has no type".to_owned());
        }
        Ok(owner)
    }

    pub fn is_a(self, type_name: &str) -> Result<bool> {
        let name = c_string(type_name)?;
        Ok((api()?.types.is_derived_from)(
            self.type_handle()?,
            name.as_ptr(),
        ))
    }

    pub fn call(self, method: &str, arguments: &[Argument]) -> Result<Value> {
        Method::of(self.type_handle()?, method)?
            .call(self, arguments)
            .map_err(|error| format!("{method}: {error}"))
    }

    /// Calls a method without arguments that returns an object.
    pub fn get(self, method: &str) -> Result<Option<Self>> {
        Ok(self.call(method, &[])?.object())
    }

    /// Reads a field that contains an object.
    pub fn field(self, name: &str) -> Result<Option<Self>> {
        let data = self.field_data(name)?.cast::<Handle>();
        Ok(Self::new(unsafe { data.read_unaligned() }))
    }

    /// Reads a field that contains the name of a message.
    pub fn guid_field(self, name: &str) -> Result<Guid> {
        let data = self.field_data(name)?.cast::<Guid>();
        Ok(unsafe { data.read_unaligned() })
    }

    fn field_data(self, name: &str) -> Result<*const c_void> {
        let api = api()?;
        let field = (api.types.find_field)(self.type_handle()?, c_string(name)?.as_ptr());
        if field.is_null() {
            return Err(format!("there is no field {name}"));
        }
        let data = (api.fields.get_data)(field, self.0, false);
        if data.is_null() {
            return Err(format!("the field {name} has no data"));
        }
        Ok(data)
    }

    /// The items of a `System.Array`.
    pub fn items(self) -> Result<Vec<Self>> {
        let length = self.call("GetLength", &[Argument::Int(0)])?.int();
        let mut items = Vec::new();
        for index in 0..length {
            let item = self.call("GetValue(System.Int32)", &[Argument::Int(index)])?;
            items.extend(item.object());
        }
        Ok(items)
    }

    /// The text of a `System.String`: a length and UTF-16 after the object's
    /// header.
    pub fn to_text(self) -> String {
        const LENGTH: usize = 0x10;
        const CHARACTERS: usize = 0x14;
        unsafe {
            let length = self.0.byte_add(LENGTH).cast::<i32>().read();
            let characters = self.0.byte_add(CHARACTERS).cast::<u16>();
            let length = usize::try_from(length).unwrap_or(0);
            String::from_utf16_lossy(slice::from_raw_parts(characters, length))
        }
    }
}
