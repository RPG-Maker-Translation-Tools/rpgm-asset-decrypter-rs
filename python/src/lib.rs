//! `CPython` bindings. Generic buffers use memoryview operations available in the 3.10 stable ABI.
//!
//! ```python
//! import rpgmasd
//! kind = rpgmasd.FileType.from_extension(".rpgmvp")
//! rpgmasd.validate_content(data, kind)
//! png = rpgmasd.decrypt(data, kind)
//! ```

use pyo3::{
    exceptions::{PyBufferError, PyException},
    prelude::*,
    types::{PyBytes, PyModule, PySlice},
};
use rpgm_asset_decrypter_lib as core;

pyo3::create_exception!(rpgmasd, RpgmasdError, PyException);
macro_rules! errors {
    ($($variant:ident => $class:ident),+ $(,)?) => {
        $(pyo3::create_exception!(rpgmasd, $class, RpgmasdError);)+
        fn error(error: core::Error) -> PyErr {
            let message = error.to_string();
            match error {
                $(core::Error::$variant => $class::new_err(message),)+
                _ => RpgmasdError::new_err(message),
            }
        }
        fn register_errors(module: &Bound<'_, PyModule>) -> PyResult<()> {
            module.add("RpgmasdError", module.py().get_type::<RpgmasdError>())?;
            module.py().get_type::<RpgmasdError>().setattr("code", "Unknown")?;
            $(let class = module.py().get_type::<$class>();
              class.setattr("code", stringify!($variant))?;
              module.add(stringify!($class), class)?;)+
            Ok(())
        }
    };
}
errors! {
    KeyNotSet => KeyNotSetError, InvalidKeyLength => InvalidKeyLengthError,
    InvalidKey => InvalidKeyError, InvalidHeader => InvalidHeaderError,
    UnexpectedEOF => UnexpectedEOFError, InvalidContent => InvalidContentError,
    UnsupportedExtension => UnsupportedExtensionError,
}

#[pyclass(eq, hash, frozen, from_py_object, module = "rpgmasd")]
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum FileType {
    Png,
    Ogg,
    M4a,
}

impl FileType {
    const fn inner(self) -> core::FileType {
        match self {
            Self::Png => core::FileType::Png,
            Self::Ogg => core::FileType::Ogg,
            Self::M4a => core::FileType::M4a,
        }
    }
}

#[pymethods]
impl FileType {
    #[staticmethod]
    fn from_extension(extension: &str) -> PyResult<Self> {
        match extension.parse().map_err(error)? {
            core::FileType::Png => Ok(Self::Png),
            core::FileType::Ogg => Ok(Self::Ogg),
            core::FileType::M4a => Ok(Self::M4a),
            _ => Err(RpgmasdError::new_err("Unsupported file type")),
        }
    }
    const fn is_png(&self) -> bool {
        self.inner().is_png()
    }
    const fn is_ogg(&self) -> bool {
        self.inner().is_ogg()
    }
    const fn is_m4a(&self) -> bool {
        self.inner().is_m4a()
    }
    const fn decrypted_extension(&self) -> &'static str {
        self.inner().decrypted_extension()
    }
    const fn encrypted_extension(&self, mz: bool) -> &'static str {
        self.inner().encrypted_extension(mz)
    }
    fn check_plain(&self, plain: &Bound<'_, PyAny>) -> PyResult<()> {
        let view = view(plain, false)?;
        self.inner().check_plain(prefix(&view, 16)?.as_bytes()).map_err(error)
    }
    const fn __str__(&self) -> &'static str {
        self.decrypted_extension()
    }
}

fn view<'py>(data: &Bound<'py, PyAny>, writable: bool) -> PyResult<Bound<'py, PyAny>> {
    let view = PyModule::import(data.py(), "builtins")?
        .getattr("memoryview")?
        .call1((data,))?;
    if !view.getattr("c_contiguous")?.extract::<bool>()? {
        return Err(PyBufferError::new_err("Buffer must be C-contiguous"));
    }
    if writable && view.getattr("readonly")?.extract::<bool>()? {
        return Err(PyBufferError::new_err("Buffer must be writable"));
    }
    view.call_method1("cast", ("B",))
}

