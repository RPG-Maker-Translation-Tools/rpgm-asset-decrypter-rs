import assert from "node:assert/strict";
import wasm from "../pkg-node/rpgmasd_wasm.js";

const { Decrypter, FileType, defaultKey, fileTypeFromExtension } = wasm;

assert.equal(fileTypeFromExtension(".rpgmvp"), FileType.Png);
const plain = Uint8Array.from({ length: 32 }, (_, index) => index);
const decrypter = new Decrypter();
decrypter.setKeyFromStr(defaultKey());
assert.deepEqual(decrypter.decrypt(decrypter.encrypt(plain)), plain);
decrypter.free();
