# Tests

Run from the repository root. The bundled assets in `assets/` are all the tests need.

```sh
cargo test -p rpgm-asset-decrypter-lib --all-features
```

Add `--test <name>` to run one suite.

| Suite | What it checks |
| --- | --- |
| [`test`](test.rs) | Decryption of the MV and MZ assets, and regressions for bugs found by fuzzing. |
| [`fixtures`](fixtures.rs) | Variants made by [`generate.ts`](assets/variants/generate.ts) with an independent encryptor. |
| [`properties`](properties.rs) | Round trips, key recovery and arbitrary input on generated data. |