fn snapshot<'py>(data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>> {
    if let Ok(bytes) = data.cast::<PyBytes>() {
        return Ok(bytes.clone());
    }
    view(data, false)?
        .call_method0("tobytes")?
        .cast_into()
        .map_err(Into::into)
}

fn prefix<'py>(view: &Bound<'py, PyAny>, length: isize) -> PyResult<Bound<'py, PyBytes>> {
    view.get_item(PySlice::new(view.py(), 0, length, 1))?
        .call_method0("tobytes")?
        .cast_into()
        .map_err(Into::into)
}

// Two complete maximal Ogg pages fit in this prefix; PNG and M4A need less.
const KEY_PREFIX_LENGTH: isize = 131_072;

fn derive(inner: &mut core::Decrypter, data: &Bound<'_, PyAny>, file_type: FileType) -> PyResult<String> {
    let view = view(data, false)?;
    let length = match file_type {
        FileType::Png => 32,
        FileType::Ogg => KEY_PREFIX_LENGTH,
        FileType::M4a => 288,
    };
    let bytes = prefix(&view, length)?;
    inner
        .set_key_from_content(bytes.as_bytes(), file_type.inner())
        .map(str::to_owned)
        .map_err(error)
}

fn copy_output<'py>(inner: &core::Decrypter, data: &Bound<'py, PyAny>, decrypt: bool) -> PyResult<Bound<'py, PyBytes>> {
    if inner.key().is_none() {
        return Err(error(core::Error::KeyNotSet));
    }
    let input = snapshot(data)?;
    let bytes = input.as_bytes();
    if decrypt {
        let mut head = [0; 32];
        let length = bytes.len().min(head.len());
        head[..length].copy_from_slice(&bytes[..length]);
        let plain = inner.decrypt_in_place(&mut head[..length]).map_err(error)?;
        PyBytes::new_with(data.py(), bytes.len() - core::HEADER_LENGTH, |out| {
            out.copy_from_slice(&bytes[core::HEADER_LENGTH..]);
            out[..plain.len()].copy_from_slice(plain);
            Ok(())
        })
    } else {
        let length = bytes
            .len()
            .checked_add(core::HEADER_LENGTH)
            .filter(|&length| isize::try_from(length).is_ok())
            .ok_or_else(|| pyo3::exceptions::PyOverflowError::new_err("Asset is too large"))?;
        PyBytes::new_with(data.py(), length, |out| {
            out[..core::HEADER_LENGTH].copy_from_slice(core::RPGM_HEADER);
            out[core::HEADER_LENGTH..].copy_from_slice(bytes);
            inner.encrypt_in_place(&mut out[core::HEADER_LENGTH..]).map_err(error)
        })
    }
}

fn mutate<'py>(inner: &core::Decrypter, data: &Bound<'py, PyAny>, decrypt: bool) -> PyResult<Bound<'py, PyAny>> {
    let view = view(data, true)?;
    let start = if decrypt { 16 } else { 0 };
    // Allocate the result view before changing the exporter.
    let result = view.get_item(PySlice::new(data.py(), start, isize::MAX, 1))?;
    let bytes = prefix(&view, if decrypt { 32 } else { 16 })?;
    let mut head = [0; 32];
    let length = bytes.as_bytes().len();
    head[..length].copy_from_slice(bytes.as_bytes());
    let changed = if decrypt {
        inner.decrypt_in_place(&mut head[..length]).map_err(error)?
    } else {
        inner.encrypt_in_place(&mut head[..length]).map_err(error)?;
        &head[..length]
    };
    let changed = PyBytes::new(data.py(), changed);
    result.set_item(
        PySlice::new(
            data.py(),
            0,
            isize::try_from(changed.as_bytes().len()).expect("at most 16 bytes"),
            1,
        ),
        changed,
    )?;
    Ok(result)
}

#[pyclass(module = "rpgmasd")]
#[derive(Clone, Copy, Default)]
pub struct Decrypter {
    inner: core::Decrypter,
}

