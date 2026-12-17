//! Validate and transform MV and MZ assets in place.
//!
//! ```c
//! if (rpgmasd_validate_content(bytes, size, RPGMASD_FILE_TYPE_PNG) == RPGMASD_STATUS_OK &&
//!     rpgmasd_decrypt_asset_in_place(bytes, size, RPGMASD_FILE_TYPE_PNG) == RPGMASD_STATUS_OK)
//!     fwrite(bytes + RPGMASD_HEADER_LENGTH, 1, size - RPGMASD_HEADER_LENGTH, output);
//! ```

#![cfg_attr(not(feature = "std"), no_std)]

use core::{
    ffi::{CStr, c_char},
    hint::unreachable_unchecked,
    mem, ptr, slice,
};
use rpgm_asset_decrypter_lib::{
    Decrypter as InnerDecrypter, Error as InnerError, FileType as InnerFileType, decrypt_in_place, encrypt_in_place,
    validate_content,
};

mod runtime;
pub use runtime::*;

/// cbindgen:ignore
// Prebuilt core references this on ELF even though the panic handler aborts.
#[cfg(all(target_os = "linux", not(feature = "std")))]
#[unsafe(no_mangle)]
const extern "C" fn rust_eh_personality() {}

// The file type crosses the ABI as a plain `u32`, not a Rust enum: C may pass any integer, and an out-of-range
// discriminant is undefined behavior. Literal consts, so cbindgen emits `#define`s.

/// The `file_type` value for a PNG asset.
pub const RPGMASD_FILE_TYPE_PNG: u32 = 0;

/// The `file_type` value for an OGG asset.
pub const RPGMASD_FILE_TYPE_OGG: u32 = 1;

/// The `file_type` value for an M4A asset.
pub const RPGMASD_FILE_TYPE_M4A: u32 = 2;

const fn file_type_from_raw(file_type: u32) -> Option<InnerFileType> {
    match file_type {
        RPGMASD_FILE_TYPE_PNG => Some(InnerFileType::Png),
        RPGMASD_FILE_TYPE_OGG => Some(InnerFileType::Ogg),
        RPGMASD_FILE_TYPE_M4A => Some(InnerFileType::M4a),
        _ => None,
    }
}

/// The shared body of the in-place functions: checks `data`, then runs `operation` on the bytes.
///
/// # Safety
///
/// `data` must be readable and writable for `data_len` bytes and not accessed by anything else during the call.
unsafe fn in_place(
    data: *mut u8,
    data_len: usize,
    operation: impl FnOnce(&mut [u8]) -> Result<(), InnerError>,
) -> RpgmasdStatus {
    if data.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    if isize::try_from(data_len).is_err() {
        return RpgmasdStatus::BufferTooSmall;
    }

    // SAFETY: caller guarantees `data` points to `data_len` readable and writable, initialized bytes,
    // and `data_len <= isize::MAX`.
    let data = unsafe { slice::from_raw_parts_mut(data, data_len) };

    match operation(data) {
        Ok(()) => RpgmasdStatus::Ok,
        Err(error) => error.into(),
    }
}

/// Status code returned by every fallible `rpgmasd_*` function. `RPGMASD_STATUS_OK` is the only success value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RpgmasdStatus {
    Ok = 0,
    KeyNotSet = 1,
    InvalidKeyLength = 2,
    InvalidHeader = 3,
    UnexpectedEof = 4,
    /// A pointer argument that must not be null (`decrypter`, `data`, `key`, `out_*`) was null.
    NullArgument = 5,
    /// `key` was not valid UTF-8.
    InvalidUtf8 = 6,
    /// `key` was 32 bytes long but contained non-hexadecimal characters.
    InvalidKey = 7,
    /// `file_type` was not one of the `RPGMASD_FILE_TYPE_*` values.
    InvalidFileType = 8,
    /// No key can be derived from `data`: it is not a file of the given `file_type`.
    InvalidContent = 9,
    /// An output buffer is too small, or `data_len` exceeds `PTRDIFF_MAX`.
    BufferTooSmall = 10,
    /// An error this version of the bindings doesn't know about.
    Unknown = 11,
}

