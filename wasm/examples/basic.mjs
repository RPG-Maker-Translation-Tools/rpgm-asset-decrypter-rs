import { readFile, writeFile } from "node:fs/promises";
import api from "../pkg-node/rpgmasd_wasm.js";

const [source, png, output] = process.argv.slice(2);
if (!output) throw new Error("Usage: node basic.mjs image.rpgmvp image.png converted.rpgmvp");

const asset = await readFile(source);
api.validateContent(asset, api.FileType.Png);
const plain = api.decryptAsset(asset, api.FileType.Png);
await writeFile(png, plain, { flag: "wx" });

const project = new api.Decrypter();
project.setKeyFromStr(api.defaultKey());
const converted = project.encrypt(plain);
project.free();
await writeFile(output, converted, { flag: "wx" });
