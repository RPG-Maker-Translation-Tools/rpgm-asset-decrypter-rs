#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(any(feature = "alloc", not(doctest)), doc = include_str!("../README.md"))]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(all(feature = "alloc", not(feature = "std")))]
use alloc::vec::Vec;

const HEX_CHARS: &[u8; 16] = b"0123456789abcdef";

/// Length of the RPG Maker encryption header, in bytes.
pub const HEADER_LENGTH: usize = 16;

/// Length of the key, in bytes.
pub const KEY_LENGTH: usize = 16;
/// Length of the key as a hex string, in characters.
pub const KEY_STR_LENGTH: usize = 32;

/// Key RPG Maker uses when a project's "Encryption key" is left empty, as a hex string.
pub const DEFAULT_KEY: &str = "d41d8cd98f00b204e9800998ecf8427e";

// The key is XORed with the 16 bytes after the RPG Maker header. Most projects leave the encryption key empty, so the default key applies.

// For PNG, header is always the same, so we can expect valid decryption.
const PNG_HEADER: [u8; HEADER_LENGTH] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
];

// 0 - 3 - OggS
// 4 - version, always 0
// 5 - header type, always 0x02, since first page always announces the beginning of the stream
// 6 - 13 - granule position, always 0, since first page has no actual data
//* 14 - 15 - part of 4-byte bitstream serial number, that actually differs between files
const OGG_HEADER: [u8; HEADER_LENGTH] = [79, 103, 103, 83, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

//* 0 - 3 - type box size, actually differs between files
// 4 - 7 - ftyp, always the same
// 8 - 11 - M4A_, always the same, may be different 4 characters, but extremely unlikely
// 12 - 15 - minor version, mostly junk, doesn't matter
const M4A_HEADER: [u8; HEADER_LENGTH] = [0, 0, 0, 0, 102, 116, 121, 112, 77, 52, 65, 32, 0, 0, 2, 0];

// The bytes every file of a type starts with, at a fixed offset: all that can be checked without knowing anything else.
const OGG_MAGIC: &[u8] = b"OggS";
const M4A_MAGIC: (usize, &[u8]) = (4, b"ftyp");
// The box after `ftyp` is searched for within this many bytes after the 16-byte header, and its header is 8 bytes.
const M4A_SEARCH_LENGTH: usize = 256;
const M4A_BOX_HEADER_SIZE: usize = 8;
const M4A_LARGE_BOX_HEADER_SIZE: usize = 16;
// Header, segment table and body of the largest Ogg page.
const OGG_MAX_PAGE_LENGTH: usize = 27 + 255 + 255 * 255;

/// Header every RPG Maker encrypted file starts with. `Decrypter::encrypt` includes it; the `*_encrypt_in_place`
/// output needs it prepended.
pub const RPGM_HEADER: &[u8] = &[
    0x52, 0x50, 0x47, 0x4d, 0x56, 0x00, 0x00, 0x00, 0x00, 0x03, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Encrypted extension of a PNG asset in RPG Maker MV.
pub const MV_PNG_EXT: &str = "rpgmvp";
/// Encrypted extension of a PNG asset in RPG Maker MZ.
pub const MZ_PNG_EXT: &str = "png_";
/// Encrypted extension of an OGG asset in RPG Maker MV.
pub const MV_OGG_EXT: &str = "rpgmvo";
/// Encrypted extension of an OGG asset in RPG Maker MZ.
pub const MZ_OGG_EXT: &str = "ogg_";
/// Encrypted extension of an M4A asset in RPG Maker MV.
pub const MV_M4A_EXT: &str = "rpgmvm";
/// Encrypted extension of an M4A asset in RPG Maker MZ.
pub const MZ_M4A_EXT: &str = "m4a_";

/// Decrypted extension of a PNG asset.
pub const PNG_EXT: &str = "png";
/// Decrypted extension of an OGG asset.
pub const OGG_EXT: &str = "ogg";
/// Decrypted extension of an M4A asset.
pub const M4A_EXT: &str = "m4a";

/// Every encrypted asset extension, MV and MZ.
pub const ENCRYPTED_ASSET_EXTS: &[&str] = &[MV_PNG_EXT, MV_OGG_EXT, MV_M4A_EXT, MZ_PNG_EXT, MZ_OGG_EXT, MZ_M4A_EXT];
/// Every decrypted asset extension.
pub const DECRYPTED_ASSET_EXTS: &[&str] = &[PNG_EXT, OGG_EXT, M4A_EXT];

/// The kind of the original, decrypted asset.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
#[repr(u8)]
pub enum FileType {
    /// PNG image (`rpgmvp`/`png_`).
    Png,
    /// OGG audio (`rpgmvo`/`ogg_`).
    Ogg,
    /// M4A audio (`rpgmvm`/`m4a_`).
    M4a,
}

impl FileType {
    /// Whether this is [`FileType::Png`].
    #[must_use]
    pub const fn is_png(self) -> bool {
        matches!(self, Self::Png)
    }

    /// Whether this is [`FileType::Ogg`].
    #[must_use]
    pub const fn is_ogg(self) -> bool {
        matches!(self, Self::Ogg)
    }

    /// Whether this is [`FileType::M4a`].
    #[must_use]
    pub const fn is_m4a(self) -> bool {
        matches!(self, Self::M4a)
    }

    /// The extension of the decrypted file: `png`, `ogg` or `m4a`.
    #[must_use]
    pub const fn decrypted_extension(self) -> &'static str {
        match self {
            Self::Png => PNG_EXT,
            Self::Ogg => OGG_EXT,
            Self::M4a => M4A_EXT,
        }
    }

    /// The encrypted extension: MZ (`png_`, `ogg_`, `m4a_`) if `mz`, otherwise MV (`rpgmvp`, `rpgmvo`, `rpgmvm`).
    #[must_use]
    pub const fn encrypted_extension(self, mz: bool) -> &'static str {
        match (self, mz) {
            (Self::Png, true) => MZ_PNG_EXT,
            (Self::Png, false) => MV_PNG_EXT,
            (Self::Ogg, true) => MZ_OGG_EXT,
            (Self::Ogg, false) => MV_OGG_EXT,
            (Self::M4a, true) => MZ_M4A_EXT,
            (Self::M4a, false) => MV_M4A_EXT,
        }
    }

    /// The offset and the bytes that every file of this type starts with.
    const fn magic(self) -> (usize, &'static [u8]) {
        match self {
            Self::Png => (0, &PNG_HEADER),
            Self::Ogg => (0, OGG_MAGIC),
            Self::M4a => M4A_MAGIC,
        }
    }

    /// How many bytes from the start of an encrypted file [`Decrypter::set_key_from_content`] can read at most.
    #[must_use]
    pub const fn key_prefix_len(self) -> usize {
        match self {
            Self::Png => HEADER_LENGTH * 2,
            Self::Ogg => HEADER_LENGTH + OGG_MAX_PAGE_LENGTH * 2,
            Self::M4a => HEADER_LENGTH * 2 + M4A_SEARCH_LENGTH,
        }
    }

    /// How many bytes from the start of an encrypted file [`validate_content_prefix`] can read at most. Never less than
    /// [`FileType::key_prefix_len`].
    #[must_use]
    pub const fn validate_prefix_len(self) -> usize {
        match self {
            // Up to the end of the IHDR fields.
            Self::Png => HEADER_LENGTH * 2 + 13,
            Self::Ogg | Self::M4a => self.key_prefix_len(),
        }
    }

    /// Whether `plain` (decrypted file content) starts with this type's magic bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnexpectedEOF`] if `plain` is shorter than the magic, or [`Error::InvalidContent`] if it differs.
    pub fn check_plain(self, plain: &[u8]) -> Result<(), Error> {
        let (offset, magic) = self.magic();
        let start = plain.get(offset..offset + magic.len()).ok_or(Error::UnexpectedEOF)?;

        if start == magic {
            Ok(())
        } else {
            Err(Error::InvalidContent)
        }
    }
}