impl From<InnerError> for RpgmasdStatus {
    fn from(error: InnerError) -> Self {
        match error {
            InnerError::KeyNotSet => Self::KeyNotSet,
            InnerError::InvalidKeyLength => Self::InvalidKeyLength,
            InnerError::InvalidKey => Self::InvalidKey,
            InnerError::InvalidHeader => Self::InvalidHeader,
            InnerError::UnexpectedEOF => Self::UnexpectedEof,
            InnerError::InvalidContent => Self::InvalidContent,
            // `UnsupportedExtension` is never returned: no function here parses extensions.
            _ => Self::Unknown,
        }
    }
}

/// Opaque `Decrypter`, stored in caller-owned memory of `RPGMASD_DECRYPTER_SIZE` bytes aligned to
/// `RPGMASD_DECRYPTER_ALIGN`, initialized with `rpgmasd_decrypter_init`. Nothing to free.
pub struct RpgmasdDecrypter(InnerDecrypter);

// Literals, not `mem::size_of`: cbindgen only turns literal consts into `#define`s, which work in array
// sizes. The assertion checks them against the real layout; update the numbers if it fails.

/// The size, in bytes, of a `Decrypter` instance - the minimum size of the storage passed to
/// `rpgmasd_decrypter_init`.
pub const RPGMASD_DECRYPTER_SIZE: usize = 49;

/// The required alignment, in bytes, of the storage passed to `rpgmasd_decrypter_init`.
pub const RPGMASD_DECRYPTER_ALIGN: usize = 1;

const _: () = {
    assert!(RPGMASD_DECRYPTER_SIZE == mem::size_of::<RpgmasdDecrypter>());
    assert!(RPGMASD_DECRYPTER_ALIGN == mem::align_of::<RpgmasdDecrypter>());
};

/// The same as `RPGMASD_DECRYPTER_SIZE`, for storage whose size is only known at run time.
#[unsafe(no_mangle)]
pub const extern "C" fn rpgmasd_decrypter_size() -> usize {
    RPGMASD_DECRYPTER_SIZE
}

/// The same as `RPGMASD_DECRYPTER_ALIGN`, for storage whose alignment is only known at run time.
#[unsafe(no_mangle)]
pub const extern "C" fn rpgmasd_decrypter_align() -> usize {
    RPGMASD_DECRYPTER_ALIGN
}

/// Copies the 16-byte RPG Maker encryption header into `out`.
///
/// Prepend it to the output of the
/// `*_encrypt_in_place` functions to produce a complete encrypted file (or use
/// `rpgmasd_decrypter_encrypt_into`, which does it for you).
///
/// Returns `RPGMASD_STATUS_OK` on success, or `RPGMASD_STATUS_NULL_ARGUMENT` if `out` is null.
///
/// # Safety
///
/// `out` must be valid for writing `RPGMASD_HEADER_LENGTH` bytes.
#[unsafe(no_mangle)]
pub const unsafe extern "C" fn rpgmasd_header(out: *mut u8) -> RpgmasdStatus {
    if out.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `out` is writable for `RPGMASD_HEADER_LENGTH` bytes; the header is a static, so no overlap.
    unsafe {
        ptr::copy_nonoverlapping(
            rpgm_asset_decrypter_lib::RPGM_HEADER.as_ptr(),
            out,
            RPGMASD_HEADER_LENGTH,
        );
    };

    RpgmasdStatus::Ok
}

/// Initializes a `Decrypter` into caller-provided storage (see Safety).
///
/// Returns `RPGMASD_STATUS_OK` on success, or `RPGMASD_STATUS_NULL_ARGUMENT` if `out` is null.
///
/// # Safety
///
/// `out` must point to exclusively accessible, writable storage of `RPGMASD_DECRYPTER_SIZE` bytes, aligned to
/// `RPGMASD_DECRYPTER_ALIGN`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_init(out: *mut RpgmasdDecrypter) -> RpgmasdStatus {
    if out.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `out` points to writable storage of at least `RPGMASD_DECRYPTER_SIZE`
    // bytes, aligned to `RPGMASD_DECRYPTER_ALIGN`.
    unsafe { out.write(RpgmasdDecrypter(InnerDecrypter::new())) };

    RpgmasdStatus::Ok
}

