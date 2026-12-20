from typing import ClassVar

# Python 3.10 has no standard typing.Buffer; object permits all buffer exporters.
class RpgmasdError(Exception):
    """Base of every library error. `code` names the failure."""

    code: ClassVar[str]
class KeyNotSetError(RpgmasdError):
    """The decrypter has no key."""
class InvalidKeyLengthError(RpgmasdError):
    """The key is not 32 characters long."""
class InvalidKeyError(RpgmasdError):
    """The key has a character that is not a hexadecimal digit."""
class InvalidHeaderError(RpgmasdError):
    """The content lacks the RPG Maker header."""
class UnexpectedEOFError(RpgmasdError):
    """The content ends before the bytes the operation needs."""
class InvalidContentError(RpgmasdError):
    """The content cannot belong to the file type, or no key can be derived from it."""
class UnsupportedExtensionError(RpgmasdError):
    """The extension is not an RPG Maker asset extension."""

class FileType:
    """Asset format: PNG image, Ogg audio or M4A audio."""

    Png: ClassVar[FileType]
    Ogg: ClassVar[FileType]
    M4a: ClassVar[FileType]
    @staticmethod
    def from_extension(extension: str) -> FileType:
        """Parse an encrypted asset extension such as `.rpgmvp` or `png_`, ignoring case."""
    def is_png(self) -> bool:
        """Whether this is PNG."""
    def is_ogg(self) -> bool:
        """Whether this is Ogg."""
    def is_m4a(self) -> bool:
        """Whether this is M4A."""
    def decrypted_extension(self) -> str:
        """Extension of the plain file, without a dot."""
    def encrypted_extension(self, mz: bool) -> str:
        """Extension of the encrypted file for MZ (`mz=True`) or MV, without a dot."""
    def check_plain(self, plain: object) -> None:
        """Raise `InvalidContentError` if the plaintext does not start like this format."""
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...

class Decrypter:
    """Holds one key and decrypts or encrypts assets with it. Copying it copies the key."""

    def __init__(self) -> None: ...
    @property
    def key(self) -> str | None:
        """The key as lowercase hex, or `None`. A key derived from M4A is only good for decrypting M4A."""
    def set_key_from_str(self, key: str) -> None:
        """Set the key from 32 hex digits, such as `encryptionKey` in `System.json`."""
    def set_key_from_content(self, file_content: object, file_type: FileType) -> str:
        """Derive, store and return the key from an encrypted file or a prefix of it: 32 bytes for PNG, the first two pages for Ogg, the box after `ftyp` for M4A. The content is not validated."""
    def encrypt(self, file_content: object) -> bytes:
        """Return a complete asset, RPG Maker header included."""
    def decrypt(self, file_content: object) -> bytes:
        """Return the plaintext. The key is not checked against the file, so a wrong one gives garbage."""
    def encrypt_in_place(self, file_content: object) -> None:
        """Encrypt a writable raw payload. The header is not added: prefix `RPGM_HEADER` yourself."""
    def decrypt_in_place(self, file_content: object) -> memoryview:
        """Decrypt a writable asset and return a view of the plaintext after the header."""
    def xor_header(self, buffer: object) -> None:
        """XOR up to the first 16 bytes of a payload chunk, for chunked I/O. Skip or write the header yourself and copy later bytes unchanged."""
    def __copy__(self) -> Decrypter: ...
    def __deepcopy__(self, _memo: object) -> Decrypter: ...

def encrypt(file_content: object, key: str) -> bytes:
    """Return a complete asset, RPG Maker header included, encrypted with a hex key."""
def decrypt(file_content: object, file_type: FileType) -> bytes:
    """Derive the key from the file and return its plaintext. Bytes 8..16 of an M4A may differ from the original."""
def encrypt_in_place(file_content: object, key: str) -> None:
    """Encrypt a writable raw payload with a hex key. The header is not added."""
def decrypt_in_place(file_content: object, file_type: FileType) -> memoryview:
    """Derive the key, decrypt a writable asset and return a view of the plaintext after the header."""
def validate_content(file_content: object, file_type: FileType) -> None:
    """Check the plain fields of a whole encrypted file that key recovery does not read. Raises on a mismatch."""

HEADER_LENGTH: int
KEY_LENGTH: int
KEY_STR_LENGTH: int
DEFAULT_KEY: str
RPGM_HEADER: bytes
MV_PNG_EXT: str
MZ_PNG_EXT: str
MV_OGG_EXT: str
MZ_OGG_EXT: str
MV_M4A_EXT: str
MZ_M4A_EXT: str
PNG_EXT: str
OGG_EXT: str
M4A_EXT: str
ENCRYPTED_ASSET_EXTS: tuple[str, ...]
DECRYPTED_ASSET_EXTS: tuple[str, ...]