#[pymethods]
impl Decrypter {
    #[new]
    fn new() -> Self {
        Self::default()
    }
    #[getter]
    const fn key(&self) -> Option<&str> {
        self.inner.key()
    }
    fn set_key_from_str(&mut self, key: &str) -> PyResult<()> {
        self.inner.set_key_from_str(key).map_err(error)
    }
    fn set_key_from_content(&mut self, file_content: &Bound<'_, PyAny>, file_type: FileType) -> PyResult<String> {
        derive(&mut self.inner, file_content, file_type)
    }
    fn encrypt<'py>(&self, file_content: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>> {
        copy_output(&self.inner, file_content, false)
    }
    fn decrypt<'py>(&self, file_content: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>> {
        copy_output(&self.inner, file_content, true)
    }
    fn encrypt_in_place(&self, file_content: &Bound<'_, PyAny>) -> PyResult<()> {
        mutate(&self.inner, file_content, false).map(|_| ())
    }
    fn decrypt_in_place<'py>(&self, file_content: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        mutate(&self.inner, file_content, true)
    }
    fn xor_header(&self, buffer: &Bound<'_, PyAny>) -> PyResult<()> {
        self.encrypt_in_place(buffer)
    }
    const fn __copy__(&self) -> Self {
        *self
    }
    const fn __deepcopy__(&self, _memo: &Bound<'_, PyAny>) -> Self {
        *self
    }
}

#[pyfunction]
fn encrypt<'py>(file_content: &Bound<'py, PyAny>, key: &str) -> PyResult<Bound<'py, PyBytes>> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(key)?;
    decrypter.encrypt(file_content)
}
#[pyfunction]
fn decrypt<'py>(file_content: &Bound<'py, PyAny>, file_type: FileType) -> PyResult<Bound<'py, PyBytes>> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_content(file_content, file_type)?;
    decrypter.decrypt(file_content)
}
#[pyfunction]
fn encrypt_in_place(file_content: &Bound<'_, PyAny>, key: &str) -> PyResult<()> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(key)?;
    decrypter.encrypt_in_place(file_content)
}
#[pyfunction]
fn decrypt_in_place<'py>(file_content: &Bound<'py, PyAny>, file_type: FileType) -> PyResult<Bound<'py, PyAny>> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_content(file_content, file_type)?;
    decrypter.decrypt_in_place(file_content)
}
#[pyfunction]
fn validate_content(file_content: &Bound<'_, PyAny>, file_type: FileType) -> PyResult<()> {
    let (bytes, total_len) = if let Ok(bytes) = file_content.cast::<PyBytes>() {
        (bytes.clone(), bytes.as_bytes().len() as u64)
    } else {
        let view = view(file_content, false)?;
        let total_len = view.len()? as u64;
        let length = match file_type {
            FileType::Png => 45,
            FileType::Ogg => KEY_PREFIX_LENGTH,
            FileType::M4a => 288,
        };
        (prefix(&view, length)?, total_len)
    };
    core::validate_content_prefix(bytes.as_bytes(), total_len, file_type.inner()).map_err(error)
}

#[pymodule(gil_used = true)]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<FileType>()?;
    module.add_class::<Decrypter>()?;
    register_errors(module)?;
    module.add_function(wrap_pyfunction!(encrypt, module)?)?;
    module.add_function(wrap_pyfunction!(decrypt, module)?)?;
    module.add_function(wrap_pyfunction!(encrypt_in_place, module)?)?;
    module.add_function(wrap_pyfunction!(decrypt_in_place, module)?)?;
    module.add_function(wrap_pyfunction!(validate_content, module)?)?;
    macro_rules! constants { ($($name:ident),+ $(,)?) => { $(module.add(stringify!($name), core::$name)?;)+ }; }
    constants!(
        HEADER_LENGTH,
        KEY_LENGTH,
        KEY_STR_LENGTH,
        DEFAULT_KEY,
        MV_PNG_EXT,
        MZ_PNG_EXT,
        MV_OGG_EXT,
        MZ_OGG_EXT,
        MV_M4A_EXT,
        MZ_M4A_EXT,
        PNG_EXT,
        OGG_EXT,
        M4A_EXT
    );
    module.add("RPGM_HEADER", PyBytes::new(module.py(), core::RPGM_HEADER))?;
    module.add(
        "ENCRYPTED_ASSET_EXTS",
        pyo3::types::PyTuple::new(module.py(), core::ENCRYPTED_ASSET_EXTS)?,
    )?;
    module.add(
        "DECRYPTED_ASSET_EXTS",
        pyo3::types::PyTuple::new(module.py(), core::DECRYPTED_ASSET_EXTS)?,
    )?;
    Ok(())
}