impl core::fmt::Display for FileType {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.decrypted_extension())
    }
}

/// Parses an encrypted asset extension (`rpgmvp`, `.rpgmvp`, `png_`, ...), ignoring case and a leading dot.
impl core::str::FromStr for FileType {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.strip_prefix('.').unwrap_or(value);
        let is = |ext: &str| value.eq_ignore_ascii_case(ext);

        if is(MV_PNG_EXT) || is(MZ_PNG_EXT) {
            Ok(Self::Png)
        } else if is(MV_OGG_EXT) || is(MZ_OGG_EXT) {
            Ok(Self::Ogg)
        } else if is(MV_M4A_EXT) || is(MZ_M4A_EXT) {
            Ok(Self::M4a)
        } else {
            Err(Error::UnsupportedExtension)
        }
    }
}

impl core::convert::TryFrom<&str> for FileType {
    type Error = Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

/// Parses an encrypted asset extension from an `&OsStr`, such as [`std::path::Path::extension`]'s result.
#[cfg(feature = "std")]
impl core::convert::TryFrom<&std::ffi::OsStr> for FileType {
    type Error = Error;

    fn try_from(value: &std::ffi::OsStr) -> Result<Self, Self::Error> {
        value.to_str().ok_or(Error::UnsupportedExtension)?.parse()
    }
}

/// Errors returned by this crate.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
#[repr(u8)]
pub enum Error {
    KeyNotSet,
    InvalidKeyLength,
    InvalidKey,
    InvalidHeader,
    UnexpectedEOF,
    InvalidContent,
    UnsupportedExtension,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = match self {
            Self::KeyNotSet => {
                "Key must be set using `set_key_from_str` or `set_key_from_content` before calling a function that \
                 needs one, such as `encrypt` or `decrypt`."
            }
            Self::InvalidKeyLength => "Key must have a fixed length of 32 characters.",
            Self::InvalidKey => "Key must consist of hexadecimal digits only.",
            Self::InvalidHeader => {
                "Passed data has invalid header. RPG Maker encrypted files should always start with RPGMV header. \
                 Either passed data is not RPG Maker data or it's corrupted."
            }
            Self::UnexpectedEOF => {
                "Unexpected end of file encountered. Either passed data is not RPG Maker data or it's corrupted."
            }
            Self::InvalidContent => {
                "Passed data doesn't look like the file type it was declared as. Either the file type is wrong or the \
                 data is corrupted."
            }
            Self::UnsupportedExtension => {
                "File extension is not one of the supported RPG Maker encrypted asset extensions."
            }
        };
        f.write_str(message)
    }
}

