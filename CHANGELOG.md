## [6.2.0] Unreleased

### Added

- Added `validate_content_prefix(prefix, total_len, file_type)` so callers can validate M4A files without reading the entire file into memory.

### Changed

- CLI: Keyless `decrypt` and `extract-key` now validate content before deriving keys.

### Fixed

- CLI: Subdirectories whose names end in a supported asset extension are ignored instead of failing the run.

### WASM

- `validateContent` catches invalid `fileContent` arguments.
- `validateContent` copies only the validated prefix for all formats (including M4A).
- Key recovery copies only the required prefix for PNG and M4A.
- JS allocation and copy calls now use `catch` so JS exceptions cannot lock `Decrypter`.

### C API

- Callers must synchronize allocator registration and panic handler changes with library use.
- Added `rpgmasd_set_allocator(alloc, free)` in both builds. Caller-owned buffer operations still need no allocator.
- Added `rpgmasd_validate_content`.
- `rpgmasd_set_panic_handler` now accepts `NULL` to restore the default panic behavior.

### Python

- `validate_content` avoids copying full mutable buffers for all formats (including M4A).
- `Decrypter.encrypt`/`decrypt` check for a set key before copying the input.

## 6.1.0

- Added `rpgmasd_set_panic_handler`. The `no_std` C API no longer hardcodes CPU traps on panic; without a handler, it aborts on hosted targets and spins on bare metal.
- `Decrypter::xor_header` (C: `rpgmasd_decrypter_xor_header`, WASM: `Decrypter.xorHeader`) XORs up to the first 16 bytes of a payload chunk for streaming.
- Raised the minimum Rust version to 1.85.
- Added Python bindings.
- The installed `pkg-config` file supports `#include <rpgmasd/rpgmasd.h>` under custom prefixes.

## 6.0.0

### Breaking

- `Decrypter` no longer derives or caches keys while decrypting. `Decrypter::decrypt` and `decrypt_in_place` use the key you set, take only the file content and replace `decrypt_keyed` and `decrypt_in_place_keyed`. The free `decrypt` and `decrypt_in_place` functions derive the key from each file.
- C `rpgmasd_decrypter_decrypt_in_place` now uses the set key and takes no `file_type`; it replaces `rpgmasd_decrypter_decrypt_in_place_keyed`. Use `rpgmasd_decrypt_asset_in_place` to derive the key from the file. `RPGMASD_DECRYPTER_SIZE` is now 49.
- WASM `Decrypter.decrypt(fileContent)` now uses the set key and replaces `decryptKeyed`. Use `decryptAsset` to derive the key from the file.
- Removed `Error::KeyMismatch` (and `RPGMASD_STATUS_KEY_MISMATCH` / `"KeyMismatch"`). A key is not checked against the file it decrypts.
- C status numbers after the removed one have shifted: `RPGMASD_STATUS_INVALID_CONTENT` is now 9, `RPGMASD_STATUS_BUFFER_TOO_SMALL` 10 and `RPGMASD_STATUS_UNKNOWN` 11.
- `Decrypter::set_key_from_file` is renamed `set_key_from_content`. The C function is `rpgmasd_decrypter_set_key_from_content` and the WASM method is `setKeyFromContent`. `set_key_from_file_with_len` is removed.
- Key recovery no longer validates. `set_key_from_content`, `decrypt`, `decrypt_in_place` and WASM `decryptAsset` no longer return `InvalidContent` for a file of the wrong type. Call `validate_content` on the whole file to check it. The C API has no validator.
- Encryption no longer checks the content, so any bytes are encrypted. `encrypt` and `encrypt_in_place` lose their `file_type` argument (`encryptAsset` and `Decrypter.encrypt` in WASM too, and `rpgmasd_decrypter_encrypt_in_place`, `rpgmasd_decrypter_encrypt_into` and `rpgmasd_encrypt_asset_in_place` in C). They no longer return `InvalidContent`, `UnexpectedEOF` or `InvalidFileType`.

### Added

- `validate_content(file_content, file_type)` checks the plaintext fields that key recovery skips: the PNG IHDR fields, the Ogg page fields, and the M4A box after `ftyp`. WASM exports it as `validateContent`.
- Releases attach prebuilt C libraries (shared and static, `-O2 -g`) for Linux x86_64 and Windows x86_64 MSVC, with the header, and the WASM package.

