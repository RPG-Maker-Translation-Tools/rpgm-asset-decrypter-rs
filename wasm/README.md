# rpgmasd-wasm

WebAssembly bindings for [`rpgm-asset-decrypter-lib`](..).

## Installation

For browsers, extract `rpgmasd-wasm.tar.gz` from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest) into `wasm/pkg/`. To build either target from the repository root, use [wasm-pack](https://github.com/wasm-bindgen/wasm-pack).

```sh
wasm-pack build wasm --release --target web
wasm-pack build wasm --release --target nodejs --out-dir pkg-node
```

Serve the web build over HTTP and await its default initializer once before calling the API. The Node.js build initializes on import.

## Getting started

- [Browser](examples/index.html) - Recover a PNG and convert it for a project with an empty key. Run `python -m http.server --bind 127.0.0.1 --directory wasm` and open [the example](http://127.0.0.1:8000/examples/).
- [Node.js](examples/node.mjs) - Write the PNG and converted asset to separate files. Run `node wasm/examples/node.mjs image.rpgmvp image.png converted.rpgmvp`.

## API

`fileTypeFromExtension(extension)` selects `FileType.Png`, `FileType.Ogg` or `FileType.M4a`. `validateContent(fileContent, fileType)` throws on invalid content.

- `decryptAsset(fileContent, fileType)` infers the key and returns plaintext bytes. `encryptAsset(fileContent, key)` returns a complete prefixed asset. Both take and return `Uint8Array`. `defaultKey()` returns the hex key for an empty project key.
- For multiple assets, create `new Decrypter()`. Call `setKeyFromStr(key)` or `setKeyFromContent(fileContent, fileType)`. The latter also returns the inferred key. `key()` returns `undefined` until a key is set.
- `decrypt(fileContent)` and `encrypt(fileContent)` use the stored key. For streaming, handle the 16-byte file header separately and use the copy returned by `xorHeader(buffer)` for the first payload block. Copy the remaining bytes unchanged.

Failures throw an `Error` whose `name` is a `RpgmasdErrorName` such as `KeyNotSet`, `InvalidHeader` or `UnexpectedEOF`.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
