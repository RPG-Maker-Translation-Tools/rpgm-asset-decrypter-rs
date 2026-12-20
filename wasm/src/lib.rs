//! Each operation produces a new `Uint8Array`. The error variant is available as `Error.name`.
//!
//! ```js
//! api.validateContent(asset, api.FileType.Png);
//! const png = api.decryptAsset(asset, api.FileType.Png);
//! ```
#![allow(clippy::float_cmp, clippy::needless_pass_by_value)]

use rpgm_asset_decrypter_lib::{
    DEFAULT_KEY, Decrypter as InnerDecrypter, Error as InnerError, FileType as InnerFileType, HEADER_LENGTH,
    RPGM_HEADER, validate_content_prefix,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const ERROR_NAME_TYPE: &str = r#"
/** The `name` of every `Error` thrown by this package. */
export type RpgmasdErrorName =
    | "KeyNotSet"
    | "InvalidKeyLength"
    | "InvalidKey"
    | "InvalidHeader"
    | "UnexpectedEOF"
    | "InvalidContent"
    | "UnsupportedExtension"
    | "InvalidFileType"
    | "Unknown";
"#;

#[wasm_bindgen]
extern "C" {
    /// The global JS `Error`, used to set `name` on thrown errors.
    #[wasm_bindgen(js_name = Error)]
    type JsErrorObject;

    #[wasm_bindgen(constructor, js_class = "Error")]
    fn new(message: &str) -> JsErrorObject;

    #[wasm_bindgen(method, setter = name, js_class = "Error")]
    fn set_name(this: &JsErrorObject, name: &str);

    /// The global JS `Uint8Array`, constructed directly so decrypted/encrypted payloads aren't shifted in wasm memory.
    #[wasm_bindgen(js_name = Uint8Array, typescript_type = "Uint8Array")]
    pub type JsUint8Array;

    #[wasm_bindgen(catch, constructor, js_class = "Uint8Array")]
    fn new_with_length(length: u32) -> Result<JsUint8Array, JsValue>;

    #[wasm_bindgen(catch, method, js_class = "Uint8Array")]
    fn set(this: &JsUint8Array, source: &[u8], offset: u32) -> Result<(), JsValue>;

    /// Copies a JS array on the JS side.
    #[wasm_bindgen(catch, method, js_class = "Uint8Array", js_name = set)]
    fn set_array(this: &JsUint8Array, source: &JsUint8Array, offset: u32) -> Result<(), JsValue>;

    #[wasm_bindgen(catch, method, getter, js_class = "Uint8Array")]
    fn length(this: &JsUint8Array) -> Result<u32, JsValue>;

    // `catch`: a non-`Uint8Array` argument must not unwind past Rust and leave the `Decrypter` borrowed.
    /// Copies `start..end`, clamped to the array's length, into wasm memory.
    #[wasm_bindgen(catch, method, js_class = "Uint8Array", js_name = subarray)]
    fn copy_range_unchecked(this: &JsUint8Array, start: u32, end: u32) -> Result<Vec<u8>, JsValue>;

    #[wasm_bindgen(catch, method, getter, js_class = "Uint8Array", js_name = BYTES_PER_ELEMENT)]
    fn bytes_per_element(this: &JsUint8Array) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, method, js_class = "Uint8Array")]
    fn subarray(this: &JsUint8Array, start: u32) -> Result<JsUint8Array, JsValue>;

    /// Always copies, unlike `slice`, which returns a view for a Node.js `Buffer`.
    #[wasm_bindgen(catch, constructor, js_class = "Uint8Array")]
    fn new_copy(source: &JsUint8Array) -> Result<JsUint8Array, JsValue>;
}

mod file_type {
    use super::wasm_bindgen;

    /// The original, decrypted asset kind.
    #[wasm_bindgen]
    #[derive(Clone, Copy, Eq, PartialEq)]
    pub enum FileType {
        Png,
        Ogg,
        M4a,
    }
}

pub use file_type::FileType;