impl core::error::Error for Error {}

/// Holds one encryption key and decrypts or encrypts assets with it.
#[derive(Clone, Copy, Default)]
pub struct Decrypter {
    key_hex: [u8; KEY_STR_LENGTH],
    key: [u8; KEY_LENGTH],
    has_key: bool,
}

impl Decrypter {
    /// Creates a new `Decrypter` without a key. Set one with [`Decrypter::set_key_from_str`] (`encryptionKey` in
    /// `System.json`) or [`Decrypter::set_key_from_content`].
    ///
    /// Cheap to [`Clone`]: set the key once, then share it between threads with clones or references.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// XORs the first 16 bytes of `buffer` with the key. Encryption and decryption are the same operation.
    #[inline]
    fn xor_buffer(&self, buffer: &mut [u8]) {
        for (item, key_byte) in buffer.iter_mut().zip(&self.key) {
            *item ^= key_byte;
        }
    }

    /// The only writer of the key, which keeps `key_hex` in sync with `key`.
    fn set_key_bytes(&mut self, key: [u8; KEY_LENGTH]) {
        for (i, &value) in key.iter().enumerate() {
            self.key_hex[i * 2] = HEX_CHARS[(value >> 4) as usize];
            self.key_hex[i * 2 + 1] = HEX_CHARS[(value & 0x0F) as usize];
        }

        self.key = key;
        self.has_key = true;
    }

    const fn key_str(&self) -> &str {
        // SAFETY: `key_hex` is either zeroed (ASCII) or filled from `HEX_CHARS` by `set_key_bytes`, so it's always valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(&self.key_hex) }
    }

