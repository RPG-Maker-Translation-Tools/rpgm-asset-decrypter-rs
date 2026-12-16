# rpgmasd

Python bindings for [`rpgm-asset-decrypter-lib`](..), imported as `rpgmasd`.

## Installation

Download the wheel for your platform (`rpgmasd-<version>-cp310-abi3-<platform>.whl`) from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest) and run `python -m pip install <wheel>`. Wheels support GIL-enabled CPython 3.10+ on x86-64 Windows and x86-64 Linux with glibc 2.28+ or musl 1.2+.

To install from source, you need maturin 1.16+. The Python profiles enable panic unwinding.

```sh
maturin develop -m python/Cargo.toml --profile python-dev
python -m unittest discover -s python/tests
```

## Usage

[`basic.py`](examples/basic.py) - Recover a PNG and re-encrypt it for a project with an empty key.

From the repository root, run `python python/examples/basic.py image.rpgmvp image.png converted.rpgmvp`.

See the [examples](examples/README.md) and [tests](tests/README.md) for commands and required inputs.

### Recover and re-encrypt an asset

`validate_content` checks the input against its `FileType`. `decrypt` returns plaintext bytes. Set the project key with `Decrypter.set_key_from_str` before calling `encrypt`. Catch `RpgmasdError` for asset errors.

### Choose a key

Use `set_key_from_content` to derive a key from an encrypted asset. See the [PNG round trip](examples/basic.py).

M4A recovery guesses bytes 8 through 15. For exact recovery, supply the project key or derive it from a PNG or Ogg file from the same game.

The API is documented on its declarations in [`__init__.pyi`](bindings/rpgmasd/__init__.pyi).

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
