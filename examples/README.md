# Examples

Run from the repository root.

## [`basic.rs`](basic.rs)

Recover a PNG from an encrypted asset and encrypt it again for a project with an empty key. Existing files are not overwritten.

```sh
cargo run --example basic -- image.rpgmvp image.png converted.rpgmvp
```