    /// Checks that a key is set and `file_content` has the RPG Maker header followed by at least one payload byte.
    fn check_keyed(&self, file_content: &[u8]) -> Result<(), Error> {
        if !self.has_key {
            return Err(Error::KeyNotSet);
        }

        if !file_content.starts_with(RPGM_HEADER) {
            return Err(Error::InvalidHeader);
        }

        if file_content.len() == HEADER_LENGTH {
            return Err(Error::UnexpectedEOF);
        }

        Ok(())
    }

    fn read_ogg_page_serialno(buf: &[u8], pos: &mut usize) -> Result<u32, Error> {
        const HEADER_SIZE: usize = 27;
        const SEGMENT_COUNT_POS: usize = 26;
        const SERIALNO_POS: usize = 14;

        let page = buf.get(*pos..).ok_or(Error::UnexpectedEOF)?;
        let header = page.get(..HEADER_SIZE).ok_or(Error::UnexpectedEOF)?;

        let segment_count = header[SEGMENT_COUNT_POS] as usize;
        let segment_table = page[HEADER_SIZE..].get(..segment_count).ok_or(Error::UnexpectedEOF)?;
        let body_length: usize = segment_table.iter().map(|&segment| segment as usize).sum();

        let page_length = HEADER_SIZE + segment_count + body_length;
        if page_length > page.len() {
            return Err(Error::UnexpectedEOF);
        }
        *pos += page_length;

        Ok(u32::from_le_bytes([
            header[SERIALNO_POS],
            header[SERIALNO_POS + 1],
            header[SERIALNO_POS + 2],
            header[SERIALNO_POS + 3],
        ]))
    }

    /// Serial numbers of the first and second Ogg pages.
    fn ogg_page_serials(file_content: &[u8]) -> Result<(u32, u32), Error> {
        let mut pos = HEADER_LENGTH;

        let first_serial = Self::read_ogg_page_serialno(file_content, &mut pos)?;

        // Unlike the first page's, the second page's header is not encrypted.
        match file_content.get(pos..pos + OGG_MAGIC.len()) {
            Some(capture) if capture == OGG_MAGIC => {}
            Some(_) => return Err(Error::InvalidContent),
            None => return Err(Error::UnexpectedEOF),
        }

        let serialno = Self::read_ogg_page_serialno(file_content, &mut pos)?;
        Ok((first_serial, serialno))
    }

    /// Returns the decrypter's key, or [`None`] if it's not set.
    ///
    /// Always lowercase hex. A key derived from an M4A file may differ from the project key and is intended only for
    /// best-effort M4A decryption.
    #[inline]
    #[must_use]
    pub const fn key(&self) -> Option<&str> {
        if self.has_key { Some(self.key_str()) } else { None }
    }

