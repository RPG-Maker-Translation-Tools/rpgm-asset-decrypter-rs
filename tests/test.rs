#[cfg(feature = "alloc")]
use rpgm_asset_decrypter_lib::decrypt;
use rpgm_asset_decrypter_lib::{
    DEFAULT_KEY, Decrypter, FileType, HEADER_LENGTH, RPGM_HEADER, decrypt_in_place, validate_content,
};
use std::fs::read;

fn is_valid_ogg(buf: &[u8]) -> bool {
    buf.starts_with(b"OggS")
}

fn is_valid_m4a(buf: &[u8]) -> bool {
    &buf[4..12] == b"ftypM4A "
}

fn is_valid_png(buf: &[u8]) -> bool {
    buf.starts_with(b"\x89PNG\r\n\x1a\n")
}

struct TestCase<'a> {
    path: &'a str,
    file_type: FileType,
    validator: fn(&[u8]) -> bool,
    // The encryption key of the project the fixture comes from.
    key: &'a str,
}

// MD5 of "aboba", the encryption key of the `test-aboba` fixtures. `DEFAULT_KEY` is the MD5 of an empty key.
const ABOBA_KEY: &str = "150f15e73422e0a5ba5b59f997fc2350";

const MV_OGG_DEFAULT: &str = "./tests/assets/mv/test-default.rpgmvo";
const MV_OGG_ABOBA: &str = "./tests/assets/mv/test-aboba.rpgmvo";
const MZ_OGG_DEFAULT: &str = "./tests/assets/mz/test-default.ogg_";
const MZ_OGG_ABOBA: &str = "./tests/assets/mz/test-aboba.ogg_";

const MZ_M4A_DEFAULT: &str = "./tests/assets/mz/test-default.m4a_";
const MZ_M4A_ABOBA: &str = "./tests/assets/mz/test-aboba.m4a_";

const MV_PNG_DEFAULT: &str = "./tests/assets/mv/test-default.rpgmvp";
const MV_PNG_ABOBA: &str = "./tests/assets/mv/test-aboba.rpgmvp";
const MZ_PNG_DEFAULT: &str = "./tests/assets/mz/test-default.png_";
const MZ_PNG_ABOBA: &str = "./tests/assets/mz/test-aboba.png_";

fn ogg_cases() -> Vec<TestCase<'static>> {
    vec![
        TestCase {
            path: MV_OGG_DEFAULT,
            file_type: FileType::Ogg,
            validator: is_valid_ogg,
            key: DEFAULT_KEY,
        },
        TestCase {
            path: MV_OGG_ABOBA,
            file_type: FileType::Ogg,
            validator: is_valid_ogg,
            key: ABOBA_KEY,
        },
        TestCase {
            path: MZ_OGG_DEFAULT,
            file_type: FileType::Ogg,
            validator: is_valid_ogg,
            key: DEFAULT_KEY,
        },
        TestCase {
            path: MZ_OGG_ABOBA,
            file_type: FileType::Ogg,
            validator: is_valid_ogg,
            key: ABOBA_KEY,
        },
    ]
}

fn m4a_cases() -> Vec<TestCase<'static>> {
    vec![
        TestCase {
            path: MZ_M4A_DEFAULT,
            file_type: FileType::M4a,
            validator: is_valid_m4a,
            key: DEFAULT_KEY,
        },
        TestCase {
            path: MZ_M4A_ABOBA,
            file_type: FileType::M4a,
            validator: is_valid_m4a,
            key: ABOBA_KEY,
        },
    ]
}

fn png_cases() -> Vec<TestCase<'static>> {
    vec![
        TestCase {
            path: MV_PNG_DEFAULT,
            file_type: FileType::Png,
            validator: is_valid_png,
            key: DEFAULT_KEY,
        },
        TestCase {
            path: MV_PNG_ABOBA,
            file_type: FileType::Png,
            validator: is_valid_png,
            key: ABOBA_KEY,
        },
        TestCase {
            path: MZ_PNG_DEFAULT,
            file_type: FileType::Png,
            validator: is_valid_png,
            key: DEFAULT_KEY,
        },
        TestCase {
            path: MZ_PNG_ABOBA,
            file_type: FileType::Png,
            validator: is_valid_png,
            key: ABOBA_KEY,
        },
    ]
}

// The magic bytes alone don't show that the key is right: the key is derived from them. The derived key does, since the
// fixtures' keys are known. An M4A key is exact only in its first 8 bytes (see `Decrypter::key`).
fn assert_key(case: &TestCase, key: Option<&str>) {
    let length = if case.file_type.is_m4a() { 16 } else { 32 };
    assert_eq!(
        key.map(|key| &key[..length]),
        Some(&case.key[..length]),
        "{}",
        case.path
    );
}