/// Writes `key` as a NUL-terminated string into `out_key`. The caller has to check `out_key_len` first.
///
/// # Safety
///
/// `out_key` must be writable for `key.len() + 1` bytes.
unsafe fn write_key(key: &str, out_key: *mut c_char) {
    // SAFETY: guaranteed by the caller.
    unsafe {
        ptr::copy_nonoverlapping(key.as_ptr(), out_key.cast::<u8>(), key.len());
        *out_key.add(key.len()) = 0;
    }
}

/// Writes the decrypter's key as a NUL-terminated 32-character lowercase hex string into `out_key`, which
/// must have room for `out_key_len` bytes - at least `RPGMASD_KEY_BUFFER_LENGTH`.
///
/// Returns `RPGMASD_STATUS_OK` on success, `RPGMASD_STATUS_KEY_NOT_SET` if no key has been set yet,
/// `RPGMASD_STATUS_BUFFER_TOO_SMALL` if `out_key_len` is less than `RPGMASD_KEY_BUFFER_LENGTH`, or
/// `RPGMASD_STATUS_NULL_ARGUMENT` if `decrypter` or `out_key` is null.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing modifies during the call. `out_key`
/// must be writable for `out_key_len` bytes and must not overlap the decrypter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_key(
    decrypter: *const RpgmasdDecrypter,
    out_key: *mut c_char,
    out_key_len: usize,
) -> RpgmasdStatus {
    if decrypter.is_null() || out_key.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    if out_key_len < RPGMASD_KEY_BUFFER_LENGTH {
        return RpgmasdStatus::BufferTooSmall;
    }

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    let key = unsafe { &*decrypter }.0.key();

    let Some(key) = key else {
        return RpgmasdStatus::KeyNotSet;
    };

    // SAFETY: `out_key_len >= RPGMASD_KEY_BUFFER_LENGTH == key.len() + 1`, and the caller guarantees the buffer.
    unsafe { write_key(key, out_key) };

    RpgmasdStatus::Ok
}

/// Sets the decrypter's key from a NUL-terminated 32-character hex string (any case).
///
/// Returns `RPGMASD_STATUS_OK` on success, `RPGMASD_STATUS_INVALID_KEY_LENGTH` if `key` isn't 32 bytes
/// long, `RPGMASD_STATUS_INVALID_KEY` if it contains non-hexadecimal characters,
/// `RPGMASD_STATUS_INVALID_UTF8` if it isn't valid UTF-8, or `RPGMASD_STATUS_NULL_ARGUMENT` if a pointer is
/// null. The previous key, if any, is kept on failure.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing else accesses during the call. `key`
/// must be a valid NUL-terminated string and must not overlap the decrypter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_set_key_from_str(
    decrypter: *mut RpgmasdDecrypter,
    key: *const c_char,
) -> RpgmasdStatus {
    if decrypter.is_null() || key.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `key` is a valid, NUL-terminated C string.
    let Ok(key) = unsafe { CStr::from_ptr(key) }.to_str() else {
        return RpgmasdStatus::InvalidUtf8;
    };

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    match unsafe { &mut *decrypter }.0.set_key_from_str(key) {
        Ok(()) => RpgmasdStatus::Ok,
        Err(error) => error.into(),
    }
}

