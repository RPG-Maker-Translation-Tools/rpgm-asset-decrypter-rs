# CLI tests

[`cli.rs`](cli.rs) runs the built `rpgmasd` binary and checks only what the CLI does itself: arguments, extension dispatch, output naming, skip and overwrite rules, `System.json` parsing, messages and exit codes. The library tests cover the cipher and key derivation.

```sh
cargo test -p rpgmasd
```
