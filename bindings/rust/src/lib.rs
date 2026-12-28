pub use kvspace;
use kvspace::{Anchor, Array, KVSpace, HEAD_LENGTH};
use std::ffi::{c_char, c_int, CStr, CString};

pub const LANGTYPE: u8 = 1;

#[link(name = "kvlang_xvalue")]
extern "C" {
    fn kvlangXvalueEncodeAttributes(
        langtype: *const c_char,
        output: *mut u8,
        capacity: usize,
    ) -> c_int;
    fn kvlangXvalueTextToBytes(
        langtype: *const u8,
        name_length: usize,
        text: *const u8,
        text_length: usize,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        failure: *mut c_int,
    ) -> bool;
    fn kvlangXvalueTextFromBytes(
        langtype: *const u8,
        name_length: usize,
        body: *const u8,
        body_length: usize,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        failure: *mut c_int,
    ) -> bool;
    fn kvlangXvalueTextFailureText(failure: c_int) -> *const c_char;
}

fn attributes(langtype: &str) -> Result<Vec<u8>, String> {
    let name = CString::new(langtype).map_err(|_| "langtype contains NUL")?;
    let encode =
        |output, capacity| unsafe { kvlangXvalueEncodeAttributes(name.as_ptr(), output, capacity) };
    let length = encode(std::ptr::null_mut(), 0);
    if length < 0 {
        return Err("langtype must be nonempty and fit in the attribute area".into());
    }
    let mut output = vec![0; length as usize];
    if encode(output.as_mut_ptr(), output.len()) != length {
        return Err("cannot encode langtype".into());
    }
    Ok(output)
}

type Conversion = unsafe extern "C" fn(
    *const u8,
    usize,
    *const u8,
    usize,
    *mut u8,
    usize,
    *mut usize,
    *mut c_int,
) -> bool;

fn convert(
    function: Conversion,
    langtype: &str,
    data: &[u8],
    terminator: usize,
) -> Result<Vec<u8>, String> {
    let run = |output, capacity| {
        let mut length = 0;
        let mut failure = 0;
        let success = unsafe {
            function(
                langtype.as_ptr(),
                langtype.len(),
                data.as_ptr(),
                data.len(),
                output,
                capacity,
                &mut length,
                &mut failure,
            )
        };
        if !success {
            let message = unsafe { CStr::from_ptr(kvlangXvalueTextFailureText(failure)) };
            return Err(message.to_string_lossy().into_owned());
        }
        Ok(length)
    };
    let capacity = run(std::ptr::null_mut(), 0)? + terminator;
    let mut output = vec![0; capacity];
    let length = run(output.as_mut_ptr(), capacity)?;
    output.truncate(length);
    Ok(output)
}

pub fn encode_text(langtype: &str, text: &str) -> Result<Vec<u8>, String> {
    convert(kvlangXvalueTextToBytes, langtype, text.as_bytes(), 0)
}