### Fixed

- M4A key recovery accepts all-zero compatible brands, as found in iTunes files.
- `validate_content` rejects an M4A whose box after `ftyp` has no printable name with `InvalidContent`, so a PNG is no longer accepted as M4A.
- The `serde` feature no longer enables `std`, so it works in `no_std` builds.

### Changed

- Parsing a `FileType` from an extension now accepts an optional leading dot (such as `".rpgmvp"`), matching WASM's `fileTypeFromExtension`.
- `validate_content` checks that the first Ogg page has sequence number 0 and shares the second page's upper 16 serial bits, rejecting mismatched streams with `InvalidContent`.
- M4A key recovery needs only the bytes up to the box after `ftyp`, at most 288 bytes. PNG key recovery needs 32 bytes.

### Removed

- Dropped the `thiserror` dependency in favor of `core::error::Error`.

### C

- All buffer-taking functions now reject `data_len > PTRDIFF_MAX` (`isize::MAX`) with `RPGMASD_STATUS_BUFFER_TOO_SMALL` instead of triggering slice UB.
- `rpgmasd_decrypter_encrypt_into` now validates the key and plain magic bytes before writing `out_len` or touching `out`, and bare-metal (`target_os = "none"`) `no_std` builds no longer reference `abort`.
- Dropped the unused `<stdbool.h>` include from `rpgmasd.h` and stopped pulling `rpgm-asset-decrypter-lib/std` into `rpgmasd-capi`.

### WASM

- Invalid `fileType` values passed from JavaScript now throw an `Error` with `name = "InvalidFileType"` cleanly instead of coercing to `FileType.Png` or leaking WebAssembly memory and locking `Decrypter`.
- `decrypt`, `encrypt`, `decryptAsset`, and `encryptAsset` now copy directly into a JS `Uint8Array` without shifting the asset buffer in WebAssembly memory.
- `Decrypter.decrypt`, `Decrypter.encrypt`, `encryptAsset`, `decryptAsset` and `setKeyFromFile` no longer copy the whole file into WebAssembly memory.

## 5.0.0

- **Breaking:** `FileType` variants are renamed to `Png`, `Ogg` and `M4a`.
- **Breaking:** `encrypt` and `encrypt_in_place` now take a `FileType` as their second argument, and the data is checked against it.
- **Breaking:** `FileType` and `Error` are now `#[non_exhaustive]`.
- **Breaking:** `DECRYPTED_ASSETS_EXTS` is renamed to `DECRYPTED_ASSET_EXTS`.
- **Breaking:** Converting a string to a `FileType` now fails with `Error::UnsupportedExtension` instead of a string error.
- Decrypting a file encrypted with a different key than the decrypter's now returns `KeyMismatch` instead of corrupt output.
- Encrypting data that doesn't look like its declared file type now fails with `InvalidContent`.
- Parsing a `FileType` from an extension now ignores case, so `RPGMVP` is accepted.
- Added `decrypt_keyed` and `decrypt_in_place_keyed`, which take `&self`, so a keyed decrypter can be shared between threads.
- Added `decrypted_extension` and `encrypted_extension` to `FileType`.
- `key()` now always returns lowercase hex, even if the key was set in uppercase.
- The free `decrypt_in_place` function now returns the decrypted data as a slice.
- The minimum supported Rust version is now 1.81, up from 1.77.
- Fixed: a key derived from an M4A file could corrupt PNG and OGG files decrypted after it with the same `Decrypter`. Those files now derive their own key, and the `*_keyed` methods return `KeyMismatch` for them.
- Deriving a key from an M4A file now fails with `InvalidContent` when no box follows the type box, instead of assuming a 28-byte header.
- Keyed PNG decryption verifies the complete fixed header, and Ogg key recovery rejects incomplete first or second pages.
- M4A key recovery recognizes the first box after the compatible brands, including boxes with unfamiliar names.
- C encryption accepts uninitialized output buffers safely.
- WebAssembly decryption uses one asset-sized buffer inside WebAssembly.