impl From<InnerFileType> for FileType {
    fn from(file_type: InnerFileType) -> Self {
        match file_type {
            InnerFileType::Png => Self::Png,
            InnerFileType::Ogg => Self::Ogg,
            InnerFileType::M4a => Self::M4a,
            // `FileType` is non-exhaustive; a type this package doesn't know yet would be a bug in the bindings.
            _ => unreachable!("unsupported file type"),
        }
    }
}

const fn error_name(error: &InnerError) -> &'static str {
    match error {
        InnerError::KeyNotSet => "KeyNotSet",
        InnerError::InvalidKeyLength => "InvalidKeyLength",
        InnerError::InvalidKey => "InvalidKey",
        InnerError::InvalidHeader => "InvalidHeader",
        InnerError::UnexpectedEOF => "UnexpectedEOF",
        InnerError::InvalidContent => "InvalidContent",
        InnerError::UnsupportedExtension => "UnsupportedExtension",
        _ => "Unknown",
    }
}

fn named_error(name: &str, message: &str) -> JsValue {
    let object = JsErrorObject::new(message);
    object.set_name(name);
    object.into()
}

// Passed to map_err by value.
fn to_js_error(error: InnerError) -> JsValue {
    named_error(error_name(&error), &error.to_string())
}

// Validated inside Rust so a bad JS value drops any wasm `Vec<u8>` buffer and `WasmRefCell` borrow cleanly.
#[allow(clippy::float_cmp)]
fn parse_file_type(file_type: JsValue) -> Result<InnerFileType, JsValue> {
    if let Some(code) = file_type.as_f64() {
        if code == 0.0 {
            return Ok(InnerFileType::Png);
        }
        if code == 1.0 {
            return Ok(InnerFileType::Ogg);
        }
        if code == 2.0 {
            return Ok(InnerFileType::M4a);
        }
    }
    Err(named_error(
        "InvalidFileType",
        "File type must be `FileType.Png`, `FileType.Ogg`, or `FileType.M4a`.",
    ))
}

// Every `fileContent` is read through here first: wider elements would be silently truncated to bytes.
// Not `instanceof`, which rejects a `Uint8Array` from another realm.
fn copy_range(content: &JsUint8Array, start: u32, end: u32) -> Result<Vec<u8>, JsValue> {
    if content.bytes_per_element()?.as_f64() != Some(1.0) {
        return Err(named_error("InvalidContent", "File content must be a `Uint8Array`."));
    }
    content.copy_range_unchecked(start, end)
}

// Copies only the prefix key recovery reads into wasm memory.
fn key_from_asset<'a>(
    decrypter: &'a mut InnerDecrypter,
    file_content: &JsUint8Array,
    file_type: InnerFileType,
) -> Result<&'a str, JsValue> {
    let prefix = copy_range(file_content, 0, file_type.key_prefix_len() as u32)?;
    decrypter.set_key_from_content(&prefix, file_type).map_err(to_js_error)
}

// Only the header and the 16 encrypted bytes enter wasm memory; the rest is copied on the JS side.
fn decrypt_with(decrypter: &InnerDecrypter, file_content: &JsUint8Array) -> Result<JsUint8Array, JsValue> {
    let mut head = copy_range(file_content, 0, (HEADER_LENGTH * 2) as u32)?;
    let plain = decrypter.decrypt_in_place(&mut head).map_err(to_js_error)?;
    let out = JsUint8Array::new_copy(&file_content.subarray(HEADER_LENGTH as u32)?)?;
    out.set(plain, 0)?;
    Ok(out)
}

