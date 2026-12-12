# rpgm-asset-decrypter-rs

> [!IMPORTANT] **CLI was permanently moved to a [subdirectory](cli/).**

**BLAZINGLY** 🔥 fast and tiny library for decrypting and encrypting RPG Maker MV/MZ `rpgmvp`/`png_`, `rpgmvo`/`ogg_` and `rpgmvm`/`m4a_` assets.

A Rust rewrite of Petschko's [RPG-Maker-MV-Decrypter](https://gitlab.com/Petschko/RPG-Maker-MV-Decrypter). Unlike it, this crate also extracts the key from `ogg_` and `m4a_` files and works in `no_std` environments.

And since it's implemented in Rust 🦀🦀🦀, it's also very tiny, clean, and performant.

Used in the [rpgm-asset-decrypter-rs](cli/) CLI.

Ports:

- [C API](capi/README.md) ([C17 example](capi/README.md#getting-started)).
- [WASM](wasm/README.md) ([browser and Node.js examples](wasm/README.md#getting-started)).
- [Python](python/README.md) ([Python 3.10 example](python/README.md#getting-started)).

## Installation

Requires Rust 1.85 or newer.

```bash
cargo add rpgm-asset-decrypter-lib
```

## Usage

### Recover a PNG without a project key

The encrypted extension identifies the asset type. The returned slice starts after the 16-byte RPG Maker header.

```rust no_run
use rpgm_asset_decrypter_lib::{decrypt_in_place, FileType};
use std::fs::{read, write};

# fn main() {
let mut buf = read("./image.rpgmvp").unwrap();
let kind = FileType::try_from(".rpgmvp").unwrap();
let decrypted = decrypt_in_place(&mut buf, kind).unwrap();

write("./image.png", decrypted).unwrap();
# }
```

### Encrypt an edited image for the game

Use `encryptionKey` from the game's `System.json`. The example uses `DEFAULT_KEY` for a project with an empty key. The allocating `encrypt` method writes a complete asset including its header.

```rust no_run
# #[cfg(feature = "alloc")]
# {
use rpgm_asset_decrypter_lib::{Decrypter, DEFAULT_KEY};
use std::fs::{read, write};

let mut decrypter = Decrypter::new();
decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

let buf = read("./image.png").unwrap();
let encrypted = decrypter.encrypt(&buf).unwrap();

write("./edited.rpgmvp", encrypted).unwrap();
# }
```

A known key can also decrypt other files from the same project. Check the result because a wrong key can produce garbage. For exact M4A recovery, use the project key or derive it from a PNG or Ogg file from the same game. M4A key recovery guesses bytes 8 through 15.

To derive a key with `set_key_from_content`, supply 32 bytes for PNG, the first two complete pages for Ogg, or the box after `ftyp` for M4A. Validate the whole encrypted file with `validate_content` if the type is uncertain.

For other operations, see the [Rust API reference](https://docs.rs/rpgm-asset-decrypter-lib/).

## Features

- `default` - enables `std`. Disable default features for `no_std`.
- `alloc` - enables the `Vec`-returning `encrypt`/`decrypt` functions and methods (implied by `std`).
- `std` - implies `alloc`; adds the `TryFrom<&OsStr>` conversion for `FileType`.
- `serde` - serialization for `Error`.

## Support

[Me](https://github.com/savannstm), the maintainer of this project, is a poor college student from Eastern Europe.

If you could, please consider supporting us through:

- [Boosty](https://boosty.to/mcdeimos) (has lower fees)
- [Ko-fi](https://ko-fi.com/savannstm)

Even if you don't, we will still continue working on the project anyways.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
