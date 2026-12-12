## 6.1.0 [Unreleased]

## 6.0.0

- `encrypt` no longer checks the input, so any bytes are encrypted, as in rpgm-asset-decrypter-lib 6.0.0. Before, a file too short or of the wrong type was an error.
- Removed the `mimalloc` feature. The system allocator is used.
- Release binaries are no longer compressed with UPX, which some antivirus programs flag.
- `--force` is renamed to `--overwrite`. `--force` still works as an alias.
- `extract-key` refuses M4A files, since their key is guessed and can differ from the project key.
- Two input files whose outputs have the same name, ignoring case, are now an error on every platform. Before, with `--overwrite`, one silently replaced the other, and case was only compared on Windows and macOS.
- `encrypt` now skips existing output files, as `decrypt` does, unless `--overwrite` is given. Before, it replaced them silently.
- A failed write during `encrypt` now removes the partial output file.

## 5.0.0

- **Breaking:** Decrypt now skips files whose output already exists. Add `--force` to overwrite them.
- Files in the input directory that can't be read are now reported as failures instead of being silently skipped.
- A mistyped input directory now fails before an empty output folder is created.

### From rpgm-asset-decrypter-lib v5.0.0

- **Breaking:** `FileType` variants are renamed to `Png`, `Ogg` and `M4a`. Update the names in your code.
- **Breaking:** `encrypt` and `encrypt_in_place` now take a `FileType` as their second argument, and the data is checked against it.
- **Breaking:** `FileType` and `Error` are now `#[non_exhaustive]`. Add a wildcard arm to `match` statements on them.
- **Breaking:** `DECRYPTED_ASSETS_EXTS` is renamed to `DECRYPTED_ASSET_EXTS`.
- **Breaking:** Converting a string to a `FileType` now fails with `Error::UnsupportedExtension` instead of a string error.
- Decrypting a file encrypted with a different key than the decrypter's now returns `KeyMismatch` instead of corrupt output.
- Encrypting data that doesn't look like its declared file type now fails with `InvalidContent`.
- Parsing a `FileType` from an extension now ignores case, so `RPGMVP` is accepted.
- Added `decrypt_keyed` and `decrypt_in_place_keyed`, which take `&self`, so a keyed decrypter can be shared between threads.
- Added `decrypted_extension` and `encrypted_extension` to `FileType`.
- `key()` now always returns lowercase hex, even if the key was set in uppercase.
- The free `decrypt_in_place` function now returns the decrypted data as a slice.
