# WebAssembly tests

Run from the repository root.

| Test | What it checks | Run |
| --- | --- | --- |
| [`node.rs`](node.rs) | The [shared suite](common/mod.rs) under Node.js. | `wasm-pack test --node wasm` |
| [`browser.rs`](browser.rs) | The [shared suite](common/mod.rs) in a browser. | `wasm-pack test --headless --chrome wasm` |
| [`node.mjs`](node.mjs) | The generated Node.js package round-trips an asset. | See below |

```sh
wasm-pack build wasm --release --target nodejs --out-dir pkg-node
node wasm/tests/node.mjs
```