/// Sets the key of the decrypter from encrypted `data`.
///
/// Writes the derived 32-character hex key as a
/// NUL-terminated string into `out_key`, which must have room for `out_key_len` bytes - at least
/// `RPGMASD_KEY_BUFFER_LENGTH`.
///
/// An M4A-derived key includes guessed bytes and is intended only for best-effort decryption.
///
/// `file_type` is one of the `RPGMASD_FILE_TYPE_*` values. Returns `RPGMASD_STATUS_OK` on success,
/// `RPGMASD_STATUS_INVALID_FILE_TYPE` for any other `file_type`, `RPGMASD_STATUS_BUFFER_TOO_SMALL` if
/// `out_key_len` is too small, or an error status if `data` has an invalid header, ends unexpectedly or
/// no key can be derived from it. The content is not validated. The decrypter keeps its previous key on failure.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing else accesses during the call. `data`
/// must be readable for `data_len` bytes and `out_key` writable for `out_key_len` bytes. The decrypter,
/// input and output must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_set_key_from_content(
    decrypter: *mut RpgmasdDecrypter,
    data: *const u8,
    data_len: usize,
    file_type: u32,
    out_key: *mut c_char,
    out_key_len: usize,
) -> RpgmasdStatus {
    if decrypter.is_null() || data.is_null() || out_key.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    let Some(file_type) = file_type_from_raw(file_type) else {
        return RpgmasdStatus::InvalidFileType;
    };

    if out_key_len < RPGMASD_KEY_BUFFER_LENGTH {
        return RpgmasdStatus::BufferTooSmall;
    }

    if isize::try_from(data_len).is_err() {
        return RpgmasdStatus::BufferTooSmall;
    }

    // SAFETY: caller guarantees `data` points to `data_len` readable, initialized bytes, and `data_len <= isize::MAX`.
    let data = unsafe { slice::from_raw_parts(data, data_len) };

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    match unsafe { &mut *decrypter }.0.set_key_from_content(data, file_type) {
        Ok(key) => {
            // SAFETY: `out_key_len >= RPGMASD_KEY_BUFFER_LENGTH == key.len() + 1`, and the caller guarantees the buffer.
            unsafe { write_key(key, out_key) };

            RpgmasdStatus::Ok
        }
        Err(error) => error.into(),
    }
}