    /// Sets the key from a hex `&str` (any case).
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidKeyLength`] - if key's length is not 32 bytes.
    /// - [`Error::InvalidKey`] - if key contains anything but hexadecimal digits.
    #[inline]
    pub fn set_key_from_str(&mut self, key: &str) -> Result<(), Error> {
        const fn hex_value(digit: u8) -> Option<u8> {
            match digit {
                b'0'..=b'9' => Some(digit - b'0'),
                b'a'..=b'f' => Some(digit - b'a' + 10),
                b'A'..=b'F' => Some(digit - b'A' + 10),
                _ => None,
            }
        }

        if key.len() != KEY_STR_LENGTH {
            return Err(Error::InvalidKeyLength);
        }

        let mut bytes = [0; KEY_LENGTH];
        for (byte, pair) in bytes.iter_mut().zip(key.as_bytes().chunks_exact(2)) {
            let (Some(high), Some(low)) = (hex_value(pair[0]), hex_value(pair[1])) else {
                return Err(Error::InvalidKey);
            };
            *byte = high << 4 | low;
        }

        self.set_key_bytes(bytes);
        Ok(())
    }

    /// Sets the key from encrypted `file_content`, which can be a prefix of the file: the key is rebuilt from
    /// `file_type`'s known header, so only the bytes near the start are read.
    ///
    /// The content is not validated; use [`validate_content`] for that. An M4A-derived key includes guessed bytes and
    /// is intended only for best-effort M4A decryption.
    ///
    /// [`FileType::key_prefix_len`] bytes are always enough. The prefix needs to cover:
    /// - **PNG**: 32 bytes (`RPGM_HEADER` and the 16 bytes after it)
    /// - **OGG**: the first two complete Ogg pages (typically a few KB)
    /// - **M4A**: the box after `ftyp`, which starts within the first 288 bytes after the header
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidHeader`] - if `file_content` has an invalid header.
    /// - [`Error::UnexpectedEOF`] - if `file_content` ends before the bytes the key needs.
    /// - [`Error::InvalidContent`] - if an Ogg page has no `OggS` magic, or no M4A box boundary can be found.
    #[inline]
    pub fn set_key_from_content(&mut self, file_content: &[u8], file_type: FileType) -> Result<&str, Error> {
        if !file_content.starts_with(RPGM_HEADER) {
            return Err(Error::InvalidHeader);
        }

        let Some(post_header) = file_content.get(HEADER_LENGTH..HEADER_LENGTH * 2) else {
            return Err(Error::UnexpectedEOF);
        };

        let signature = match file_type {
            FileType::Png => PNG_HEADER,
            FileType::M4a => {
                let boundary = m4a_boundary(&file_content[HEADER_LENGTH * 2..])?;
                let mut signature = M4A_HEADER;
                signature[..4].copy_from_slice(&((HEADER_LENGTH + boundary) as u32).to_be_bytes());
                signature
            }
            // `OGG_HEADER`'s stream serial number differs per file: take it from the second page and patch it into the first.
            // It is the same on every page of the stream.
            FileType::Ogg => {
                let (_, serialno) = Self::ogg_page_serials(file_content)?;
                let mut signature = OGG_HEADER;
                signature[14..16].copy_from_slice(&serialno.to_le_bytes()[0..2]);
                signature
            }
        };

        let mut key = [0; KEY_LENGTH];
        for ((key_byte, &signature_byte), &encrypted_byte) in key.iter_mut().zip(&signature).zip(post_header) {
            *key_byte = signature_byte ^ encrypted_byte;
        }

        self.set_key_bytes(key);
        Ok(self.key_str())
    }

    /// Decrypts RPG Maker file content with the key that is set. The key isn't checked against the file, so a wrong one
    /// gives garbage. To take the key from the file itself, use the free [`decrypt`] function.
    ///
    /// Copies the contents and returns the decrypted [`Vec<u8>`]; use [`Decrypter::decrypt_in_place`] to avoid the copy.
    ///
    /// # Errors
    ///
    /// - [`Error::KeyNotSet`] - if the decrypter has no key.
    /// - [`Error::InvalidHeader`] - if `file_content` has an invalid header.
    /// - [`Error::UnexpectedEOF`] - if `file_content` contains only the header and no payload.
    #[inline]
    #[cfg(feature = "alloc")]
    pub fn decrypt(&self, file_content: &[u8]) -> Result<Vec<u8>, Error> {
        self.check_keyed(file_content)?;

        // SAFETY: `check_keyed` verified `file_content.starts_with(RPGM_HEADER)`.
        let mut result = unsafe { file_content.get_unchecked(HEADER_LENGTH..) }.to_vec();
        self.xor_buffer(&mut result);
        Ok(result)
    }

    /// Decrypts RPG Maker file content in place, with the same key handling as `Decrypter::decrypt`.
    /// To keep the input, use `Decrypter::decrypt`.
    ///
    /// # Note
    ///
    /// Decrypted data is only valid starting at offset 16; the returned slice starts there.
    /// If the function fails, `file_content` is left unmodified.
    ///
    /// # Errors
    ///
    /// The same as `Decrypter::decrypt`.
    #[inline]
    pub fn decrypt_in_place<'a>(&self, file_content: &'a mut [u8]) -> Result<&'a [u8], Error> {
        self.check_keyed(file_content)?;

        // SAFETY: `check_keyed` verified `file_content.starts_with(RPGM_HEADER)`.
        let sliced_past_header = unsafe { file_content.get_unchecked_mut(HEADER_LENGTH..) };
        self.xor_buffer(sliced_past_header);
        Ok(sliced_past_header)
    }

    /// Encrypts file content, returning a copy prefixed with the RPG Maker header ([`RPGM_HEADER`]).
    ///
    /// Use the project key from `System.json` or derive it from an encrypted PNG or Ogg with
    /// [`Decrypter::set_key_from_content`]. An M4A-derived key includes guessed bytes and is intended only for decryption.
    /// Use [`Decrypter::encrypt_in_place`] to avoid the copy.
    ///
    /// # Errors
    ///
    /// - [`Error::KeyNotSet`] - if the key is not set.
    /// - [`Error::UnexpectedEOF`] - if `file_content` is empty: there is nothing to encrypt, and the header-only result
    ///   could not be decrypted.
    #[inline]
    #[cfg(feature = "alloc")]
    pub fn encrypt(&self, file_content: &[u8]) -> Result<Vec<u8>, Error> {
        if !self.has_key {
            return Err(Error::KeyNotSet);
        }

        if file_content.is_empty() {
            return Err(Error::UnexpectedEOF);
        }

        let mut output_data = Vec::with_capacity(HEADER_LENGTH + file_content.len());
        output_data.extend_from_slice(RPGM_HEADER);
        output_data.extend_from_slice(file_content);
        self.xor_buffer(&mut output_data[HEADER_LENGTH..]);
        Ok(output_data)
    }

    /// Encrypts file content in place. Key requirements are as for `Decrypter::encrypt`; to keep the input, use that.
    ///
    /// # Note
    ///
    /// The output has no RPG Maker header; prepend [`RPGM_HEADER`] yourself.
    /// If the function fails, `file_content` is left unmodified.
    ///
    /// # Errors
    ///
    /// - [`Error::KeyNotSet`] - if the key is not set.
    #[inline]
    pub fn encrypt_in_place(&self, file_content: &mut [u8]) -> Result<(), Error> {
        if !self.has_key {
            return Err(Error::KeyNotSet);
        }

        self.xor_buffer(file_content);
        Ok(())
    }

    /// XORs up to the first [`HEADER_LENGTH`] (16) bytes of `buffer` with the key in place.
    ///
    /// Intended for streaming: after handling [`RPGM_HEADER`] (skipping it when decrypting, or writing it when
    /// encrypting), pass the first payload chunk here, then copy the remaining bytes unchanged. Encryption and
    /// decryption are the same operation.
    ///
    /// Unlike [`Decrypter::decrypt_in_place`], this does not check [`RPGM_HEADER`].
    ///
    /// # Errors
    ///
    /// - [`Error::KeyNotSet`] - if the decrypter has no key.
    #[inline]
    pub fn xor_header(&self, buffer: &mut [u8]) -> Result<(), Error> {
        if !self.has_key {
            return Err(Error::KeyNotSet);
        }

        self.xor_buffer(buffer);
        Ok(())
    }
}

