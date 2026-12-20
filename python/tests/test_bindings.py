import array
import copy
import gc
import importlib.metadata
import pickle
from pathlib import Path
import unittest

import rpgmasd as api


ASSETS = Path(__file__).resolve().parents[2] / "tests" / "assets" / "variants"
VARIANTS = [
    ("png-interlaced-palette", "rpgmvp", "png", api.FileType.Png, api.DEFAULT_KEY),
    ("png-rgba16", "png_", "png", api.FileType.Png, "00112233445566778899aabbccddeeff"),
    ("ogg-multipage", "ogg_", "ogg", api.FileType.Ogg, "0123456789abcdef0123456789abcdef"),
    ("m4a-moov-last", "rpgmvm", "m4a", api.FileType.M4a, api.DEFAULT_KEY),
    ("m4a-moov-first", "rpgmvm", "m4a", api.FileType.M4a, "a1b2c3d4e5f60718293a4b5c6d7e8f90"),
]


class Bindings(unittest.TestCase):
    def test_distribution(self):
        distribution = importlib.metadata.distribution("rpgmasd")
        files = {str(path) for path in distribution.files}
        self.assertIn("rpgmasd/__init__.pyi", files)
        self.assertIn("rpgmasd/py.typed", files)
        self.assertTrue(any(path.endswith("licenses/LICENSE.txt") for path in files))
        self.assertIn("rpgm-asset-decrypter-lib", distribution.read_text("METADATA"))

    def test_constants_and_types(self):
        self.assertEqual((api.HEADER_LENGTH, api.KEY_LENGTH, api.KEY_STR_LENGTH), (16, 16, 32))
        self.assertEqual(api.RPGM_HEADER, b"RPGMV\0\0\0\0\x03\x01\0\0\0\0\0")
        self.assertIsInstance(api.ENCRYPTED_ASSET_EXTS, tuple)
        for kind, ext, mv, mz in [
            (api.FileType.Png, api.PNG_EXT, api.MV_PNG_EXT, api.MZ_PNG_EXT),
            (api.FileType.Ogg, api.OGG_EXT, api.MV_OGG_EXT, api.MZ_OGG_EXT),
            (api.FileType.M4a, api.M4A_EXT, api.MV_M4A_EXT, api.MZ_M4A_EXT),
        ]:
            self.assertEqual(str(kind), ext)
            self.assertEqual(kind.decrypted_extension(), ext)
            self.assertEqual(kind.encrypted_extension(False), mv)
            self.assertEqual(kind.encrypted_extension(True), mz)
            self.assertIn(ext, api.DECRYPTED_ASSET_EXTS)
            for encrypted in (mv, mz):
                self.assertIn(encrypted, api.ENCRYPTED_ASSET_EXTS)
                parsed = api.FileType.from_extension("." + encrypted.upper())
                self.assertEqual(parsed, kind)
                self.assertEqual(hash(parsed), hash(kind))
            self.assertEqual([kind.is_png(), kind.is_ogg(), kind.is_m4a()].count(True), 1)

    def test_real_assets(self):
        for name, encrypted_ext, plain_ext, kind, key in VARIANTS:
            with self.subTest(name=name):
                encrypted = (ASSETS / f"{name}.{encrypted_ext}").read_bytes()
                plain = (ASSETS / f"{name}.{plain_ext}").read_bytes()
                decrypter = api.Decrypter()
                self.assertIsNone(decrypter.key)
                decrypter.set_key_from_str(key.upper())
                self.assertEqual(decrypter.key, key)
                self.assertEqual(decrypter.encrypt(plain), encrypted)
                self.assertEqual(api.encrypt(plain, key), encrypted)
                self.assertEqual(decrypter.decrypt(encrypted), plain)
                for source in (encrypted, bytearray(encrypted), memoryview(encrypted)):
                    api.validate_content(source, kind)
                    derived = api.decrypt(source, kind)
                    kind.check_plain(derived)
                    if kind == api.FileType.M4a:
                        self.assertEqual(derived[:8], plain[:8])
                        self.assertEqual(derived[16:], plain[16:])
                    else:
                        self.assertEqual(derived, plain)
                buffer = bytearray(encrypted)
                result = decrypter.decrypt_in_place(buffer)
                self.assertEqual(result, plain)
                self.assertEqual(buffer[:16], api.RPGM_HEADER)
                result[0] ^= 1
                self.assertEqual(buffer[16], plain[0] ^ 1)
                result.release()
                buffer = bytearray(encrypted)
                result = api.decrypt_in_place(memoryview(buffer), kind)
                self.assertEqual(result, api.decrypt(encrypted, kind))
                result.release()
                payload = bytearray(plain)
                self.assertIsNone(api.encrypt_in_place(payload, key))
                self.assertEqual(payload, encrypted[16:])
                payload = bytearray(plain)
                decrypter.encrypt_in_place(payload)
                self.assertEqual(payload, encrypted[16:])
                self.assertEqual(decrypter.set_key_from_content(encrypted, kind), decrypter.key)

    def test_buffers_and_streaming(self):
        decrypter = api.Decrypter()
        decrypter.set_key_from_str(api.DEFAULT_KEY)
        decrypter.xor_header(bytearray())
        for length in (1, 15, 16, 17, 100):
            plain = bytes(range(length))
            for source in (plain, bytearray(plain), memoryview(plain)):
                self.assertEqual(decrypter.encrypt(source), api.encrypt(plain, api.DEFAULT_KEY))
            payload = bytearray(plain)
            decrypter.xor_header(payload)
            self.assertEqual(payload, decrypter.encrypt(plain)[16:])
            decrypter.xor_header(payload)
            self.assertEqual(payload, plain)
        typed = array.array("I", [0, 1, 2, 3, 4, 5])
        expected = decrypter.encrypt(typed.tobytes())[16:]
        decrypter.xor_header(typed)
        self.assertEqual(typed.tobytes(), expected)
        outer = bytearray(b"prefix" + b"payload" + b"suffix")
        selected = memoryview(outer)[6:13]
        decrypter.xor_header(selected)
        self.assertEqual(outer[:6], b"prefix")
        self.assertEqual(outer[13:], b"suffix")
        result = decrypter.decrypt_in_place(bytearray(decrypter.encrypt(b"hello")))
        gc.collect()
        self.assertEqual(result, b"hello")
        with self.assertRaises(BufferError):
            result.obj.extend(b"x")
        result.release()
        for source in (b"readonly", memoryview(b"readonly"), memoryview(bytearray(20))[::2]):
            with self.assertRaises(BufferError):
                decrypter.xor_header(source)
        with self.assertRaises(BufferError):
            decrypter.encrypt(memoryview(b"abcdef")[::2])
        for source in (42, [1, 2], "text"):
            with self.assertRaises(TypeError):
                decrypter.encrypt(source)

    def test_errors_and_copy(self):
        decrypter = api.Decrypter()
        cases = [
            (api.KeyNotSetError, lambda: decrypter.encrypt(b"")),
            (api.InvalidKeyLengthError, lambda: decrypter.set_key_from_str("0")),
            (api.InvalidKeyError, lambda: decrypter.set_key_from_str("z" * 32)),
            (api.InvalidHeaderError, lambda: api.decrypt(b"", api.FileType.Png)),
            (api.UnexpectedEOFError, lambda: api.decrypt(api.RPGM_HEADER, api.FileType.Png)),
            (api.InvalidContentError, lambda: api.FileType.Png.check_plain(bytes(16))),
            (api.UnsupportedExtensionError, lambda: api.FileType.from_extension("png")),
        ]
        for exception, action in cases:
            with self.assertRaises(exception) as caught:
                action()
            self.assertIsInstance(caught.exception, api.RpgmasdError)
            self.assertEqual(caught.exception.code, exception.__name__.removesuffix("Error"))
            self.assertTrue(str(caught.exception))
            restored = pickle.loads(pickle.dumps(caught.exception))
            self.assertEqual(type(restored), exception)
            self.assertEqual(str(restored), str(caught.exception))
        for payload in (bytearray(), bytearray(api.RPGM_HEADER), bytearray(b"invalid")):
            original = bytes(payload)
            with self.assertRaises(api.KeyNotSetError):
                decrypter.decrypt_in_place(payload)
            self.assertEqual(payload, original)
        decrypter.set_key_from_str(api.DEFAULT_KEY)
        for empty in (b"", bytearray(), memoryview(b"")):
            with self.assertRaises(api.UnexpectedEOFError):
                decrypter.encrypt(empty)
        for action in (lambda: decrypter.set_key_from_str("bad"),
                       lambda: decrypter.set_key_from_content(b"bad", api.FileType.Png)):
            with self.assertRaises(api.RpgmasdError):
                action()
            self.assertEqual(decrypter.key, api.DEFAULT_KEY)
        for duplicate in (copy.copy(decrypter), copy.deepcopy(decrypter)):
            duplicate.set_key_from_str("0" * 32)
            self.assertEqual(decrypter.key, api.DEFAULT_KEY)
        for payload in (bytearray(), bytearray(api.RPGM_HEADER), bytearray(b"invalid")):
            original = bytes(payload)
            with self.assertRaises(api.RpgmasdError):
                decrypter.decrypt_in_place(payload)
            self.assertEqual(payload, original)
        with self.assertRaises(TypeError):
            api.decrypt(b"", 0)

    def test_prefix_recovery_and_large_payload(self):
        plain = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + bytes(range(256)) * 4096
        encrypted = api.encrypt(plain, api.DEFAULT_KEY)
        decrypter = api.Decrypter()
        self.assertEqual(decrypter.set_key_from_content(encrypted[:32], api.FileType.Png), api.DEFAULT_KEY)
        self.assertEqual(decrypter.decrypt(encrypted), plain)
        buffer = bytearray(encrypted)
        view = decrypter.decrypt_in_place(buffer)
        self.assertEqual(view, plain)
        self.assertEqual(buffer[32:], encrypted[32:])
        view.release()
        for length in range(32):
            with self.subTest(length=length):
                damaged = bytearray(encrypted[:length])
                original = bytes(damaged)
                with self.assertRaises(api.RpgmasdError):
                    api.decrypt_in_place(damaged, api.FileType.Png)
                self.assertEqual(damaged, original)
        with self.assertRaises(api.UnexpectedEOFError):
            api.FileType.Png.check_plain(b"\x89PNG")


if __name__ == "__main__":
    unittest.main()