/// Decrypts RPG Maker file content in place with the decrypter's key (`RPGMASD_STATUS_KEY_NOT_SET` without one), which
/// isn't checked against `data`: a wrong key gives garbage.
///
/// Decrypted data is valid starting at byte offset 16 of
/// `data`. The decrypter isn't modified, so several threads can share one keyed decrypter. On failure, `data` is left
/// unmodified.
///
/// # Safety
///
/// `decrypter` must point to a `Decrypter` initialized by `rpgmasd_decrypter_init` that nothing modifies
/// during the call. `data` must be readable and writable for `data_len` bytes and not accessed by anything
/// else during the call. It must not overlap the decrypter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_decrypt_in_place(
    decrypter: *const RpgmasdDecrypter,
    data: *mut u8,
    data_len: usize,
) -> RpgmasdStatus {
    if decrypter.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` that nothing modifies during the call.
    let decrypter = unsafe { &(*decrypter).0 };

    // SAFETY: forwarded from the caller's guarantee about `data`.
    unsafe { in_place(data, data_len, |data| decrypter.decrypt_in_place(data).map(|_| ())) }
}

/// Encrypts file content in place.
///
/// Use the exact project key. Produces the raw
/// encrypted payload, without the RPG Maker header; see `rpgmasd_header` and
/// `rpgmasd_decrypter_encrypt_into`. `data` is encrypted as it is, and is left unmodified on failure.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing modifies during the call. `data`
/// must be readable and writable for `data_len` bytes, exclusively accessible, and disjoint from the decrypter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_encrypt_in_place(
    decrypter: *const RpgmasdDecrypter,
    data: *mut u8,
    data_len: usize,
) -> RpgmasdStatus {
    if decrypter.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    let decrypter = unsafe { &(*decrypter).0 };

    // SAFETY: forwarded from the caller's guarantee about `data`.
    unsafe { in_place(data, data_len, |data| decrypter.encrypt_in_place(data)) }
}

/// XORs up to the first `RPGMASD_HEADER_LENGTH` (16) bytes of `data` with the decrypter's key in place
/// (`RPGMASD_STATUS_KEY_NOT_SET` without one).
///
/// Intended for streaming: after handling the RPG Maker header (skipping it when decrypting, or writing it when
/// encrypting), pass the first payload chunk here, then copy the remaining bytes unchanged. Encryption and
/// decryption are the same operation.
///
/// Unlike `rpgmasd_decrypter_decrypt_in_place`, this does not check the RPG Maker header. On failure, `data` is left
/// unmodified.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing modifies during the call. `data` must be readable
/// and writable for `data_len` bytes, exclusively accessible, and disjoint from the decrypter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_xor_header(
    decrypter: *const RpgmasdDecrypter,
    data: *mut u8,
    data_len: usize,
) -> RpgmasdStatus {
    if decrypter.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    let decrypter = unsafe { &(*decrypter).0 };

    // SAFETY: forwarded from the caller's guarantee about `data`.
    unsafe { in_place(data, data_len, |data| decrypter.xor_header(data)) }
}

/// Encrypts file content into a separate buffer: the RPG Maker header followed by the encrypted `data`, which is not
/// modified. Use the exact project key. On failure, `out` is left untouched.
///
/// The output is `RPGMASD_HEADER_LENGTH + data_len` bytes long and must fit in `out_cap` bytes. An empty `data`
/// (`data_len` of 0) gives `RPGMASD_STATUS_UNEXPECTED_EOF`. Once the key and `data_len` are checked, its length is written to `out_len`, also when `RPGMASD_STATUS_BUFFER_TOO_SMALL` is returned, which tells
/// the size to allocate. On any other failure (including a `data_len` so large that the output length exceeds
/// `PTRDIFF_MAX`), `out_len` is left unwritten.
///
/// # Safety
///
/// `decrypter` must point to an initialized decrypter that nothing modifies during the call. `data` must
/// be readable for `data_len` bytes. `out` must be writable for `out_cap` bytes and `out_len` writable as a
/// `size_t`. The output locations need not be initialized and must be exclusively accessible during the
/// call. The four memory regions must not overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypter_encrypt_into(
    decrypter: *const RpgmasdDecrypter,
    data: *const u8,
    data_len: usize,
    out: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> RpgmasdStatus {
    if decrypter.is_null() || data.is_null() || out.is_null() || out_len.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    let Some(needed) = data_len
        .checked_add(RPGMASD_HEADER_LENGTH)
        .filter(|&needed| isize::try_from(needed).is_ok())
    else {
        return RpgmasdStatus::BufferTooSmall;
    };

    // SAFETY: caller guarantees `decrypter` points to a live `Decrypter` from `rpgmasd_decrypter_init`.
    let decrypter = unsafe { &(*decrypter).0 };
    if decrypter.key().is_none() {
        return RpgmasdStatus::KeyNotSet;
    }

    // Nothing to encrypt, and a header-only file can't be decrypted.
    if data_len == 0 {
        return RpgmasdStatus::UnexpectedEof;
    }

    // SAFETY: caller guarantees `out_len` is valid for writes.
    unsafe { out_len.write(needed) };

    if out_cap < needed {
        return RpgmasdStatus::BufferTooSmall;
    }

    // SAFETY: the disjoint output fits the header and payload. Copy initializes both before borrowing the payload.
    let payload = unsafe {
        ptr::copy_nonoverlapping(
            rpgm_asset_decrypter_lib::RPGM_HEADER.as_ptr(),
            out,
            RPGMASD_HEADER_LENGTH,
        );
        let payload = out.add(RPGMASD_HEADER_LENGTH);
        ptr::copy_nonoverlapping(data, payload, data_len);
        slice::from_raw_parts_mut(payload, data_len)
    };

    if decrypter.encrypt_in_place(payload).is_err() {
        // SAFETY: `decrypter.key().is_some()` was checked above, and `encrypt_in_place` fails only without a key.
        unsafe { unreachable_unchecked() };
    }

    RpgmasdStatus::Ok
}

/// Checks the plaintext fields of encrypted `data` that key recovery does not read: the PNG IHDR fields, the Ogg page
/// fields, and the box after `ftyp` in M4A.
///
/// Needs no key. `data` must be the whole file for M4A.
///
/// `file_type` is one of the `RPGMASD_FILE_TYPE_*` values. Returns `RPGMASD_STATUS_OK` on success,
/// `RPGMASD_STATUS_NULL_ARGUMENT` if `data` is null, `RPGMASD_STATUS_INVALID_FILE_TYPE` for any other `file_type`,
/// `RPGMASD_STATUS_BUFFER_TOO_SMALL` if `data_len` exceeds `PTRDIFF_MAX`, or `RPGMASD_STATUS_INVALID_HEADER`,
/// `RPGMASD_STATUS_UNEXPECTED_EOF`, or `RPGMASD_STATUS_INVALID_CONTENT` on a mismatch.
///
/// # Safety
///
/// `data` must be readable for `data_len` bytes and not modified during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_validate_content(data: *const u8, data_len: usize, file_type: u32) -> RpgmasdStatus {
    if data.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    let Some(file_type) = file_type_from_raw(file_type) else {
        return RpgmasdStatus::InvalidFileType;
    };

    if isize::try_from(data_len).is_err() {
        return RpgmasdStatus::BufferTooSmall;
    }

    // SAFETY: caller guarantees `data` points to `data_len` readable, initialized bytes, and `data_len <= isize::MAX`.
    let data = unsafe { slice::from_raw_parts(data, data_len) };

    match validate_content(data, file_type) {
        Ok(()) => RpgmasdStatus::Ok,
        Err(error) => error.into(),
    }
}

/// Decrypts RPG Maker file content in place, deriving the key from `data` itself; the result is valid from byte offset
/// 16.
///
/// A key derived from an M4A includes guessed bytes, so bytes 8..16 of a decrypted M4A may differ from the
/// original. On failure, `data` is left unmodified.
///
/// `file_type` is one of the `RPGMASD_FILE_TYPE_*` values; any other value gives
/// `RPGMASD_STATUS_INVALID_FILE_TYPE`.
///
/// # Safety
///
/// `data` must be readable and writable for `data_len` bytes and not accessed by anything else during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_decrypt_asset_in_place(
    data: *mut u8,
    data_len: usize,
    file_type: u32,
) -> RpgmasdStatus {
    if data.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    let Some(file_type) = file_type_from_raw(file_type) else {
        return RpgmasdStatus::InvalidFileType;
    };

    // SAFETY: forwarded from the caller's guarantee about `data`.
    unsafe { in_place(data, data_len, |data| decrypt_in_place(data, file_type).map(|_| ())) }
}

/// Encrypts file content in place using a NUL-terminated key string and a temporary `Decrypter` instance.
///
/// Produces the raw encrypted payload, without the RPG Maker header; see `rpgmasd_header`. `data` is encrypted as
/// it is, and is left unmodified on failure.
///
/// # Safety
///
/// `data` must be readable and writable for `data_len` bytes and not accessed by anything else during the
/// call. `key` must be a valid NUL-terminated string and must not overlap `data`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rpgmasd_encrypt_asset_in_place(
    data: *mut u8,
    data_len: usize,
    key: *const c_char,
) -> RpgmasdStatus {
    if data.is_null() || key.is_null() {
        return RpgmasdStatus::NullArgument;
    }

    // SAFETY: caller guarantees `key` is a valid, NUL-terminated C string.
    let Ok(key) = unsafe { CStr::from_ptr(key) }.to_str() else {
        return RpgmasdStatus::InvalidUtf8;
    };

    // SAFETY: forwarded from the caller's guarantee about `data`.
    unsafe { in_place(data, data_len, |data| encrypt_in_place(data, key)) }
}

// Literals, not `= rpgm_asset_decrypter_lib::X`: cbindgen only turns literal consts into `#define`s, which work in
// array sizes and need no `dllimport` from a Windows DLL consumer (unlike an exported `extern const`). The assertions
// keep them equal to the real lengths.

/// The fixed 16-byte length of the RPG Maker encryption header.
pub const RPGMASD_HEADER_LENGTH: usize = 16;

/// The fixed 32-character length of a hex-encoded key string.
pub const RPGMASD_KEY_STR_LENGTH: usize = 32;

/// The size of a buffer that receives a key string: `RPGMASD_KEY_STR_LENGTH` characters and the NUL terminator.
pub const RPGMASD_KEY_BUFFER_LENGTH: usize = 33;

const _: () = {
    assert!(RPGMASD_HEADER_LENGTH == rpgm_asset_decrypter_lib::HEADER_LENGTH);
    assert!(RPGMASD_KEY_STR_LENGTH == rpgm_asset_decrypter_lib::KEY_STR_LENGTH);
    assert!(RPGMASD_KEY_BUFFER_LENGTH == RPGMASD_KEY_STR_LENGTH + 1);
};

// A C string, not a `&str`: cbindgen can't emit string constants, and the caller needs a NUL terminator.
const DEFAULT_KEY_C: &CStr = c"d41d8cd98f00b204e9800998ecf8427e";

/// The key RPG Maker uses when a project's encryption key is empty, as a NUL-terminated 32-character hex string.
/// It points to static storage, so it must not be freed.
#[unsafe(no_mangle)]
pub const extern "C" fn rpgmasd_default_key() -> *const c_char {
    DEFAULT_KEY_C.as_ptr()
}