/// Checks the plaintext fields of `file_content` that key recovery does not read: the PNG IHDR fields, the Ogg page
/// fields, and the box after `ftyp` in M4A.
///
/// Needs no key, so it can run before or after [`Decrypter::set_key_from_content`]. `file_content` must be the whole
/// file: the M4A box is checked against the file's length. To validate a prefix without reading the whole file, use
/// [`validate_content_prefix`].
///
/// # Errors
///
/// - [`Error::InvalidHeader`] - if `file_content` lacks the RPG Maker header.
/// - [`Error::UnexpectedEOF`] - if `file_content` ends before the fields are read.
/// - [`Error::InvalidContent`] - if a field has a value that a file of `file_type` cannot have.
pub fn validate_content(file_content: &[u8], file_type: FileType) -> Result<(), Error> {
    validate_content_prefix(file_content, file_content.len() as u64, file_type)
}

/// Like [`validate_content`], but accepts a `prefix` of the encrypted file along with the file's `total_len` in bytes.
///
/// [`FileType::validate_prefix_len`] bytes are always enough. The prefix needs to cover:
/// - **PNG**: 45 bytes (`RPGM_HEADER`, the 16 encrypted bytes, and the IHDR fields)
/// - **OGG**: the first two complete Ogg pages (at most 130,630 bytes)
/// - **M4A**: 288 bytes (`RPGM_HEADER`, the 16 encrypted bytes, and the 256-byte box search window)
///
/// # Errors
///
/// The same as [`validate_content`].
pub fn validate_content_prefix(prefix: &[u8], total_len: u64, file_type: FileType) -> Result<(), Error> {
    if !prefix.starts_with(RPGM_HEADER) {
        return Err(Error::InvalidHeader);
    }

    match file_type {
        FileType::Png => {
            // IHDR data: width, height (4 bytes each), then bit depth, color type, compression method, filter method and
            // interlace method.
            let ihdr_tail = prefix
                .get(HEADER_LENGTH * 2 + 8..HEADER_LENGTH * 2 + 13)
                .ok_or(Error::UnexpectedEOF)?;

            let valid = matches!(ihdr_tail[0], 1 | 2 | 4 | 8 | 16)
                && matches!(ihdr_tail[1], 0 | 2 | 3 | 4 | 6)
                && ihdr_tail[2] == 0
                && ihdr_tail[3] == 0
                && ihdr_tail[4] <= 1;

            if valid { Ok(()) } else { Err(Error::InvalidContent) }
        }
        FileType::M4a => {
            let rest = prefix.get(HEADER_LENGTH * 2..).ok_or(Error::UnexpectedEOF)?;
            let boundary = m4a_boundary(rest)?;
            let window = &rest[..rest.len().min(M4A_SEARCH_LENGTH)];
            // A window shorter than the search length ends where the prefix does, not where the file does.
            let truncated = if window.len() < M4A_SEARCH_LENGTH {
                Error::UnexpectedEOF
            } else {
                Error::InvalidContent
            };
            let header = window
                .get(boundary..boundary + M4A_BOX_HEADER_SIZE)
                .ok_or_else(|| truncated.clone())?;
            let short_size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
            // A size of 1 means a 64-bit size follows the name.
            let (size, header_size) = if short_size == 1 {
                let large = window
                    .get(boundary + M4A_BOX_HEADER_SIZE..boundary + M4A_LARGE_BOX_HEADER_SIZE)
                    .and_then(|bytes| bytes.try_into().ok())
                    .ok_or_else(|| truncated.clone())?;
                (u64::from_be_bytes(large), M4A_LARGE_BOX_HEADER_SIZE)
            } else {
                (u64::from(short_size), M4A_BOX_HEADER_SIZE)
            };
            let remaining = total_len.saturating_sub((HEADER_LENGTH * 2 + boundary) as u64);

            // The box must fit in the file, and its name must be printable: a PNG's width and height pass as a box size and name.
            // A size of 0 means "to the end of the file"; `m4a_boundary` only finds it on `moov`.
            if (short_size == 0 || (header_size as u64..=remaining).contains(&size))
                && header[4..].iter().all(|byte| matches!(byte, b' '..=b'~'))
            {
                Ok(())
            } else {
                Err(Error::InvalidContent)
            }
        }
        FileType::Ogg => {
            let (first_serial, serialno) = Decrypter::ogg_page_serials(prefix)?;

            // Page 1's sequence number (bytes 18..22, file offsets 34..38) and upper 16 serial bits are plaintext.
            if prefix.get(34..38) == Some(&[0; 4]) && first_serial >> 16 == serialno >> 16 {
                Ok(())
            } else {
                Err(Error::InvalidContent)
            }
        }
    }
}

