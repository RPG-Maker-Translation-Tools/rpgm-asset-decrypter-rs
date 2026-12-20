# WebAssembly examples

Run from the repository root.

## [`index.html`](index.html)

Recover a PNG in the browser and convert it for a project with an empty key. Open <http://127.0.0.1:8000/examples/> after:

```sh
wasm-pack build wasm --release --target web
python -m http.server --bind 127.0.0.1 --directory wasm
```

## [`basic.mjs`](basic.mjs)

Write the PNG and the converted asset to separate files.

```sh
wasm-pack build wasm --release --target nodejs --out-dir pkg-node
node wasm/examples/basic.mjs image.rpgmvp image.png converted.rpgmvp
```
