# rpgm-asset-decrypter-rs

**BLAZINGLY** 🔥 fast and tiny library for decrypting and encrypting RPG Maker MV/MZ `rpgmvp`/`png_`, `rpgmvo`/`ogg_` and `rpgmvm`/`m4a_` assets. It's implemented in Rust 🦀🦀🦀.

A Rust rewrite of Petschko's [RPG-Maker-MV-Decrypter](https://gitlab.com/Petschko/RPG-Maker-MV-Decrypter). Unlike it, this crate also extracts the key from `ogg_` and `m4a_` files and works in `no_std` environments. If you just want to use it on a game, use:

- [Command line interface](./cli/README.md)
- [RPGMDec GUI](https://github.com/RPG-Maker-Translation-Tools/rpgmdec) - quick and small GUI tool to encrypt or decrypt assets.
- [RPGMTranslate GUI](https://github.com/RPG-Maker-Translation-Tools/rpgmtranslate-qt) - full-blown RPG Maker translation tool.

Ports:

- [C API](capi/README.md) ([C17 example](capi/README.md#usage)).
- [WASM](wasm/README.md) ([browser and Node.js examples](wasm/README.md#usage)).
- [Python](python/README.md) ([Python 3.10 example](python/README.md#usage)).

## Releases

Download the Windows or Linux bundle from [Releases](https://github.com/rpg-maker-translation-tools/rpgm-asset-decrypter-rs/releases).

## Installation

Requires Rust 1.85 or newer.

```bash
cargo add rpgm-asset-decrypter-lib
```

### Features

| Feature | Gives you |
| --- | --- |
| _(none)_ | In-place decryption and encryption on caller-owned buffers. `no_std`, no allocator. |
| `alloc` | The `Vec`-returning `encrypt`/`decrypt` functions and methods. |
| `std` _(default)_ | `alloc` plus `TryFrom<&OsStr>` for `FileType`. |

## Usage

### Recover a PNG and encrypt it again

The encrypted extension identifies the asset type, and decryption needs no project key. The returned slice starts after the 16-byte RPG Maker header. To encrypt, use `encryptionKey` from the game's `System.json`, or `DEFAULT_KEY` for a project with an empty key.

```rust,no_run
use rpgm_asset_decrypter_lib::{decrypt_in_place, encrypt, FileType, DEFAULT_KEY};
use std::fs::{read, write};

let mut buf = read("image.rpgmvp").unwrap();
let kind = FileType::try_from(".rpgmvp").unwrap();
let png = decrypt_in_place(&mut buf, kind).unwrap();
write("image.png", png).unwrap();

// The allocating `encrypt` writes a complete asset, header included.
write("converted.rpgmvp", encrypt(png, DEFAULT_KEY).unwrap()).unwrap();
```

### Examples and tests

- [Examples guide](./examples/README.md)
- [Test guide](./tests/README.md)

### Keys

A known key decrypts every file of the same project. Check the result, because a wrong key can produce garbage.

To derive a key with `set_key_from_content`, supply 32 bytes for PNG, the first two complete pages for Ogg, or the box after `ftyp` for M4A. Validate the whole encrypted file with `validate_content` if the type is uncertain.

### M4A

M4A key recovery guesses bytes 8 through 15. For exact M4A recovery, use the project key or derive it from a PNG or Ogg file from the same game.

## Support

[Me](https://github.com/savannstm), the maintainer of this project, is a poor college student from Eastern Europe.

If you could, please consider supporting us through:

- [Boosty](https://boosty.to/mcdeimos) (has lower fees)
- [Ko-fi](https://ko-fi.com/savannstm)

Even if you don't, we will still continue working on the project anyways.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