#[cfg(feature = "alloc")]
fn run_decrypt(case: &TestCase) {
    let mut d = Decrypter::new();
    let file = read(case.path).unwrap();
    d.set_key_from_content(&file, case.file_type).unwrap();
    let decrypted = d.decrypt(&file).unwrap();
    assert!((case.validator)(&decrypted));
    assert_key(case, d.key());
    assert_eq!(decrypt(&file, case.file_type).unwrap(), decrypted);
    // Encryption undoes decryption, the header included.
    assert_eq!(d.encrypt(&decrypted).unwrap(), file);
}

fn run_decrypt_in_place(case: &TestCase) {
    let mut d = Decrypter::new();
    let file = read(case.path).unwrap();
    let mut buf = file.clone();

    d.set_key_from_content(&file, case.file_type).unwrap();
    let buf_slice = d.decrypt_in_place(&mut buf).unwrap();

    assert!((case.validator)(buf_slice));
    assert_key(case, d.key());
    let mut one_shot = file.clone();
    assert_eq!(decrypt_in_place(&mut one_shot, case.file_type).unwrap(), buf_slice);
    // Encryption undoes decryption.
    let mut payload = buf_slice.to_vec();
    d.encrypt_in_place(&mut payload).unwrap();
    assert_eq!(payload, file[RPGM_HEADER.len()..]);
}

macro_rules! generate_tests {
    ($group:ident, $cases_fn:ident) => {
        mod $group {
            use super::*;

            #[cfg(feature = "alloc")]
            #[test]
            fn decrypt() {
                for c in $cases_fn() {
                    run_decrypt(&c);
                }
            }

            #[test]
            fn decrypt_in_place() {
                for c in $cases_fn() {
                    run_decrypt_in_place(&c);
                }
            }
        }
    };
}

generate_tests!(ogg, ogg_cases);
generate_tests!(m4a, m4a_cases);
generate_tests!(png, png_cases);

// Regression tests for bugs found by fuzzing (see `fuzz/`).
mod malformed {
    use super::*;
    use rpgm_asset_decrypter_lib::Error;

    // Used to panic in `u8::from_str_radix(..).unwrap()`.
    #[test]
    fn non_hex_key_is_rejected() {
        let mut decrypter = Decrypter::new();
        assert!(matches!(
            decrypter.set_key_from_str(&"z".repeat(32)),
            Err(Error::InvalidKey)
        ));
        // `from_str_radix` would have accepted the sign.
        assert!(matches!(
            decrypter.set_key_from_str(&"+f".repeat(16)),
            Err(Error::InvalidKey)
        ));
        assert!(decrypter.key().is_none());
    }

    // Used to underflow `i - 1` when a box name sat in the first chunk. That name is not a box, so the file is rejected.
    #[cfg(feature = "alloc")]
    #[test]
    fn m4a_box_in_first_chunk() {
        let mut file = RPGM_HEADER.to_vec();
        file.extend_from_slice(b"moov");
        file.resize(80, 0);
        // The file ends inside the search window, so it may just be short.
        assert_eq!(decrypt(&file, FileType::M4a), Err(Error::UnexpectedEOF));
        // With the whole window read and no box in it, the file is not an M4A.
        file.resize(HEADER_LENGTH * 2 + 256, 0);
        assert_eq!(decrypt(&file, FileType::M4a), Err(Error::InvalidContent));
    }

    // The M4A type box size used to live in a `static mut`, so it leaked from one file into the next.
    #[cfg(feature = "alloc")]
    #[test]
    fn m4a_decryption_is_independent_of_earlier_files() {
        // A box of size 8 named `moov`, starting at original offset `start`.
        let with_box_at = |start: usize| {
            let mut file = RPGM_HEADER.to_vec();
            file.resize(80, 0);
            file[32..16 + start].fill(b'x');
            file[16 + start..][..8].copy_from_slice(&[0, 0, 0, 8, b'm', b'o', b'o', b'v']);
            file
        };

        let alone = decrypt(&with_box_at(28), FileType::M4a).unwrap();
        decrypt(&with_box_at(40), FileType::M4a).unwrap();
        assert_eq!(decrypt(&with_box_at(28), FileType::M4a).unwrap(), alone);
    }
}

mod api {
    use super::*;
    use rpgm_asset_decrypter_lib::Error;

    #[test]
    fn extensions_are_case_insensitive_and_accept_a_leading_dot() {
        assert_eq!(FileType::try_from("RPGMVP"), Ok(FileType::Png));
        assert_eq!(FileType::try_from(".RPGMVP"), Ok(FileType::Png));
        assert_eq!(FileType::try_from("Ogg_"), Ok(FileType::Ogg));
        assert_eq!(FileType::try_from(".ogg_"), Ok(FileType::Ogg));
        assert_eq!(FileType::try_from("..rpgmvp"), Err(Error::UnsupportedExtension));
        assert_eq!(FileType::try_from("png"), Err(Error::UnsupportedExtension));
    }