/// Offset in `rest` (the file after the RPG Maker header and its 16 encrypted bytes) of the box after `ftyp`: the first
/// word that is neither a printable brand nor zero. iTunes ends its brand list with a zero word, which is skipped,
/// unless `moov` follows it: then it is the size of a `moov` box that runs to the end of the file.
fn m4a_boundary(rest: &[u8]) -> Result<usize, Error> {
    let window = &rest[..rest.len().min(M4A_SEARCH_LENGTH)];
    window
        .chunks_exact(4)
        .enumerate()
        .position(|(index, brand)| {
            if brand == [0; 4] {
                window.get(index * 4 + 4..index * 4 + 8) == Some(b"moov")
            } else {
                !brand.iter().all(|byte| matches!(byte, b' '..=b'~'))
            }
        })
        .map(|index| index * 4)
        // A window shorter than the search length may just be a prefix that ends before the boundary.
        .ok_or(if window.len() < M4A_SEARCH_LENGTH {
            Error::UnexpectedEOF
        } else {
            Error::InvalidContent
        })
}

/// Decrypts RPG Maker file content, deriving the key from `file_content` itself. To use a known key, set it on a
/// [`Decrypter`].
///
/// The content is not validated; call [`validate_content`] first to reject a file of the wrong type.
///
/// A key derived from an M4A includes guessed bytes, so bytes 8..16 of a decrypted M4A may differ from the original.
///
/// Copies the contents and returns the decrypted [`Vec<u8>`]; use [`decrypt_in_place`] to avoid the copy.
///
/// # Errors
///
/// - [`Error::InvalidHeader`]  if `file_content` lacks the RPG Maker header.
/// - [`Error::UnexpectedEOF`]  if the data ends unexpectedly.
/// - [`Error::InvalidContent`]  if no key can be derived, e.g. an M4A with no box boundary.
#[cfg(feature = "alloc")]
pub fn decrypt(file_content: &[u8], file_type: FileType) -> Result<Vec<u8>, Error> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_content(file_content, file_type)?;
    decrypter.decrypt(file_content)
}

