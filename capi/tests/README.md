# C API tests

Run from the repository root.

| Test | What it checks | Run |
| --- | --- | --- |
| [`c_api.c`](c_api.c) | The installed header matches the ABI, from C. | See below |
| [`differential.rs`](differential.rs) | The C ABI and the Rust API agree on every input, and both match the format. | `cargo test -p rpgmasd-capi --test differential` |
| [`ffi_errors.rs`](ffi_errors.rs) | Null pointers, short buffers, unknown file types and keys that don't fit. | `cargo test -p rpgmasd-capi --test ffi_errors` |

`c_api.c` is built against the `cargo-c` install.

```sh
cargo cinstall -p rpgmasd-capi --prefix="$PWD/target/capi-install" --libdir="$PWD/target/capi-install/lib"
export PKG_CONFIG_PATH="$PWD/target/capi-install/lib/pkgconfig"
cc -std=c11 $(pkg-config --cflags rpgmasd) capi/tests/c_api.c $(pkg-config --libs rpgmasd) -o target/c_api
LD_LIBRARY_PATH=target/capi-install/lib ./target/c_api
```
