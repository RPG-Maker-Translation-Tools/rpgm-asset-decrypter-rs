# rpgmasd-wasm

WebAssembly bindings for [`rpgm-asset-decrypter-lib`](..).

## Installation

For browsers, extract `rpgmasd-web-wasm32-unknown-unknown.tar.gz` from [Releases](https://github.com/RPG-Maker-Translation-Tools/rpgm-asset-decrypter-rs/releases/latest) into `wasm/pkg/`. To build either target from the repository root, use [wasm-pack](https://github.com/wasm-bindgen/wasm-pack).

```sh
wasm-pack build wasm --release --target web
wasm-pack build wasm --release --target nodejs --out-dir pkg-node
```

Serve the web build over HTTP and await its default initializer once before calling the API. The Node.js build initializes on import.

## Usage

- [Browser](examples/index.html) - Recover a PNG and convert it for a project with an empty key. Run `python -m http.server --bind 127.0.0.1 --directory wasm` and open [the example](http://127.0.0.1:8000/examples/).
- [Node.js](examples/basic.mjs) - Write the PNG and converted asset to separate files. Run `node wasm/examples/basic.mjs image.rpgmvp image.png converted.rpgmvp`.

See the [examples](examples/README.md) and [tests](tests/README.md) for commands and required inputs.

### Recover and re-encrypt an asset

`validateContent` checks the input against its `FileType`. `decryptAsset` and `Decrypter.encrypt` each return a new `Uint8Array`. Set the project key before encrypting. A thrown error's `name` identifies the failure.

### Choose a key

Use `setKeyFromStr` for the project key or `setKeyFromContent` to derive one from an asset. For an empty key use `defaultKey()`. See the [PNG round trip](examples/basic.mjs).

M4A recovery guesses bytes 8 through 15. For exact recovery, supply the project key or derive it from a PNG or Ogg file from the same game.

The API is documented on its declarations in the generated `rpgmasd_wasm.d.ts`.

## License

Licensed under [WTFPL](https://www.wtfpl.net/).
