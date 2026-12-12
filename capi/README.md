# rpgmasd-capi

C bindings for [`rpgm-asset-decrypter-lib`](..).

## Installation

Download the `std` or `nostd` archive for your platform (`rpgmasd-<target>-<std|nostd>.tar.gz`) from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest), or install from the repository root with [cargo-c](https://github.com/lu-zero/cargo-c).

```sh
cargo cinstall --release -p rpgmasd-capi --prefix=/usr/local
```

## Getting started

[`basic.c`](examples/basic.c) - Recover a PNG and re-encrypt it for a project with an empty key.

From `capi/` with the installed library on the search path, compile and run the C17 application.

```sh
cc -std=c17 examples/basic.c $(pkg-config --cflags --libs rpgmasd) -o basic
./basic image.rpgmvp image.png converted.rpgmvp
```

### no_std

Build with `cargo build --release --no-default-features -p rpgmasd-capi`. The library uses caller-provided buffers and needs no allocator. For targets without prebuilt `core`, use nightly with `rust-src` and add `-Zbuild-std=core --target <triple>`.

Optionally call `rpgmasd_set_panic_handler(host_panic)` once before any other library call. `void host_panic(void)` (`RpgmasdPanicFn`) runs on every panic and must never return or unwind. Without it, panics call `abort()` on hosted targets and spin on bare metal (`target_os = "none"`), so hosted targets must provide `abort()`.

## API

Check `RpgmasdStatus` against `RPGMASD_STATUS_OK`. File types are `RPGMASD_FILE_TYPE_PNG`, `RPGMASD_FILE_TYPE_OGG` and `RPGMASD_FILE_TYPE_M4A`.

| Functions | Behavior |
| --- | --- |
| `rpgmasd_decrypter_size`, `rpgmasd_decrypter_align` | Query the size and alignment of caller-owned `RpgmasdDecrypter` storage. |
| `rpgmasd_header` | Write the 16-byte RPG Maker prefix. |
| `rpgmasd_decrypter_init` | Initialize a decrypter without a key. |
| `rpgmasd_decrypter_key`, `rpgmasd_decrypter_set_key_from_str`, `rpgmasd_decrypter_set_key_from_content` | Read the current key, set a hex key or infer one from encrypted content and file type. Output strings need `RPGMASD_KEY_BUFFER_LENGTH` bytes including NUL. |
| `rpgmasd_decrypter_decrypt_in_place`, `rpgmasd_decrypter_encrypt_in_place` | With a stored key, decrypt after the 16-byte prefix or encrypt a raw payload without adding the prefix. A wrong key can produce garbage. |
| `rpgmasd_decrypter_xor_header` | Transform up to the first 16 payload bytes for chunked I/O. |
| `rpgmasd_decrypter_encrypt_into` | Write a complete prefixed asset to separate storage. On `RPGMASD_STATUS_BUFFER_TOO_SMALL`, the output length gives the required capacity. |
| `rpgmasd_decrypt_asset_in_place`, `rpgmasd_encrypt_asset_in_place` | One-shot operations derive the key for decryption or accept a project key for encryption. Decrypted bytes start at offset 16. Encryption produces only the payload. |
| `rpgmasd_default_key` | Get the NUL-terminated hex key for a project with an empty key. |

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