/// Decrypts RPG Maker file content in place, with the same key handling as `decrypt`.
///
/// The returned data is valid starting at offset 16 of the buffer. If the function fails, `file_content` is left
/// unmodified. To keep the input, use `decrypt`.
///
/// # Errors
///
/// - [`Error::InvalidHeader`]  if `file_content` lacks the RPG Maker header.
/// - [`Error::UnexpectedEOF`]  if the data ends unexpectedly.
/// - [`Error::InvalidContent`]  if no key can be derived, e.g. an M4A with no box boundary.
pub fn decrypt_in_place(file_content: &mut [u8], file_type: FileType) -> Result<&[u8], Error> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_content(file_content, file_type)?;
    decrypter.decrypt_in_place(file_content)
}

/// Encrypts file content with a key string and a temporary [`Decrypter`] instance.
///
/// Wrapper around [`Decrypter::encrypt`]. Copies the contents and returns the encrypted [`Vec<u8>`], which includes
/// the RPG Maker header (`RPGM_HEADER`). Use [`encrypt_in_place`] to avoid the copy.
///
/// # Errors
///
/// - [`Error::InvalidKeyLength`] - if key's length is not 32 bytes.
/// - [`Error::InvalidKey`] - if key contains anything but hexadecimal digits.
/// - [`Error::UnexpectedEOF`] - if `file_content` is empty.
#[cfg(feature = "alloc")]
pub fn encrypt(file_content: &[u8], key: &str) -> Result<Vec<u8>, Error> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(key)?;
    decrypter.encrypt(file_content)
}

/// Encrypts file content in place with a key string and a temporary [`Decrypter`] instance.
///
/// Wrapper around [`Decrypter::encrypt_in_place`]. Produces *only* the encrypted payload: the RPG Maker header is
/// **not** added, so prepend it yourself for a complete `.rpgmvp`, `.rpgmvo`, or `.rpgmvm` file.
/// To keep the input, use `encrypt`.
///
/// # Errors
///
/// - [`Error::InvalidKeyLength`] - if key's length is not 32 bytes.
/// - [`Error::InvalidKey`] - if key contains anything but hexadecimal digits.
pub fn encrypt_in_place(file_content: &mut [u8], key: &str) -> Result<(), Error> {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(key)?;
    decrypter.encrypt_in_place(file_content)
}