pub fn decode_text(langtype: &str, body: &[u8]) -> Result<String, String> {
    let bytes = convert(kvlangXvalueTextFromBytes, langtype, body, 1)?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

pub trait Encode {
    const LANGTYPE: &'static str;
    type Body: AsRef<[u8]>;
    fn encode(self) -> Self::Body;
}

pub trait Decode: Encode + Sized {
    fn decode(body: &[u8]) -> Result<Self, String>;
}

macro_rules! numbers {
    ($($number:ty => $name:literal),+ $(,)?) => {
        $(
            impl Encode for $number {
                const LANGTYPE: &'static str = $name;
                type Body = [u8; std::mem::size_of::<Self>()];
                fn encode(self) -> Self::Body {
                    self.to_le_bytes()
                }
            }
            impl Decode for $number {
                fn decode(body: &[u8]) -> Result<Self, String> {
                    let bytes = body.try_into().map_err(|_| concat!("invalid ", $name, " body length"))?;
                    Ok(Self::from_le_bytes(bytes))
                }
            }
        )+
    };
}

numbers! {
    i8 => "int8", i16 => "int16", i32 => "int32", i64 => "int64",
    u8 => "uint8", u16 => "uint16", u32 => "uint32", u64 => "uint64",
    f32 => "float32", f64 => "float64",
}

impl Encode for bool {
    const LANGTYPE: &'static str = "bool";
    type Body = [u8; 1];
    fn encode(self) -> Self::Body {
        [u8::from(self)]
    }
}

impl Decode for bool {
    fn decode(body: &[u8]) -> Result<Self, String> {
        match body {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err("invalid bool body".into()),
        }
    }
}

impl<'a> Encode for &'a str {
    const LANGTYPE: &'static str = "[]char/utf8";
    type Body = &'a [u8];
    fn encode(self) -> Self::Body {
        self.as_bytes()
    }
}

impl Encode for String {
    const LANGTYPE: &'static str = <&str>::LANGTYPE;
    type Body = Vec<u8>;
    fn encode(self) -> Self::Body {
        self.into_bytes()
    }
}

impl Decode for String {
    fn decode(body: &[u8]) -> Result<Self, String> {
        String::from_utf8(body.to_vec()).map_err(|error| error.to_string())
    }
}

#[derive(Debug)]
pub struct Value {
    pub langtype: String,
    record: Vec<u8>,
}

pub fn record_langtype(record: &[u8]) -> Result<&str, String> {
    let name = kvspace::attribute(record, LANGTYPE).ok_or("key has no langtype record")?;
    if name.is_empty() || name.contains(&0) {
        return Err("invalid langtype".into());
    }
    std::str::from_utf8(name).map_err(|error| error.to_string())
}

impl Value {
    fn from_record(record: Vec<u8>) -> Result<Self, String> {
        let langtype = record_langtype(&record)?.to_owned();
        Ok(Self { langtype, record })
    }

    pub fn body(&self) -> &[u8] {
        let length = u64::from_le_bytes(self.record[..8].try_into().unwrap()) as usize;
        &self.record[HEAD_LENGTH..HEAD_LENGTH + length]
    }

    pub fn decode<T: Decode>(&self) -> Result<T, String> {
        if self.langtype != T::LANGTYPE {
            return Err(format!("expected {}, found {}", T::LANGTYPE, self.langtype));
        }
        T::decode(self.body())
    }

    pub fn text(&self) -> Result<String, String> {
        decode_text(&self.langtype, self.body())
    }
}

pub struct Store {
    pub space: KVSpace,
}

fn storage_error(status: i32) -> String {
    format!("KVSpace error {status}")
}

fn typed(record: Result<Option<Vec<u8>>, i32>) -> Result<Option<Value>, String> {
    record
        .map_err(storage_error)?
        .map(Value::from_record)
        .transpose()
}

impl Store {
    pub fn connect(address: &str) -> Result<Self, String> {
        Ok(Self {
            space: KVSpace::connect(address)?,
        })
    }

    pub fn set(&self, key: &str, langtype: &str, body: &[u8]) -> Result<(), String> {
        self.space
            .set(key, body, &attributes(langtype)?, 0)
            .map_err(storage_error)
    }

    pub fn get(&self, key: &str) -> Result<Option<Value>, String> {
        typed(self.space.get(key))
    }

    pub fn set_array(
        &self,
        anchor: &Anchor,
        key: Array<'_>,
        langtype: &str,
        body: &[u8],
    ) -> Result<(), String> {
        self.space
            .set_array(anchor, key, body, &attributes(langtype)?, 0)
            .map_err(storage_error)
    }

    pub fn get_array(&self, anchor: &Anchor, key: Array<'_>) -> Result<Option<Value>, String> {
        typed(self.space.get_array(anchor, key))
    }

    pub fn write<T: Encode>(&self, key: &str, value: T) -> Result<(), String> {
        self.set(key, T::LANGTYPE, value.encode().as_ref())
    }

    pub fn read<T: Decode>(&self, key: &str) -> Result<Option<T>, String> {
        self.get(key)?.map(|value| value.decode()).transpose()
    }

    pub fn write_text(&self, key: &str, langtype: &str, text: &str) -> Result<(), String> {
        self.set(key, langtype, &encode_text(langtype, text)?)
    }

    pub fn read_text(&self, key: &str) -> Result<Option<(String, String)>, String> {
        let Some(value) = self.get(key)? else {
            return Ok(None);
        };
        let text = value.text()?;
        Ok(Some((value.langtype, text)))
    }
}