/// Checks the plaintext fields of `fileContent` that key recovery does not read. Needs no key.
///
/// Copies only the validated prefix into wasm memory (at most 45 bytes for PNG, 288 bytes for M4A, 128 KiB for OGG).
///
/// # Errors
///
/// Throws if `fileType` is invalid, `fileContent` lacks the RPG Maker header, or a field has a value that a file of
/// `fileType` cannot have.
#[wasm_bindgen(js_name = validateContent)]
pub fn validate_asset_content(
    #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
    #[wasm_bindgen(js_name = "fileType", unchecked_param_type = "FileType")] file_type: JsValue,
) -> Result<(), JsValue> {
    let file_type = parse_file_type(file_type)?;
    let total_len = u64::from(file_content.length()?);
    let slice = copy_range(file_content, 0, file_type.validate_prefix_len() as u32)?;
    validate_content_prefix(&slice, total_len, file_type).map_err(to_js_error)
}

/// Deduces the `FileType` from an encrypted asset's extension (`rpgmvp`, `.rpgmvp`, `png_`, ...), ignoring case and a
/// leading dot.
///
/// # Errors
///
/// Throws if `extension` isn't a known asset extension.
#[wasm_bindgen(js_name = fileTypeFromExtension)]
pub fn file_type_from_extension(extension: &str) -> Result<FileType, JsValue> {
    extension
        .parse::<InnerFileType>()
        .map(FileType::from)
        .map_err(to_js_error)
}

/// Decrypts and encrypts RPG Maker MV/MZ assets. Call `free()` (or use `using`) to release it early.
#[wasm_bindgen]
pub struct Decrypter {
    inner: InnerDecrypter,
}

#[wasm_bindgen]
impl Decrypter {
    /// Creates a new `Decrypter` instance.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: InnerDecrypter::new(),
        }
    }

    /// Returns the decrypter's key, or `undefined` if it's not set.
    #[must_use]
    pub fn key(&self) -> Option<String> {
        self.inner.key().map(str::to_owned)
    }

    /// Sets the decrypter's key to the provided hex string.
    ///
    /// # Errors
    ///
    /// Throws if `key` isn't a valid key string.
    #[wasm_bindgen(js_name = setKeyFromStr)]
    pub fn set_key_from_str(&mut self, key: &str) -> Result<(), JsValue> {
        self.inner.set_key_from_str(key).map_err(to_js_error)
    }

    /// Sets the key of the decrypter from encrypted `fileContent` data, returning the derived key string.
    /// `fileContent` can be a prefix of the file. The content is not validated; use `validateContent` for that.
    /// An M4A-derived key includes guessed bytes and is intended only for best-effort decryption.
    ///
    /// # Errors
    ///
    /// Throws if `fileType` is invalid, or no key can be derived from `fileContent`.
    #[wasm_bindgen(js_name = setKeyFromContent)]
    pub fn set_key_from_content(
        &mut self,
        #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
        #[wasm_bindgen(js_name = "fileType", unchecked_param_type = "FileType")] file_type: JsValue,
    ) -> Result<String, JsValue> {
        let file_type = parse_file_type(file_type)?;
        key_from_asset(&mut self.inner, file_content, file_type).map(str::to_owned)
    }

    /// Decrypts a file with the key that is set, returning a copy. The key isn't checked against the file, so a wrong one
    /// gives garbage. Use `decryptAsset` to take the key from the file itself.
    ///
    /// # Errors
    ///
    /// Throws if there is no key, or `fileContent` lacks the RPG Maker header.
    pub fn decrypt(
        &self,
        #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
    ) -> Result<JsUint8Array, JsValue> {
        decrypt_with(&self.inner, file_content)
    }

    /// Encrypts `fileContent`, returning a copy with the RPG Maker header. Use the exact project key. The content is
    /// not checked, so any bytes are encrypted. Throws `KeyNotSet` without a key.
    ///
    /// # Errors
    ///
    /// Throws if there is no key, or `fileContent` is empty.
    pub fn encrypt(
        &self,
        #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
    ) -> Result<JsUint8Array, JsValue> {
        // Only the 16 bytes to encrypt enter wasm memory; the rest is copied on the JS side.
        let mut head = copy_range(file_content, 0, HEADER_LENGTH as u32)?;
        self.inner.encrypt_in_place(&mut head).map_err(to_js_error)?;
        // Nothing to encrypt, and a header-only file can't be decrypted.
        if head.is_empty() {
            return Err(to_js_error(InnerError::UnexpectedEOF));
        }
        let out_len = file_content
            .length()?
            .checked_add(HEADER_LENGTH as u32)
            .ok_or_else(|| named_error("Unknown", "File content is too large."))?;
        let out = JsUint8Array::new_with_length(out_len)?;
        out.set(RPGM_HEADER, 0)?;
        out.set_array(file_content, HEADER_LENGTH as u32)?;
        out.set(&head, HEADER_LENGTH as u32)?;
        Ok(out)
    }

    /// XORs up to the first 16 bytes of `buffer` with the key, returning a copy.
    ///
    /// Intended for streaming: after handling the RPG Maker header (skipping it when decrypting, or writing it when
    /// encrypting), pass the first payload chunk here, then copy the remaining bytes unchanged. Encryption and
    /// decryption are the same operation.
    ///
    /// # Errors
    ///
    /// Throws if there is no key.
    #[wasm_bindgen(js_name = xorHeader)]
    pub fn xor_header(&self, buffer: &JsUint8Array) -> Result<JsUint8Array, JsValue> {
        let mut head = copy_range(buffer, 0, HEADER_LENGTH as u32)?;
        self.inner.xor_header(&mut head).map_err(to_js_error)?;
        let out = JsUint8Array::new_copy(buffer)?;
        out.set(&head, 0)?;
        Ok(out)
    }
}

