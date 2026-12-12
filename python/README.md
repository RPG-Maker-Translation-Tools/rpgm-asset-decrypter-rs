# rpgmasd

Python bindings for [`rpgm-asset-decrypter-lib`](..), imported as `rpgmasd`.

## Installation

Download the wheel for your platform (`rpgmasd-<version>-cp310-abi3-<platform>.whl`, where `<platform>` is `win_amd64` or `manylinux_2_17_x86_64.manylinux2014_x86_64`) from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest) and run `python -m pip install <wheel>`. Wheels support GIL-enabled CPython 3.10+ on x86-64 Windows and x86-64 Linux with glibc 2.17+. Releases also include the source distribution (`rpgmasd-<version>.tar.gz`).

To install from source, use Rust 1.85+, a native linker and maturin 1.16+ in an active virtual environment. The Python profiles enable panic unwinding. Run these commands from the repository root.

```sh
maturin develop -m python/Cargo.toml --profile python-dev
python -m unittest discover -s python/tests
```

## Getting started

[`basic.py`](examples/basic.py) - Recover a PNG and re-encrypt it for a project with an empty key.

From the repository root, run `python python/examples/basic.py image.rpgmvp image.png converted.rpgmvp`.

## API

`FileType.from_extension(extension)` selects `FileType.Png`, `FileType.Ogg` or `FileType.M4a`. Use `is_png`, `is_ogg`, `is_m4a`, `decrypted_extension()` and `encrypted_extension(mz)` to inspect the format. `check_plain` checks plaintext and `validate_content(file_content, file_type)` checks encrypted content.

`ENCRYPTED_ASSET_EXTS` and `DECRYPTED_ASSET_EXTS` group the supported extensions. For individual formats use `PNG_EXT`, `OGG_EXT` and `M4A_EXT` or their `MV_` and `MZ_` variants. `HEADER_LENGTH`, `KEY_LENGTH` and `KEY_STR_LENGTH` give the header size, binary key size and hex character count.

- `decrypt(file_content, file_type)` derives a key and returns plaintext bytes. `encrypt(file_content, key)` returns bytes including `RPGM_HEADER`. `DEFAULT_KEY` is the key for an empty project key.
- `decrypt_in_place` returns a `memoryview` over the plaintext after the header. `encrypt_in_place` transforms a writable payload without adding the header and returns `None`.
- `Decrypter()` retains a key across calls. `key` starts as `None`. `set_key_from_str` accepts hex and `set_key_from_content` returns the inferred key. The same four operations then take only the file buffer. `xor_header` transforms the start of a payload in place.

Catch `RpgmasdError` and inspect `code`, or catch `KeyNotSetError`, `InvalidKeyLengthError`, `InvalidKeyError`, `InvalidHeaderError`, `UnexpectedEOFError`, `InvalidContentError` or `UnsupportedExtensionError`.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