    #[cfg(feature = "std")]
    #[test]
    fn extensions_from_os_strings_are_case_insensitive() {
        assert_eq!(FileType::try_from(std::ffi::OsStr::new("M4A_")), Ok(FileType::M4a));
        assert_eq!(FileType::try_from(std::ffi::OsStr::new(".M4A_")), Ok(FileType::M4a));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn small_m4a_is_decryptable() {
        // 16 header + 28 bytes up to the box after the type box + that 8-byte `free` box: shorter than the old 80 bytes.
        let mut file = RPGM_HEADER.to_vec();
        file.resize(32, 0);
        file.extend_from_slice(b"M4A isomiso2");
        file.extend_from_slice(&[0, 0, 0, 8, b'f', b'r', b'e', b'e']);
        let decrypted = decrypt(&file, FileType::M4a).unwrap();
        assert_eq!(&decrypted[4..12], b"ftypM4A ");
        // Everything from original offset 16 on is stored as it is.
        assert_eq!(decrypted[16..], file[32..]);
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn encrypt_prepends_header_and_roundtrips() {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str("d41d8cd98f00b204e9800998ecf8427e").unwrap();

        let mut plain: Vec<u8> = (0..100).collect();
        plain[..16].copy_from_slice(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
        let encrypted = decrypter.encrypt(&plain).unwrap();
        assert_eq!(&encrypted[..16], RPGM_HEADER);
        assert_eq!(encrypted.len(), 116);
        assert_eq!(&encrypted[32..], &plain[16..]);
        assert_eq!(decrypter.decrypt(&encrypted).unwrap(), plain);
        assert_eq!(Decrypter::new().encrypt(&plain), Err(Error::KeyNotSet));
    }

    #[test]
    fn xor_header_needs_a_key_and_is_an_involution() {
        let mut buf = *b"0123456789abcdef";
        assert_eq!(Decrypter::new().xor_header(&mut buf), Err(Error::KeyNotSet));
        assert_eq!(&buf, b"0123456789abcdef");

        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        decrypter.xor_header(&mut buf).unwrap();
        assert_ne!(&buf, b"0123456789abcdef");
        decrypter.xor_header(&mut buf).unwrap();
        assert_eq!(&buf, b"0123456789abcdef");
    }
}

mod derivation {
    use super::*;
    #[cfg(feature = "alloc")]
    use rpgm_asset_decrypter_lib::encrypt;
    use rpgm_asset_decrypter_lib::{DEFAULT_KEY, Error, encrypt_in_place};

    #[cfg(feature = "alloc")]
    fn asset(name: &str) -> Vec<u8> {
        read(format!("./tests/assets/mz/{name}")).unwrap()
    }

    // An M4A whose type box is `ftyp_size` bytes long and is followed by named boxes at the given original offsets.
    fn m4a(ftyp_size: u32, boxes: &[(usize, u32, &[u8; 4])]) -> Vec<u8> {
        let mut plain = vec![0u8; 400];
        plain[..4].copy_from_slice(&ftyp_size.to_be_bytes());
        plain[4..12].copy_from_slice(b"ftypM4A ");
        for brand in plain[16..ftyp_size as usize].chunks_exact_mut(4) {
            brand.copy_from_slice(b"isom");
        }
        for &(offset, size, name) in boxes {
            plain[offset..offset + 4].copy_from_slice(&size.to_be_bytes());
            plain[offset + 4..offset + 8].copy_from_slice(name);
        }
        plain
    }

    // The file as it is on disk: the RPG Maker header and `plain` encrypted with the default key.
    fn on_disk(plain: &[u8]) -> Vec<u8> {
        let mut buffer = plain.to_vec();
        encrypt_in_place(&mut buffer, DEFAULT_KEY).unwrap();
        buffer.splice(0..0, RPGM_HEADER.to_owned());
        buffer
    }

    // The size of the type box as key recovery finds it, or the error it reports.
    fn guessed_ftyp_size(plain: &[u8]) -> Result<u32, Error> {
        let mut buffer = on_disk(plain);
        let decrypted = decrypt_in_place(&mut buffer, FileType::M4a)?;
        Ok(u32::from_be_bytes(decrypted[..4].try_into().unwrap()))
    }

    #[test]
    fn m4a_type_box_size_is_found_for_every_size_in_the_search_window() {
        // Long compatible brand lists used to push the next box out of the search window. Sizes 16..=264 are the ones
        // whose next box header lies inside the 256-byte window that starts at original offset 16.
        // Key recovery doesn't check the next box, so the sweep covers only the type box.
        for ftyp_size in (16..=264).step_by(4) {
            for box_size in 8..=400 - ftyp_size {
                assert_eq!(
                    guessed_ftyp_size(&m4a(ftyp_size, &[(ftyp_size as usize, box_size, b"moov")])),
                    Ok(ftyp_size),
                    "ftyp size {ftyp_size}, box size {box_size}"
                );
            }
        }
    }

    // iTunes ends the compatible brand list with a zero word, which is not the next box's size.
    #[test]
    fn m4a_zero_compatible_brand_is_not_a_box_boundary() {
        let mut plain = m4a(32, &[(32, 100, b"moov")]);
        plain[28..32].fill(0);
        assert_eq!(guessed_ftyp_size(&plain), Ok(32));
    }

    #[test]
    fn m4a_uses_the_first_box_boundary_even_for_an_unknown_box_and_a_malformed_size() {
        let mut plain = m4a(28, &[(28, 100, b"junk"), (52, 8, b"free"), (128, 100, b"mdat")]);
        assert_eq!(guessed_ftyp_size(&plain), Ok(28));
        assert_eq!(validate_content(&on_disk(&plain), FileType::M4a), Ok(()));
        // A malformed first size still marks the boundary: key recovery doesn't check it, validation does.
        plain[28..32].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(guessed_ftyp_size(&plain), Ok(28));
        assert_eq!(
            validate_content(&on_disk(&plain), FileType::M4a),
            Err(Error::InvalidContent)
        );
    }

    #[test]
    fn m4a_box_size_limit_is_inclusive() {
        // A box may end exactly at the end of the file, but not past it. Only validation checks this.
        assert_eq!(
            validate_content(&on_disk(&m4a(100, &[(100, 300, b"moov")])), FileType::M4a),
            Ok(())
        );
        assert_eq!(
            validate_content(&on_disk(&m4a(100, &[(100, 301, b"moov")])), FileType::M4a),
            Err(Error::InvalidContent)
        );
    }

    #[test]
    fn m4a_box_at_the_edge_of_the_search_window() {
        // The search covers 256 bytes from original offset 16, so the last box header that fits starts at 264.
        let edge = m4a(264, &[(264, 136, b"moov")]);
        assert_eq!(guessed_ftyp_size(&edge), Ok(264));
        assert_eq!(validate_content(&on_disk(&edge), FileType::M4a), Ok(()));

        // Key recovery finds this boundary, but its header lies past the search window, so validation rejects it.
        let past = m4a(268, &[(268, 132, b"moov")]);
        assert_eq!(guessed_ftyp_size(&past), Ok(268));
        assert_eq!(
            validate_content(&on_disk(&past), FileType::M4a),
            Err(Error::InvalidContent)
        );

        // 64 printable compatible brands fill all 256 bytes of the search window, leaving no box boundary inside it.
        assert_eq!(
            guessed_ftyp_size(&m4a(272, &[(272, 128, b"moov")])),
            Err(Error::InvalidContent)
        );
    }

    // Both layouts are decoded by FFmpeg, which RPG Maker's NW.js uses.
    #[test]
    fn m4a_box_after_ftyp_may_have_a_64_bit_size_or_run_to_the_end() {
        let large = |size: u64| {
            let mut plain = m4a(28, &[(28, 1, b"mdat")]);
            plain[36..44].copy_from_slice(&size.to_be_bytes());
            on_disk(&plain)
        };
        for (size, expected) in [
            (15, Err(Error::InvalidContent)),
            (16, Ok(())),
            (400 - 28, Ok(())),
            (400 - 27, Err(Error::InvalidContent)),
        ] {
            assert_eq!(validate_content(&large(size), FileType::M4a), expected, "size {size}");
        }

        let to_end = m4a(28, &[(28, 0, b"moov"), (36, 108, b"mvhd")]);
        assert_eq!(guessed_ftyp_size(&to_end), Ok(28));
        assert_eq!(validate_content(&on_disk(&to_end), FileType::M4a), Ok(()));
    }

    // The box after `ftyp` lies within 64 bytes in both fixture layouts, so the key needs no more of the file.
    #[cfg(feature = "alloc")]
    #[test]
    fn m4a_key_needs_only_a_prefix() {
        for name in ["m4a-moov-first.rpgmvm", "m4a-moov-last.rpgmvm"] {
            let file = read(format!("./tests/assets/variants/{name}")).unwrap();
            let whole = Decrypter::new()
                .set_key_from_content(&file, FileType::M4a)
                .map(str::to_owned);
            let prefix = Decrypter::new()
                .set_key_from_content(&file[..64], FileType::M4a)
                .map(str::to_owned);
            assert_eq!(prefix, whole, "{name}");
        }
    }

    #[test]
    fn m4a_prefix_without_a_box_after_ftyp_is_unexpected_eof() {
        let mut truncated = RPGM_HEADER.to_vec();
        truncated.resize(32, 0);
        truncated.extend_from_slice(b"M4A isom");

        for len in [32, 35, truncated.len()] {
            assert_eq!(
                Decrypter::new().set_key_from_content(&truncated[..len], FileType::M4a),
                Err(Error::UnexpectedEOF),
                "len {len}"
            );
        }
    }

    // A PNG's width passes as a box size; its height isn't a box name. Validation rejects it, key recovery doesn't check.
    #[test]
    fn png_is_not_accepted_as_m4a() {
        for path in [MV_PNG_DEFAULT, MZ_PNG_ABOBA] {
            assert_eq!(
                validate_content(&read(path).unwrap(), FileType::M4a),
                Err(Error::InvalidContent),
                "{path}"
            );
        }
    }

    #[test]
    fn garbage_does_not_derive_a_key() {
        let mut file = RPGM_HEADER.to_vec();
        file.resize(300, 0);

        // Ogg's second page must start with `OggS`, which zeros don't have.
        let mut decrypter = Decrypter::new();
        assert_eq!(
            decrypter.set_key_from_content(&file, FileType::Ogg),
            Err(Error::InvalidContent)
        );
        assert_eq!(decrypter.key(), None);
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn short_png_is_an_error() {
        // The header alone, and the header followed by fewer than the 16 bytes that key recovery reads.
        for length in [RPGM_HEADER.len(), 31] {
            let mut file = RPGM_HEADER.to_vec();
            file.resize(length, 0);
            assert_eq!(
                decrypt(&file, FileType::Png),
                Err(Error::UnexpectedEOF),
                "length {length}"
            );
        }

        // Validation also needs the bytes up to the end of IHDR.
        let mut file = RPGM_HEADER.to_vec();
        file.resize(40, 0);
        assert_eq!(validate_content(&file, FileType::Png), Err(Error::UnexpectedEOF));

        // With a key, only a payload is needed.
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        assert_eq!(decrypter.decrypt(RPGM_HEADER), Err(Error::UnexpectedEOF));
    }

    #[test]
    fn failed_key_derivation_keeps_the_previous_key() {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

        let mut garbage = RPGM_HEADER.to_vec();
        garbage.resize(300, 0);
        assert!(decrypter.set_key_from_content(&garbage, FileType::Ogg).is_err());
        assert!(decrypter.set_key_from_content(b"nope", FileType::Png).is_err());
        assert_eq!(decrypter.key(), Some(DEFAULT_KEY));
    }

    #[test]
    fn key_is_always_lowercase() {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&DEFAULT_KEY.to_uppercase()).unwrap();
        assert_eq!(decrypter.key(), Some(DEFAULT_KEY));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn free_functions_roundtrip_and_reject_bad_keys() {
        let original = asset("test-default.png_");
        let decrypted = decrypt(&original, FileType::Png).unwrap();
        assert_eq!(&decrypted[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(encrypt(&decrypted, DEFAULT_KEY).unwrap(), original);

        let mut buf = original.clone();
        assert_eq!(decrypt_in_place(&mut buf, FileType::Png).unwrap(), decrypted);

        let mut payload = decrypted.clone();
        encrypt_in_place(&mut payload, DEFAULT_KEY).unwrap();
        assert_eq!(payload, original[16..]);

        assert_eq!(encrypt(&decrypted, "short"), Err(Error::InvalidKeyLength));
        assert_eq!(encrypt_in_place(&mut payload, &"z".repeat(32)), Err(Error::InvalidKey));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn encrypt_accepts_any_content() {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

        let png = decrypt(&asset("test-default.png_"), FileType::Png).unwrap();
        let contents: [&[u8]; 3] = [b"x", b"not a png at all", &png];
        for content in contents {
            let encrypted = decrypter.encrypt(content).unwrap();
            assert_eq!(&encrypted[..RPGM_HEADER.len()], RPGM_HEADER);
            assert_eq!(decrypter.decrypt(&encrypted).unwrap(), content);

            let mut buf = content.to_vec();
            decrypter.encrypt_in_place(&mut buf).unwrap();
            assert_eq!(buf, encrypted[RPGM_HEADER.len()..]);
        }
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn a_keyed_decrypter_is_shared_between_threads_and_clones_are_independent() {
        let original = asset("test-aboba.png_");

        let mut decrypter = Decrypter::new();
        assert_eq!(decrypter.decrypt(&original), Err(Error::KeyNotSet));
        decrypter.set_key_from_content(&original, FileType::Png).unwrap();
        let expected = decrypter.decrypt(&original).unwrap();

        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    assert_eq!(decrypter.decrypt(&original).unwrap(), expected);

                    let mut buf = original.clone();
                    assert_eq!(decrypter.decrypt_in_place(&mut buf).unwrap(), expected);
                });
            }
        });

        let mut clone = decrypter;
        assert_eq!(clone.key(), decrypter.key());
        clone.set_key_from_str(DEFAULT_KEY).unwrap();
        assert_eq!(decrypter.key(), Some(ABOBA_KEY));
    }

    #[test]
    fn file_type_helpers() {
        assert_eq!("rpgmvm".parse(), Ok(FileType::M4a));
        assert_eq!("txt".parse::<FileType>(), Err(Error::UnsupportedExtension));

        for (file_type, extension) in [(FileType::Png, "png"), (FileType::Ogg, "ogg"), (FileType::M4a, "m4a")] {
            assert_eq!(file_type.to_string(), extension);
            assert_eq!(file_type.decrypted_extension(), extension);
            assert_eq!(file_type.encrypted_extension(true).parse(), Ok(file_type));
            assert_eq!(file_type.encrypted_extension(false).parse(), Ok(file_type));
        }
        assert_eq!(FileType::Png.encrypted_extension(false), "rpgmvp");
        assert_eq!(FileType::Ogg.encrypted_extension(true), "ogg_");
    }

    #[test]
    fn each_error_displays_its_own_message() {
        let variants = [
            Error::KeyNotSet,
            Error::InvalidKeyLength,
            Error::InvalidKey,
            Error::InvalidHeader,
            Error::UnexpectedEOF,
            Error::InvalidContent,
            Error::UnsupportedExtension,
        ];
        let messages: std::collections::HashSet<String> = variants
            .iter()
            .map(|error| {
                let msg = error.to_string();
                assert!(!msg.trim().is_empty(), "{error:?} produced an empty Display message");
                msg
            })
            .collect();
        assert_eq!(messages.len(), variants.len());
    }
}

mod validation {
    use super::*;
    #[cfg(feature = "alloc")]
    use rpgm_asset_decrypter_lib::DEFAULT_KEY;
    use rpgm_asset_decrypter_lib::{DECRYPTED_ASSET_EXTS, ENCRYPTED_ASSET_EXTS, Error};

    // Offset of the second Ogg page: the first page's header, segment table and body come before it.
    fn second_ogg_page(file: &[u8]) -> usize {
        let segments = &file[16 + 27..][..usize::from(file[16 + 26])];
        16 + 27 + segments.len() + segments.iter().map(|&len| usize::from(len)).sum::<usize>()
    }

    // The PNG fixture with its IHDR fields (bit depth, color type, compression, filter, interlace) replaced.
    #[cfg(feature = "alloc")]
    fn png_with_ihdr(ihdr: [u8; 5]) -> Vec<u8> {
        let mut plain = decrypt(&read(MZ_PNG_DEFAULT).unwrap(), FileType::Png).unwrap();
        plain[24..29].copy_from_slice(&ihdr);

        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        decrypter.encrypt(&plain).unwrap()
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn invalid_header_is_reported_by_every_entry_point() {
        let file = vec![0u8; 300];
        assert_eq!(decrypt(&[], FileType::Png), Err(Error::InvalidHeader));

        for file_type in [FileType::Png, FileType::Ogg, FileType::M4a] {
            assert_eq!(decrypt(&file, file_type), Err(Error::InvalidHeader), "{file_type}");
            assert_eq!(
                validate_content(&file, file_type),
                Err(Error::InvalidHeader),
                "{file_type}"
            );
            assert_eq!(
                Decrypter::new().set_key_from_content(&file, file_type),
                Err(Error::InvalidHeader),
                "{file_type}"
            );

            let mut buffer = file.clone();
            assert_eq!(
                decrypt_in_place(&mut buffer, file_type),
                Err(Error::InvalidHeader),
                "{file_type}"
            );
            assert_eq!(buffer, file);
        }

        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        assert_eq!(decrypter.decrypt(&file), Err(Error::InvalidHeader));
    }

    // Key recovery doesn't check the IHDR fields, so each invalid file still derives the key. Validation rejects it.
    #[cfg(feature = "alloc")]
    #[test]
    fn png_ihdr_fields_are_checked() {
        let original = read(MZ_PNG_DEFAULT).unwrap();
        let plain = decrypt(&original, FileType::Png).unwrap();
        let valid: [u8; 5] = plain[24..29].try_into().unwrap();
        assert_eq!(validate_content(&original, FileType::Png), Ok(()));
        assert_eq!(validate_content(&png_with_ihdr(valid), FileType::Png), Ok(()));

        // One invalid value per field: bit depth, color type, compression method, filter method, interlace method.
        for (field, value) in [(0, 0), (1, 1), (2, 1), (3, 1), (4, 2)] {
            let mut ihdr = valid;
            ihdr[field] = value;
            let file = png_with_ihdr(ihdr);
            assert_eq!(
                validate_content(&file, FileType::Png),
                Err(Error::InvalidContent),
                "field {field}"
            );
            assert_eq!(
                Decrypter::new().set_key_from_content(&file, FileType::Png),
                Ok(DEFAULT_KEY),
                "field {field}"
            );
        }
    }

    #[test]
    fn ogg_second_page_must_start_with_oggs() {
        let mut file = read(MZ_OGG_DEFAULT).unwrap();
        let second = second_ogg_page(&file);
        assert_eq!(&file[second..][..4], b"OggS");

        file[second] = b'X';
        assert_eq!(
            Decrypter::new().set_key_from_content(&file, FileType::Ogg),
            Err(Error::InvalidContent)
        );
    }

    // Key recovery doesn't check these fields, so validation is the only thing that rejects them.
    #[test]
    fn ogg_pages_must_agree_on_serial_and_start_at_sequence_zero() {
        let original = read(MZ_OGG_DEFAULT).unwrap();
        assert_eq!(validate_content(&original, FileType::Ogg), Ok(()));
        let second = second_ogg_page(&original);

        // Non-zero sequence number on page 1 (file offsets 34..38).
        let mut bad_seq = original.clone();
        bad_seq[34] = 1;
        assert_eq!(validate_content(&bad_seq, FileType::Ogg), Err(Error::InvalidContent));
        assert!(Decrypter::new().set_key_from_content(&bad_seq, FileType::Ogg).is_ok());

        // Different upper 16 serial bits between page 1 (offsets 32..34) and page 2 (second + 16..second + 18).
        let mut bad_serial = original;
        bad_serial[second + 16] ^= 1;
        assert_eq!(validate_content(&bad_serial, FileType::Ogg), Err(Error::InvalidContent));
        assert!(
            Decrypter::new()
                .set_key_from_content(&bad_serial, FileType::Ogg)
                .is_ok()
        );
    }

    #[test]
    fn valid_fixtures_validate() {
        for (path, file_type) in [
            (MZ_PNG_DEFAULT, FileType::Png),
            (MZ_OGG_DEFAULT, FileType::Ogg),
            (MZ_M4A_DEFAULT, FileType::M4a),
        ] {
            let file = read(path).unwrap();
            assert_eq!(validate_content(&file, file_type), Ok(()), "{path}");
            let prefix_len = match file_type {
                FileType::Png => 45,
                FileType::M4a => 288,
                _ => file.len(),
            };
            assert_eq!(
                rpgm_asset_decrypter_lib::validate_content_prefix(
                    &file[..file.len().min(prefix_len)],
                    file.len() as u64,
                    file_type,
                ),
                Ok(()),
                "{path}"
            );
        }

        // An M4A box that fits in `total_len` passes even when only a 288-byte prefix is supplied, and fails if
        // `total_len` is smaller than the box.
        let m4a = read("./tests/assets/variants/m4a-moov-first.rpgmvm").unwrap();
        assert_eq!(
            rpgm_asset_decrypter_lib::validate_content_prefix(&m4a[..288], m4a.len() as u64, FileType::M4a),
            Ok(())
        );
        assert_eq!(
            rpgm_asset_decrypter_lib::validate_content_prefix(&m4a[..288], 288, FileType::M4a),
            Err(Error::InvalidContent)
        );
    }

    // Used to panic on slicing past the end of the file.
    #[cfg(feature = "alloc")]
    #[test]
    fn truncated_ogg_before_the_end_of_its_second_page_is_unexpected_eof() {
        let file = read(MZ_OGG_DEFAULT).unwrap();
        let second = second_ogg_page(&file);
        let header_end = second + 27 + usize::from(file[second + 26]);
        let body_len = file[second + 27..header_end]
            .iter()
            .map(|&len| usize::from(len))
            .sum::<usize>();
        let page_end = header_end + body_len;

        for len in 16..page_end {
            assert_eq!(
                decrypt(&file[..len], FileType::Ogg),
                Err(Error::UnexpectedEOF),
                "len {len}"
            );
        }
        assert!(decrypt(&file[..page_end], FileType::Ogg).is_ok());
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn encrypting_nothing_is_rejected() {
        let mut decrypter = Decrypter::new();
        assert_eq!(decrypter.encrypt(&[]), Err(Error::KeyNotSet));
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        assert_eq!(decrypter.encrypt(&[]), Err(Error::UnexpectedEOF));
        assert_eq!(
            rpgm_asset_decrypter_lib::encrypt(&[], DEFAULT_KEY),
            Err(Error::UnexpectedEOF)
        );
        assert!(decrypter.encrypt(&[0]).is_ok());
    }

    // A prefix that ends before the M4A box boundary needs more bytes; it is not a different file type.
    #[test]
    fn short_m4a_prefix_is_unexpected_eof() {
        let file = read(MZ_M4A_DEFAULT).unwrap();
        for len in 32..40 {
            assert_eq!(
                Decrypter::new().set_key_from_content(&file[..len], FileType::M4a),
                Err(Error::UnexpectedEOF),
                "len {len}"
            );
            assert_eq!(
                rpgm_asset_decrypter_lib::validate_content_prefix(&file[..len], file.len() as u64, FileType::M4a),
                Err(Error::UnexpectedEOF),
                "len {len}"
            );
        }
    }

    #[test]
    fn file_type_predicates_and_extension_tables() {
        assert!(FileType::Png.is_png() && !FileType::Png.is_ogg() && !FileType::Png.is_m4a());
        assert!(!FileType::Ogg.is_png() && FileType::Ogg.is_ogg() && !FileType::Ogg.is_m4a());
        assert!(!FileType::M4a.is_png() && !FileType::M4a.is_ogg() && FileType::M4a.is_m4a());

        for file_type in [FileType::Png, FileType::Ogg, FileType::M4a] {
            assert!(ENCRYPTED_ASSET_EXTS.contains(&file_type.encrypted_extension(true)));
            assert!(ENCRYPTED_ASSET_EXTS.contains(&file_type.encrypted_extension(false)));
            assert!(DECRYPTED_ASSET_EXTS.contains(&file_type.decrypted_extension()));
        }
    }

    #[test]
    fn check_plain_looks_at_the_magic_bytes() {
        assert_eq!(FileType::Png.check_plain(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"), Ok(()));
        assert_eq!(
            FileType::Png.check_plain(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHD"),
            Err(Error::UnexpectedEOF)
        );
        assert_eq!(
            FileType::Png.check_plain(b"\x89PNG\r\n\x1a\n\0\0\0\x04CgBI"),
            Err(Error::InvalidContent)
        );
        assert_eq!(FileType::Ogg.check_plain(b"OggS\0\0"), Ok(()));
        assert_eq!(FileType::M4a.check_plain(b"\0\0\0\x1cftypM4A "), Ok(()));
        assert_eq!(FileType::M4a.check_plain(b"\0\0\0\x1c"), Err(Error::UnexpectedEOF));
        assert_eq!(FileType::M4a.check_plain(b"\0\0\0\x1cfree"), Err(Error::InvalidContent));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn in_place_errors_leave_the_buffer_alone() {
        let plain = decrypt(&read(MZ_PNG_DEFAULT).unwrap(), FileType::Png).unwrap();
        let mut buffer = plain.clone();
        assert_eq!(Decrypter::new().encrypt_in_place(&mut buffer), Err(Error::KeyNotSet));
        assert_eq!(buffer, plain);

        let other = read(MZ_PNG_ABOBA).unwrap();
        let mut buffer = other.clone();
        assert_eq!(Decrypter::new().decrypt_in_place(&mut buffer), Err(Error::KeyNotSet));
        assert_eq!(buffer, other);

        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
        let mut header_only = RPGM_HEADER.to_vec();
        assert_eq!(decrypter.decrypt_in_place(&mut header_only), Err(Error::UnexpectedEOF));
        assert_eq!(header_only, RPGM_HEADER);
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn decrypt_uses_the_set_key_without_checking_content() {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

        // Another project's file: no error, and the output isn't a PNG.
        let other = read(MZ_PNG_ABOBA).unwrap();
        assert!(!is_valid_png(&decrypter.decrypt(&other).unwrap()));
        assert_eq!(decrypter.key(), Some(DEFAULT_KEY));
    }

    // `TryFrom<&OsStr>` exists only with the `std` feature, so this test is skipped in `no_std` and `alloc` builds.
    #[cfg(all(unix, feature = "std"))]
    #[test]
    fn non_utf8_extension_is_unsupported() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        assert_eq!(
            FileType::try_from(OsStr::from_bytes(b"\xffpng")),
            Err(Error::UnsupportedExtension)
        );
    }

    #[cfg(all(windows, feature = "std"))]
    #[test]
    fn non_utf8_extension_is_unsupported() {
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        // A lone surrogate is not valid UTF-16, so the name has no UTF-8 form.
        assert_eq!(
            FileType::try_from(OsString::from_wide(&[0xD800]).as_os_str()),
            Err(Error::UnsupportedExtension)
        );
    }
}
