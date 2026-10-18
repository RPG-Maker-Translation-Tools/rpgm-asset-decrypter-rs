# rpgm-asset-decrypter-rs

A CLI tool for decrypting/encrypting RPG Maker MV/MZ audio and image assets.

Supports `rpgmvp`/`png_`, `rpgmvo`/`ogg_`, `rpgmvm`/`m4a_` assets.

Built on [rpgm-asset-decrypter-lib](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-lib).

## Installation

Binaries are in **Releases**. They require **[x86-64-v2](https://en.wikipedia.org/wiki/X86-64#Microarchitecture_levels)** support.

## Usage

```bash
# Decrypt all files in a directory. No key needed: it is extracted from the files
# Not recursive: point `-i` at the directory holding the assets, and repeat for each subdirectory
# Files whose output already exists are skipped. Add `--force` to overwrite them
rpgmasd decrypt -i "./rpg-maker-mv-game/www/img/tilesets"

# Decrypt a single file. Output goes next to it, unless `--output-dir` is set
rpgmasd decrypt --file image.rpgmvp
rpgmasd decrypt --file audio.rpgmvo
rpgmasd decrypt --file audio.m4a_

# Extract the encryption key from an encrypted file or `System.json`
rpgmasd extract-key --file image.rpgmvp

# `encrypt` command requires `--engine` and `--key` arguments. It overwrites existing output files
rpgmasd encrypt --engine mv --key d41d8cd98f00b204e9800998ecf8427e -i "./images"
```

## GUI

Our [rpgmdec](https://github.com/RPG-Maker-Translation-Tools/rpgmdec) GUI provides the same asset decryption and encryption as `rpgmasd`, and also handles archives.

## Building

You need Rust `1.85`.

```bash
git clone https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs
cd rpgm-asset-decrypter-rs
cargo build --release
```

The binary is `target/release/rpgmasd` (`rpgmasd.exe` on Windows).

### Features

| Feature    | Default | Effect                                |
| ---------- | ------- | ------------------------------------- |
| `mimalloc` | yes     | Uses the mimalloc allocator.          |

Disable the default to use the system allocator:

```bash
cargo build --release --no-default-features
```

## Support

[Me](https://github.com/savannstm), the maintainer of this project, is a poor college student from Eastern Europe.

If you could, please consider supporting us through:

- [Boosty](https://boosty.to/mcdeimos) (has lower fees)
- [Ko-fi](https://ko-fi.com/savannstm)

Even if you don't, we will still continue working on the project anyways.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