impl Default for Decrypter {
    fn default() -> Self {
        Self::new()
    }
}

/// Decrypts RPG Maker file content, deriving the key from `fileContent` itself.
///
/// The content is not validated; use
/// `validateContent` first to reject a file of the wrong type. A key derived from an M4A includes guessed bytes, so
/// bytes 8..16 of a decrypted M4A may differ from the original.
///
/// # Errors
///
/// Throws if `fileType` is invalid, or no key can be derived from `fileContent`.
#[wasm_bindgen(js_name = decryptAsset)]
pub fn decrypt_asset(
    #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
    #[wasm_bindgen(js_name = "fileType", unchecked_param_type = "FileType")] file_type: JsValue,
) -> Result<JsUint8Array, JsValue> {
    let file_type = parse_file_type(file_type)?;
    let mut decrypter = InnerDecrypter::new();
    key_from_asset(&mut decrypter, file_content, file_type)?;
    decrypt_with(&decrypter, file_content)
}

/// Encrypts with a key string and a temporary `Decrypter`. The result includes the RPG Maker header. The content is
/// not checked.
///
/// # Errors
///
/// Throws if `key` is invalid.
#[wasm_bindgen(js_name = encryptAsset)]
pub fn encrypt_asset(
    #[wasm_bindgen(js_name = "fileContent")] file_content: &JsUint8Array,
    key: &str,
) -> Result<JsUint8Array, JsValue> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(key)?;
    decrypter.encrypt(file_content)
}

/// The key RPG Maker uses when a project's encryption key is empty.
#[wasm_bindgen(js_name = defaultKey)]
#[must_use]
pub fn default_key() -> String {
    DEFAULT_KEY.to_owned()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{Decrypter, FileType, default_key, file_type_from_extension};

    #[test]
    fn recognizes_encrypted_asset_extensions() {
        assert!(matches!(file_type_from_extension(".RPGMVP"), Ok(FileType::Png)));
        assert!(matches!(file_type_from_extension("rpgmvo"), Ok(FileType::Ogg)));
        assert!(matches!(file_type_from_extension("m4a_"), Ok(FileType::M4a)));
    }

    #[test]
    fn sets_and_reads_the_default_key() {
        let mut decrypter = Decrypter::new();
        assert!(decrypter.key().is_none());
        let key = default_key();
        assert!(decrypter.set_key_from_str(&key).is_ok());
        assert_eq!(decrypter.key().as_deref(), Some(key.as_str()));
    }
}
