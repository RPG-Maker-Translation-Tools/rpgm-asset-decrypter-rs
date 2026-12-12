# The RPG Maker MV/MZ encrypted asset format

A specification of the `rpgmvp`/`png_`, `rpgmvo`/`ogg_` and `rpgmvm`/`m4a_` container: how to decrypt and encrypt it, and
how to recover its key from a file when the key is unknown. It is written so it can be implemented in any language.

Contents:

1. [Notation](#1-notation)
2. [Overview](#2-overview)
3. [File layout](#3-file-layout)
4. [The key](#4-the-key)
5. [Decryption and encryption](#5-decryption-and-encryption)
6. [Key recovery from a file](#6-key-recovery-from-a-file)
7. [Content validation](#7-content-validation)
8. [Errors and check order](#8-errors-and-check-order)
9. [Pitfalls and notes](#9-pitfalls-and-notes)
10. [Worked examples and test vectors](#10-worked-examples-and-test-vectors)

## 1. Notation

- Bytes are numbered from 0. `X[a..b)` is the half-open slice of bytes `a, a+1, ..., b-1`; `X[a..)` runs to the end.
- `|X|` is the length of `X` in bytes.
- `A ‖ B` is concatenation. `a ⊕ b` is bitwise XOR; on byte strings it is applied byte by byte.
- `BE32(x)` is the 4-byte big-endian encoding of `x`, `LE32(x)` the little-endian one.
- Hex strings such as `52 50 47 4d` are bytes in file order.
- `P` is a plain (decrypted) file, `C` an encrypted file, `K` the 16-byte key, `H` the 16-byte header of section 3.

## 2. Overview

An encrypted asset is the original file with two changes:

1. Only the first **16 bytes** of the original are encrypted, by XOR with a 16-byte key. Every later byte is stored
   unchanged.
2. A constant **16-byte header** is put in front.

There is no checksum, length field, nonce or authentication tag. Encryption and decryption are the same XOR, and the key
is the same for every asset in a game. It is obfuscation, not security.

RPG Maker MV and MZ use the same format. Only the file extension differs:

| Asset | MV extension | MZ extension | Decrypted extension |
| ----- | ------------ | ------------ | ------------------- |
| PNG   | `rpgmvp`     | `png_`       | `png`               |
| OGG   | `rpgmvo`     | `ogg_`       | `ogg`               |
| M4A   | `rpgmvm`     | `m4a_`       | `m4a`               |

Extensions are matched ASCII case-insensitively, with one optional leading dot (`.rpgmvp`). Nothing in the header records
the file's type, so anything that needs the type (key recovery, content validation) takes it as input, usually from the
extension.

Two situations exist:

- **The key is known** (from `System.json`, field `encryptionKey`, 32 hex digits). Decrypting and encrypting is one XOR
  (section 5).
- **The key is not known.** The first bytes of PNG, OGG and M4A files are almost fully predictable, so the key can be
  recovered from any single encrypted file (section 6).

## 3. File layout

```
offset  0                 16                       32 ...
        +-----------------+------------------------+---------------------------+
        | header H        | P[0..16) ⊕ K           | P[16..)  (unchanged)      |
        | 16 bytes        | 16 bytes               | |P| - 16 bytes           |
        +-----------------+------------------------+---------------------------+
```

Formally, for plain file `P` and key `K` (16 bytes):

```
C = H ‖ ( P[0..16) ⊕ K[0..16) ) ‖ P[16..)
```

If `|P| < 16`, the XOR covers only the `|P|` bytes that exist (`K` is truncated), and `C` is `16 + |P|` bytes long.

`H` is exactly these 16 bytes:

```
52 50 47 4d 56 00 00 00  00 03 01 00 00 00 00 00
R  P  G  M  V  .  .  .   .  .  .  .  .  .  .  .      ("RPGMV\0\0\0" then 00 03 01 and 5 zero bytes)
```

A decoder compares all 16 bytes and rejects the file if any differ. The `00 03 01` looks like a version field; only this
exact value is accepted.

Consequences:

- `|C| = |P| + 16` always.
- `C[32..)` equals `P[16..)`. These bytes are *plaintext*. Key recovery and content validation rely on this: they read
  structure located past plain offset 16 directly out of the encrypted file.
- `P[i]` corresponds to `C[16 + i]`.

## 4. The key

`K` is 16 raw bytes. It is normally written as **32 hexadecimal digits**, the value of `encryptionKey` in a game's
`System.json`. Two hex digits make one byte, in order:

```
K[i] = 16 * hexval(s[2i]) + hexval(s[2i + 1])        for i = 0 .. 15
```

A common mistake is to use the 32 ASCII characters of the string as key bytes. That is wrong: the 32 characters are a hex
encoding of 16 bytes.

A key string is accepted exactly when it is 32 bytes long and every byte is in `0-9`, `a-f` or `A-F`. Otherwise it is
rejected (`InvalidKeyLength` if the length is not 32, `InvalidKey` for a bad digit; length is checked first). The length
is the **UTF-8 byte length**, not the number of characters, and it is checked before any digit is looked at.
Implementations whose strings are Unicode must encode to UTF-8 first: `éééééééééééééééé` (16 characters, 32 bytes) is
`InvalidKey`, and 32 × `é` (64 bytes) is `InvalidKeyLength`. Non-ASCII digits (full-width, Arabic-Indic) are never hex
digits. Upper case is accepted; keys are written back in lowercase.

When a project's "Encryption key" is left empty, the engine uses the default key:

```
d41d8cd98f00b204e9800998ecf8427e
```

This is the MD5 digest of the empty string. In general the editor appears to store `MD5(user-entered text)` in hex (for
example `150f15e73422e0a5ba5b59f997fc2350` is the MD5 of `aboba`), but nothing in the format requires that: the key is
just 16 bytes.

## 5. Decryption and encryption

Both operations are one XOR of the first `min(16, n)` bytes of an `n`-byte buffer with `K`; the rest is copied unchanged.
Let `i` range over `0 ≤ i < min(16, |P|)`.

```
Encrypt:  C[16 + i] = P[i] ⊕ K[i]          C[16 + j] = P[j]   for j ≥ 16
Decrypt:  P[i]      = C[16 + i] ⊕ K[i]     P[j]      = C[16 + j]   for j ≥ 16
```

XOR is an involution, so for any `P` and `K`, `X(X(P, K), K) = P`, where `X(buf, K)` XORs the first `min(16, |buf|)`
bytes of `buf` with `K`. This holds whether or not `K` is the "right" key, which is why a wrong key silently yields
garbage rather than an error. The only way to detect one is to compare the result against what the file type must look
like (the magic bytes below).

```
function xor_prefix(buf, K):                  # in place
    for i in 0 .. min(16, |buf|) - 1:
        buf[i] = buf[i] XOR K[i]

function decrypt(C, K):
    if C[0..16) ≠ H:      error InvalidHeader
    if |C| = 16:          error UnexpectedEOF      # header without a payload
    P = copy(C[16..))
    xor_prefix(P, K)
    return P

function encrypt(P, K):
    out = H ‖ P                                    # copy
    xor_prefix(out[16..), K)
    return out
```

Notes:

- The type of the file is not needed for either operation, and the key is not checked against the file.
- Decryption accepts a payload shorter than 16 bytes (a file of 17 to 31 bytes): only the bytes that exist are XORed.
- Encryption does not look at the plain data: any bytes of any length are encrypted, whatever file they are meant to be.
  A plain file of any length gives `16 + |P|` bytes.
- Streaming: a decoder can skip `H`, XOR the first 16 payload bytes and pass the rest through. An encoder writes `H`,
  XORs the first 16 bytes and passes the rest through. Only the key is read, so one key can serve many threads.
- Encryption needs a key that is known: it cannot be recovered from a plain file (section 6 reads an *encrypted* one).
  Use the key from `System.json`, or one recovered from an encrypted PNG or Ogg of the same game. An M4A-recovered key
  includes guessed bytes (section 9.1).

Optionally, to check that plain data is of a given type, compare its magic bytes. A mismatch is `InvalidContent`, data
shorter than the magic is `UnexpectedEOF`:

| Type | Magic offset | Magic bytes                                       |
| ---- | ------------ | ------------------------------------------------- |
| PNG  | 0            | `89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52` |
| OGG  | 0            | `4f 67 67 53` (`OggS`)                            |
| M4A  | 4            | `66 74 79 70` (`ftyp`)                            |

## 6. Key recovery from a file

This section is only needed when the key is not known. It is a *known-plaintext attack*: for a file type the first 16
plain bytes are a known string `S` (the *signature*), possibly with a few bytes that depend on the file and must be read
from elsewhere in the file. Since

```
C[16 + i] = P[i] ⊕ K[i]    ⇒    K[i] = C[16 + i] ⊕ S[i]
```

the key follows from any single encrypted file:

```
K = S ⊕ C[16..32)
```

Each type builds its own `S`, described below. Before any type-specific step, every recovery does these two checks, in
this order:

```
if C[0..16) ≠ H:          error InvalidHeader
if |C| < 32:              error UnexpectedEOF          # need the 16 encrypted payload bytes
```

### 6.1 PNG

A PNG begins with the 8-byte PNG signature, then the first chunk, which is always `IHDR` with a 13-byte body, so its
length field is always `00 00 00 0d`. All 16 bytes are therefore constant:

```
S_png = 89 50 4e 47 0d 0a 1a 0a  00 00 00 0d  49 48 44 52
                                              I  H  D  R
```

`K = S_png ⊕ C[16..32)`. The key is recovered **exactly**. Recovery needs only `|C| ≥ 32` and does not check the rest of
the PNG.

> **Keyless PNG shortcut.** Because `S_png` is constant, a PNG can be decrypted without computing the key at all, by
> overwriting `C[16..32)` with `S_png` and dropping the header. The key is still needed for the other types and for later
> encryption.

### 6.2 OGG

An Ogg file is a sequence of *pages*. A page is:

```
offset  size  field
 0      4     capture pattern "OggS"
 4      1     version (0)
 5      1     header type flags
 6      8     granule position
14      4     bitstream serial number (little-endian)
18      4     page sequence number
22      4     CRC checksum
26      1     number of segments, n
27      n     segment table (n bytes, each a segment length)
27+n    Σ     body, of length  Σ segment_table[j]
```

The very first page of a stream carries the beginning-of-stream flag, a granule position of zero, and a version of zero.
So the first 14 bytes are constant, and only the serial number is file-specific:

```
byte:   0-3        4   5     6-13               14-15
        "OggS"     00  02    00 00 00 00 00 00 00 00   serial number, low 2 bytes (unknown)
```

Only the serial number's low two bytes (`S[14]`, `S[15]`) fall inside the 16 encrypted bytes; its high two bytes sit at
page offsets 16..17, which are already plaintext. To learn the low two, read the **serial number from another page**.
The same serial appears in the header of every page of one logical stream, and every page after the first lies entirely
in the unencrypted region. So:

```
function page_advance(F, pos):          # F = the encrypted file; pos = file offset of a page
    require pos + 27 ≤ |F|               else UnexpectedEOF
    n = F[pos + 26]
    require pos + 27 + n ≤ |F|           else UnexpectedEOF
    body = sum(F[pos + 27 .. pos + 27 + n))
    require pos + 27 + n + body ≤ |F|    else UnexpectedEOF
    serial = LE32(F[pos + 14 .. pos + 18))      # only meaningful if that page's header is plaintext
    return (pos + 27 + n + body, serial)

function ogg_signature(F):
    S = 4f 67 67 53  00  02  00 00 00 00 00 00 00 00  00 00
    pos = 16                                       # start of the first page, in file coordinates
    (pos, first_serial) = page_advance(F, pos)     # skip page 1; upper 16 bits of first_serial are plaintext
    if pos + 4 > |F|:                 error UnexpectedEOF
    if F[pos .. pos + 4) ≠ "OggS":    error InvalidContent
    (_, serial) = page_advance(F, pos)             # page 2: header entirely plaintext
    S[14] = serial & 0xff
    S[15] = (serial >> 8) & 0xff
    return (S, first_serial, serial)
```

`page_advance` is applied to page 1 even though its first 16 bytes are encrypted. This is fine because the fields read
past byte 16 (the upper two serial bytes at offsets 16..18, the page sequence number at 18..22, the segment count at 26
and the segment table from 27) are all plaintext. Only the low two serial bytes of page 1 are encrypted, and they are
discarded.

`K = S ⊕ C[16..32)` is then recovered **exactly**, assuming the first page matches the template above and the stream has
a single logical bitstream, so that page 2 has the same serial as page 1. A file with only one page fails with
`UnexpectedEOF` or `InvalidContent`.

### 6.3 M4A

M4A is an ISO Base Media (MP4) file: a sequence of *boxes*, each `[size: u32 big-endian][type: 4 ASCII bytes][payload]`,
where `size` counts the 8 header bytes too. A file starts with an `ftyp` box:

```
 0..4    box size  (28 is typical)        <- file-specific
 4..8    "ftyp"
 8..12   major brand  (usually "M4A ")    <- guessed
12..16   minor version                    <- guessed (usually 00 00 02 00)
16..     compatible brands, 4 bytes each, up to the end of the box
```

The signature has two kinds of unknowns:

- **Bytes 0..4, the `ftyp` size**, differ between files but are recoverable: the *next* box starts exactly where `ftyp`
  ends, so find the next box and read off its offset (below).
- **Bytes 8..16, brand and minor version**, cannot be recovered. They are *guessed* as `"M4A "` and `00 00 02 00`, the
  values ffmpeg's `ipod` muxer writes. If a file uses another major brand (for example `mp42` or `isom`), bytes 8..12 of
  the derived key are **wrong**; if it uses another minor version (iTunes-style files have `00 00 00 00`), the differing
  bytes of 12..16 are.

```
S_m4a = [ ftyp size, BE32 ]  66 74 79 70  4d 34 41 20  00 00 02 00
                               f  t  y  p   M  4  A  _
```

**Finding the `ftyp` size.** The box after `ftyp` starts at some plain offset `b ≥ 16` (the `ftyp` box is at least 16
bytes), which is in the plaintext region. In practice `b` is a multiple of 4 (`ftyp` is a list of 4-byte brands). For
recovery, assume each compatible brand is either printable ASCII or all zero (iTunes-style files pad the list with a zero
brand), and that the next box starts with an ordinary 32-bit size and a printable name. The first word that is neither
printable nor zero marks the boundary:

```
CONSTANTS:
    SEARCH_START = 32          # file offset 32 == plain offset 16
    SEARCH_LEN   = 256

window = C[32 .. min(|C|, 32 + 256))
for step = 0, 1, 2, ... while  4*step + 4 ≤ |window|:
    cand = window[4*step .. 4*step + 4)               # the next box's size word
    b    = 16 + 4*step                                # candidate's PLAIN offset
    if cand = 00 00 00 00:                  continue     # zero brand
    if every byte in cand is in 0x20..0x7e: continue     # printable brand, 0x7e included
    ftyp_size = b
    break
if no step matched:  error InvalidContent
S[0..4) = BE32(ftyp_size)
```

Notes:

- Recovery reads no further than the word that marks the boundary, and checks nothing about the box after `ftyp`.
- A zero word is read as a brand, and the scan goes on.
- Since the largest `step` has `4*step + 4 ≤ 256`, the largest `ftyp_size` recovery can find is 268.
- `window` is short for files smaller than 36 bytes; with fewer than 4 bytes in the window no candidate exists, and the
  result is `InvalidContent`.
- The prefix needed is `32 + 4*step + 4` bytes for the step that matched: at most 288 bytes. The file's length is not
  needed.

`K = S_m4a ⊕ C[16..32)`: when the boundary is found correctly, bytes 0..8 are exact and bytes 8..16 are a guess.
Best-effort decryption can change the major brand and minor version. See section 9.1.

### 6.4 Summary

| Type | Bytes of `K` obtained exactly | Extra data read from the file                                    | Failure → |
| ---- | ----------------------------- | ---------------------------------------------------------------- | --------- |
| PNG  | all 16                        | none beyond `C[16..32)`                                          | `UnexpectedEOF` |
| OGG  | all 16                        | the walk of pages 1 and 2, both serials                          | `InvalidContent`, `UnexpectedEOF` |
| M4A  | 0..8 (8..16 guessed)          | position of the first box after `ftyp`                           | `InvalidContent` |

Decrypting a file without a known key is recovery followed by section 5's decrypt with the recovered key.

## 7. Content validation

An optional check, separate from recovery and decryption, that an encrypted file looks like its declared type. It needs
no key, and reads plaintext fields past offset 16 of the encrypted file. Key recovery does not make these checks.

Every validation starts with `C[0..16) ≠ H → InvalidHeader`. No checksum or full media parse is done.

### 7.1 PNG

The IHDR body is:

```
P[16..20) width   P[20..24) height   P[24] bit depth   P[25] color type
P[26] compression method   P[27] filter method   P[28] interlace method
```

Bytes `P[24..29)` lie past plain offset 16, so they are readable directly at `C[40..45)`. Require:

```
|C| ≥ 45                                   else UnexpectedEOF
C[40] ∈ {1, 2, 4, 8, 16}                   # bit depth
C[41] ∈ {0, 2, 3, 4, 6}                    # color type
C[42] = 0                                  # compression method
C[43] = 0                                  # filter method
C[44] ≤ 1                                  # interlace method
```

Otherwise `InvalidContent`. Valid depth/color-type *combinations* are not checked (for example, 16-bit palette is
accepted).

### 7.2 OGG

Run the page walk of section 6.2 (it can fail with `UnexpectedEOF` or `InvalidContent`; `|C| < 32` is `UnexpectedEOF`),
then fail with `InvalidContent` unless:

- `C[34..38) = 00 00 00 00` (page 1 sequence number is 0), and
- `first_serial >> 16 = serial >> 16` (both serials agree in the upper 16 bits).

### 7.3 M4A

`|C| < 32` is `UnexpectedEOF`. Then find the box boundary as in section 6.3 (`InvalidContent` if none). The box after
`ftyp` must be well formed. It needs the whole file, because its size is checked against `|C|`:

```
boundary = 4 * step                           # offset of the box inside `window`, i.e. in C[32..). NOT b, and not an offset in C
header   = window[boundary .. boundary + 8)  # must lie inside the window: else InvalidContent
remaining = |C| - 32 - boundary               # bytes from the start of the box to the end of the file
require 8 ≤ size(header) ≤ remaining          else InvalidContent
require every byte in header[4..8) is in 0x20..0x7e    else InvalidContent
```

The box starts at file offset `32 + boundary` (= `16 + b`), so `remaining` is `|C| - 16 - b` as well. Do not subtract
from `|C| - 16`: that is the plain length, it counts the 16 bytes before `window`, and it accepts boxes that overrun the
file by up to 16 bytes. Example: `ftyp` size 28 (`b = 28`, `boundary = 12`), file length 60: `remaining = 60 - 32 - 12 = 16`,
so a box of size 16 is accepted and one of size 17 is `InvalidContent`.

- With `|C| = 32` the window is empty, so the boundary search fails with `InvalidContent`.
- A box can have any printable name. The name check rejects other file types: a PNG's width and height would otherwise
  pass as a box.
- A box ending exactly at the end of the file is accepted. For layouts outside these assumptions, use the project key.
- The size values 0 ("to the end of the file") and 1 (64-bit size follows) are not supported for the box after `ftyp`.
- With the 8-byte header inside the 256-byte window, the largest `ftyp_size` that validates is 264. Larger `ftyp` boxes
  fail validation with `InvalidContent`, though key recovery still finds them.

## 8. Errors and check order

| Error                  | Meaning                                                                       |
| ---------------------- | ----------------------------------------------------------------------------- |
| `KeyNotSet`            | An operation needing a key had none                                           |
| `InvalidKeyLength`     | Key string is not 32 bytes long                                               |
| `InvalidKey`           | Key string has a non-hex character                                            |
| `InvalidHeader`        | Encrypted file does not start with the 16-byte `H`                            |
| `UnexpectedEOF`        | Data too short for the field being read                                       |
| `InvalidContent`       | The file does not look like the declared type                                 |
| `UnsupportedExtension` | The extension is not one of the six                                           |

Checks, in the order a conforming implementation runs them (matching the order makes error results comparable):

| Operation                 | Order                                                                                                          |
| ------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Parse a key string        | length → hex digits                                                                                            |
| Decrypt with a known key  | key set → header → payload not empty                                                                           |
| Encrypt                   | key set                                                                                                        |
| Recover key               | header → `|C| ≥ 32` → type-specific (OGG: walk pages, `OggS` magic; M4A: boundary search)                      |
| Validate content          | header → type-specific (PNG: `|C| ≥ 45` else `UnexpectedEOF`, then fields; OGG: `|C| ≥ 32`, page walk as in 6.2, then sequence number, then serial; M4A: `|C| ≥ 32` else `UnexpectedEOF`, boundary search, then box size and name against `|C| - 32 - boundary`) |

Failures never modify caller-visible state: an in-place operation leaves the buffer untouched on error, and a failed key
parse or recovery leaves a stored key as it was.

## 9. Pitfalls and notes

### 9.1 Using an M4A-derived key

Bytes 8..16 of an M4A-derived key can be wrong, because they are guessed (6.3). The key can't be told apart from an exact
one afterwards, and neither decryption nor encryption rejects it. Applied to another file, a wrong byte corrupts the same
position in that file's plain data, even for a PNG or OGG.

- Use such a key only for best-effort decryption of M4A files.
- For a PNG or OGG, recover the key from that file, or use the project key.
- Use the project key, or one recovered from a PNG or OGG, when re-encrypting assets, so that the game can read them.

### 9.2 Determinism and per-file values

`ftyp` size and Ogg serial are file-specific, but the *key* is not. Recovery uses those values to reconstruct the true
constant key bytes. A recovered `K` is the same for every file of the same game (verified on the fixtures: the PNG, OGG
and M4A of each fixture family all yield the same key).

### 9.3 Truncated and tiny inputs

Every read is bounds-checked. In particular:

- a file shorter than 16 bytes, or with a wrong prefix, is `InvalidHeader`;
- exactly 16 bytes (header only) is `UnexpectedEOF`, both for recovery and for decryption with a known key;
- recovery needs at least 32 bytes, while decryption with a known key needs only 17;
- running out of data is `UnexpectedEOF`, except in the M4A box search, where it is `InvalidContent`.

### 9.4 What is not validated

- Recovery checks only the header and the bytes it reads to derive the key. Content validation checks the fields listed in
  section 7, including bounds checks on the first two Ogg pages, but no checksum or full media parse.
- Chained or multiplexed Ogg streams (several serial numbers) are outside the model: the recovered bytes come from page
  2's serial, and a mismatch in the upper 16 bits with page 1's is rejected.
- Valid decrypted PNG/OGG/M4A is the expected case, not a guaranteed one: with a wrong key the XOR still "succeeds".

## 10. Worked examples and test vectors

Files are hex dumps; "payload" is `C[16..32)`.

### 10.1 PNG, default key

File `mv/test-default.rpgmvp` (8622 bytes).

```
C[0..16)   header           52 50 47 4d 56 00 00 00 00 03 01 00 00 00 00 00      = H
C[16..32)  payload          5d 4d c2 9e 82 0a a8 0e e9 80 09 95 a5 b0 06 2c
S_png                       89 50 4e 47 0d 0a 1a 0a 00 00 00 0d 49 48 44 52
K = S ⊕ payload             d4 1d 8c d9 8f 00 b2 04 e9 80 09 98 ec f8 42 7e      = d41d8cd98f00b204e9800998ecf8427e
C[32..40)                   00 00 07 80 00 00 04 38                              = width 1920, height 1080 (plain, unchanged)
C[40..45)                   08 02 00 00 00                                       = depth 8, color type 2 (RGB), 0, 0, no interlace
```

The IHDR check passes. `payload ⊕ K` returns `S_png`, and the decrypted file begins `89 50 4e 47 ...`.

### 10.2 M4A, default key

File `mz/test-default.m4a_` (45220 bytes).

```
C[16..32)   payload     d4 1d 8c c5 e9 74 cb 74 a4 b4 48 b8 ec f8 40 7e
C[32..52)   plain tail  4d 34 41 20 69 73 6f 6d 69 73 6f 32 00 00 00 08 66 72 65 65
                        |-- "M4A " |-- "isom" |-- "iso2" |-- size 8, "free"
```

Scan, with candidate plain offset `b`, 8 bytes read from `window[4*step ..)`:

| step | `b`  | 8 bytes at `b`            | first word      | result |
| ---- | ---- | ------------------------- | --------------- | ------ |
| 0    | 16   | `4d 34 41 20 69 73 6f 6d` | `M4A `          | printable brand, continue |
| 1    | 20   | `69 73 6f 6d 69 73 6f 32` | `isom`          | printable brand, continue |
| 2    | 24   | `69 73 6f 32 00 00 00 08` | `iso2`          | printable brand, continue |
| 3    | 28   | `00 00 00 08 66 72 65 65` | `00 00 00 08`   | **boundary**: size 8 (`free`); `boundary` = 12, validation needs 8 ≤ 8 ≤ \|C\| − 32 − 12 |

So `ftyp_size = 28 = 0x1c`, and:

```
S_m4a = 00 00 00 1c  66 74 79 70  4d 34 41 20  00 00 02 00
payload                          d4 1d 8c c5  e9 74 cb 74  a4 b4 48 b8  ec f8 40 7e
K = S ⊕ payload                  d4 1d 8c d9  8f 00 b2 04  e9 80 09 98  ec f8 42 7e   = the same default key
```

The keys of the PNG, OGG and M4A fixtures of the same family agree (9.2). Here the guess of bytes 8..16 (`M4A `,
`00 00 02 00`) was right.

### 10.3 OGG, default key

File `mv/test-default.rpgmvo` (11776 bytes).

```
C[16..32)   payload     9b 7a eb 8a 8f 02 b2 04 e9 80 09 98 ec f8 65 d8
K (default)             d4 1d 8c d9 8f 00 b2 04 e9 80 09 98 ec f8 42 7e
payload ⊕ K             4f 67 67 53 00 02 00 00 00 00 00 00 00 00 27 a6
                        O  g  g  S  v0 BOS granule = 0 ...          serial low bytes 27 a6
```

The walk of page 1 (segment count `n = 1`, body 30 bytes) puts page 2 at file offset 16 + 27 + 1 + 30 = 74. It checks
`4f 67 67 53` there, and reads page 2's serial bytes at file offsets 88..92: `27 a6 37 0a` (little-endian,
0x0a37a627). It sets `S[14] = 0x27`, `S[15] = 0xa6`, giving `K[14] = 0x65 ⊕ 0x27 = 0x42` and
`K[15] = 0xd8 ⊕ 0xa6 = 0x7e`. (Page 1's own serial bytes `65 d8 37 0a` confirm it: the high two bytes `37 0a` match and
are plaintext, while the low two are the encrypted ones.)

### 10.4 M4A with a zero brand

This vector is synthetic. The 40-byte plain file below, encrypted with the default key:

```
P           00 00 00 20 66 74 79 70 4d 34 41 20 00 00 00 00      size 32, "ftyp", "M4A ", minor version 0
            4d 34 41 20 6d 70 34 32 69 73 6f 6d 00 00 00 00      "M4A ", "mp42", "isom", zero brand
            00 00 00 08 66 72 65 65                              size 8, "free"
C[16..32)   d4 1d 8c f9 e9 74 cb 74 a4 b4 48 b8 ec f8 42 7e
```

The scan passes the three printable brands and the zero brand, and finds the boundary at `b = 32`. The recovered key is
`d41d8cd98f00b204e9800998ecf8407e`: byte 14 differs from the default key, because the minor version was guessed.
Decrypting with it gives `P` except byte 14, which is `02`.

### 10.5 More fixtures

Produced by an independent encryptor from real ImageMagick/ffmpeg output:

| Encrypted                                | Type | Key                                | Notes                                         |
| ---------------------------------------- | ---- | ---------------------------------- | --------------------------------------------- |
| `variants/png-interlaced-palette.rpgmvp` | PNG  | `d41d8cd98f00b204e9800998ecf8427e` | Adam7, 4-bit palette: IHDR checker must pass  |
| `variants/png-rgba16.png_`               | PNG  | `00112233445566778899aabbccddeeff` | 16-bit RGBA                                   |
| `variants/ogg-multipage.ogg_`            | OGG  | `0123456789abcdef0123456789abcdef` | Several pages                                 |
| `variants/m4a-moov-last.rpgmvm`          | M4A  | `d41d8cd98f00b204e9800998ecf8427e` | `ftyp`, `free`, `mdat`; `moov` at the end     |
| `variants/m4a-moov-first.rpgmvm`         | M4A  | `a1b2c3d4e5f60718293a4b5c6d7e8f90` | `moov` right after `ftyp`                     |

Each has its plain original next to it (`.png`, `.ogg`, `.m4a`). A conforming implementation recovers the listed key from
the encrypted file, and decrypts to the plain one byte for byte, then re-encrypts it back to the original encrypted file.

`mv/` and `mz/` contain the default-key (`test-default.*`) and `150f15e73422e0a5ba5b59f997fc2350` (`test-aboba.*`) sets,
for PNG, OGG and M4A (M4A only in `mz/`).

### 10.6 Conformance checklist

A conforming decoder should pass all of the following:

1. Recover the above keys from the above files, for all three types.
2. `decrypt(encrypt(P, K)) = P` and `encrypt(decrypt(C)) = C` for every plain/encrypted pair.
3. Reject a file whose first 16 bytes are not `H` with `InvalidHeader`, in decryption, key recovery and content
   validation.
4. Content validation rejects a PNG whose IHDR bit-depth, color type, compression, filter or interlace byte is out of
   range with `InvalidContent`. Key recovery does not check these bytes, so it still returns the key.
5. Recover the key of the zero-brand M4A in 10.4.
6. Encrypt any content, of any length, without checking it.
7. Accept key strings of 32 hex digits in either case; reject others.
8. Leave the buffer and the stored key unchanged on failure.
9. Never read out of bounds, whatever the input.
