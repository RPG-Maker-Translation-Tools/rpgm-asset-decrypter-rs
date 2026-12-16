# rpgmasd-capi

C bindings for [`rpgm-asset-decrypter-lib`](..).

## Installation

Download the `std` or `nostd` archive for your platform (`rpgmasd-<target>-<std|nostd>.tar.gz`) from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest), or install from the repository root with [cargo-c](https://github.com/lu-zero/cargo-c).

```sh
cargo cinstall --release -p rpgmasd-capi --prefix=/usr/local
```

## Usage

[`basic.c`](examples/basic.c) - Recover a PNG and re-encrypt it for a project with an empty key.

From `capi/` with the installed library on the search path, compile and run the C17 application.

```sh
cc -std=c17 examples/basic.c $(pkg-config --cflags --libs rpgmasd) -o basic
./basic image.rpgmvp image.png converted.rpgmvp
```

See the [examples](examples/README.md) and [tests](tests/README.md) for commands and required inputs.

### Recover and re-encrypt an asset

Check `rpgmasd_validate_content` before calling `rpgmasd_decrypt_asset_in_place`. Both return `RpgmasdStatus`. On success the plaintext starts at `RPGMASD_HEADER_LENGTH` in the original buffer. Pass only that payload to `rpgmasd_encrypt_asset_in_place`. Prepend the header from `rpgmasd_header` when writing a new asset.

### Choose a key

Use the project key from `System.json`, or `rpgmasd_default_key` for an empty key. See the [PNG round trip](examples/basic.c).

M4A recovery guesses bytes 8 through 15. For exact recovery, supply the project key or derive it from a PNG or Ogg file from the same game.

### Runtime callbacks

Build with `cargo build --release --no-default-features -p rpgmasd-capi`. The library uses caller-provided buffers and needs no allocator. For targets without prebuilt `core`, use nightly with `rust-src` and add `-Zbuild-std=core --target <triple>`.

Call `rpgmasd_set_allocator(host_alloc, host_free)` before any other library call to use a custom allocator in either build. It returns `true` once and `false` for a missing callback or repeated registration. With `std`, the system allocator is the default. Serialize registration and finish it before any thread uses the Rust global allocator. No allocations may be outstanding. Both callbacks must remain valid for the life of the process, work on every calling thread and never unwind or reenter the library.

- `uint8_t *host_alloc(size_t size, size_t align)` (`RpgmasdAllocFn`) returns at least `size` writable bytes aligned to `align`, or `NULL` on failure. Live allocations must not overlap.
- `void host_free(uint8_t *ptr, size_t size, size_t align)` (`RpgmasdFreeFn`) receives the original pointer, size and alignment.

With `std`, `rpgmasd_set_panic_handler` does nothing. Without `std`, pass a `void host_panic(void)` callback (`RpgmasdPanicFn`) or `NULL` to restore the default. Synchronize handler changes with all library calls and other handler changes. Handlers must remain valid for the life of the process and never return, unwind or reenter the library. The default calls `abort()` on hosted targets and spins on bare metal (`target_os = "none"`).

The API is documented on its declarations in the `rpgmasd/rpgmasd.h` header.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
