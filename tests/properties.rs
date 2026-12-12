#![allow(
    clippy::cast_possible_truncation,
    reason = "Fixture values are bounded or intentionally reduced to wire-format bytes."
)]
#[cfg(feature = "alloc")]
use proptest::{array::uniform4, collection::vec, sample::select};
use proptest::{prelude::*, test_runner::Config as ProptestConfig};
use rpgm_asset_decrypter_lib::{Decrypter, Error};
#[cfg(feature = "alloc")]
use rpgm_asset_decrypter_lib::{FileType, RPGM_HEADER, decrypt, decrypt_in_place};
use std::fmt::Write as _;

#[cfg(feature = "alloc")]
const DEFAULT_KEY: &str = "d41d8cd98f00b204e9800998ecf8427e";

#[cfg(feature = "alloc")]
fn file_type() -> impl Strategy<Value = FileType> {
    select(vec![FileType::Png, FileType::Ogg, FileType::M4a])
}

#[cfg(feature = "alloc")]
fn key_hex(key: &[u8; 16]) -> String {
    key.iter().fold(String::with_capacity(key.len() * 2), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

// The bytes every file of `file_type` starts with, followed by `body`.
#[cfg(feature = "alloc")]
fn with_magic(file_type: FileType, body: &[u8]) -> Vec<u8> {
    let magic: &[u8] = match file_type {
        FileType::Png => b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR",
        FileType::Ogg => b"OggS",
        _ => b"\0\0\0\x1cftypM4A ",
    };
    [magic, body].concat()
}

// A PNG whose IHDR passes the checker: the signature, the IHDR chunk header and fields, then `tail`.
#[cfg(feature = "alloc")]
fn png(depth: u8, color: u8, interlace: u8, width: u32, height: u32, tail: &[u8]) -> Vec<u8> {
    let mut plain = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    plain.extend_from_slice(&width.to_be_bytes());
    plain.extend_from_slice(&height.to_be_bytes());
    plain.extend_from_slice(&[depth, color, 0, 0, interlace]);
    plain.extend_from_slice(tail);
    plain
}

// A two-page Ogg stream sharing `serial`, with arbitrary segment tables on both pages.
#[cfg(feature = "alloc")]
fn ogg(serial: u32, seg1: &[u8], seg2: &[u8], tail: &[u8]) -> Vec<u8> {
    let append_page = |out: &mut Vec<u8>, flags: u8, seq: u32, segments: &[u8]| {
        out.extend_from_slice(b"OggS");
        out.push(0);
        out.push(flags);
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(&serial.to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.push(segments.len() as u8);
        out.extend_from_slice(segments);
        let body_len: usize = segments.iter().map(|&n| usize::from(n)).sum();
        out.resize(out.len() + body_len, 0xA5);
    };

    let mut plain = Vec::new();
    append_page(&mut plain, 0x02, 0, seg1);
    append_page(&mut plain, 0x00, 1, seg2);
    plain.extend_from_slice(tail);
    plain
}

// An M4A with `brands` printable compatible brands in `ftyp`, followed by a box of `8 + next_box_body` bytes.
#[cfg(feature = "alloc")]
fn m4a(brands: &[[u8; 4]], next_box_body: usize, tail: &[u8]) -> Vec<u8> {
    let ftyp_size = (16 + brands.len() * 4) as u32;
    let next_size = (8 + next_box_body) as u32;
    let mut plain = Vec::new();
    plain.extend_from_slice(&ftyp_size.to_be_bytes());
    plain.extend_from_slice(b"ftypM4A \0\0\x02\0");
    for brand in brands {
        plain.extend_from_slice(brand);
    }
    plain.extend_from_slice(&next_size.to_be_bytes());
    plain.extend_from_slice(b"moov");
    plain.resize(plain.len() + next_box_body, 0);
    plain.extend_from_slice(tail);
    plain
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(if cfg!(miri) { 4 } else { 256 }))]

    // Any key and any content survive encrypt, then decrypt. The copying and in-place paths agree with each other.
    #[cfg(feature = "alloc")]
    #[test]
    fn encrypt_then_decrypt_restores_the_content(
        key in any::<[u8; 16]>(),
        file_type in file_type(),
        body in vec(any::<u8>(), 0..512),
    ) {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&key_hex(&key)).unwrap();
        let plain = with_magic(file_type, &body);

        let encrypted = decrypter.encrypt(&plain).unwrap();
        let decrypted = decrypter.decrypt(&encrypted).unwrap();
        prop_assert_eq!(&decrypted[..], &plain[..]);

        let mut in_place = encrypted.clone();
        let restored = decrypter.decrypt_in_place(&mut in_place).unwrap();
        prop_assert_eq!(restored, &plain[..]);

        let mut payload = plain;
        decrypter.encrypt_in_place(&mut payload).unwrap();
        prop_assert_eq!(&payload[..], &encrypted[RPGM_HEADER.len()..]);
    }

    // The key is recovered exactly from any PNG with a valid IHDR, whatever follows the header.
    #[cfg(feature = "alloc")]
    #[test]
    fn png_key_is_recovered_from_its_header(
        key in any::<[u8; 16]>(),
        depth in select(vec![1u8, 2, 4, 8, 16]),
        color in select(vec![0u8, 2, 3, 4, 6]),
        interlace in 0u8..=1,
        width in any::<u32>(),
        height in any::<u32>(),
        tail in vec(any::<u8>(), 0..256),
    ) {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&key_hex(&key)).unwrap();
        let plain = png(depth, color, interlace, width, height, &tail);
        let encrypted = decrypter.encrypt(&plain).unwrap();

        let derived = Decrypter::new().set_key_from_content(&encrypted, FileType::Png).map(str::to_owned);
        prop_assert_eq!(derived, Ok(key_hex(&key)));
        prop_assert_eq!(decrypt(&encrypted, FileType::Png).unwrap(), plain);
    }

    // The key is recovered exactly from any two-page Ogg stream sharing a serial number.
    #[cfg(feature = "alloc")]
    #[test]
    fn ogg_key_is_recovered_from_two_pages(
        key in any::<[u8; 16]>(),
        serial in any::<u32>(),
        seg1 in vec(0u8..=32, 1..=8),
        seg2 in vec(0u8..=32, 1..=8),
        tail in vec(any::<u8>(), 0..64),
    ) {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&key_hex(&key)).unwrap();
        let plain = ogg(serial, &seg1, &seg2, &tail);
        let encrypted = decrypter.encrypt(&plain).unwrap();

        let derived = Decrypter::new().set_key_from_content(&encrypted, FileType::Ogg).map(str::to_owned);
        prop_assert_eq!(derived, Ok(key_hex(&key)));
        prop_assert_eq!(decrypt(&encrypted, FileType::Ogg).unwrap(), plain);
    }

    // M4A key recovery finds any `ftyp` boundary within the 256-byte search window.
    #[cfg(feature = "alloc")]
    #[test]
    fn m4a_key_is_recovered_across_ftyp_sizes(
        key in any::<[u8; 16]>(),
        brands in vec(uniform4(b' '..=b'~'), 0..=62),
        next_box_body in 0usize..=128,
        tail in vec(any::<u8>(), 0..64),
    ) {
        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&key_hex(&key)).unwrap();
        let plain = m4a(&brands, next_box_body, &tail);
        let encrypted = decrypter.encrypt(&plain).unwrap();

        let derived = Decrypter::new().set_key_from_content(&encrypted, FileType::M4a).map(str::to_owned);
        prop_assert_eq!(derived, Ok(key_hex(&key)));
        prop_assert_eq!(decrypt(&encrypted, FileType::M4a).unwrap(), plain);
    }

    // Arbitrary bytes, with or without the RPG Maker header, never panic. A failed in-place call leaves the buffer alone.
    #[cfg(feature = "alloc")]
    #[test]
    fn arbitrary_input_never_panics(
        file_type in file_type(),
        body in vec(any::<u8>(), 0..600),
        framed in any::<bool>(),
    ) {
        let input = if framed { [RPGM_HEADER, &body[..]].concat() } else { body };

        let copied = decrypt(&input, file_type);
        let mut buffer = input.clone();
        let in_place = decrypt_in_place(&mut buffer, file_type).map(<[u8]>::to_vec);
        let failed = in_place.is_err();
        prop_assert_eq!(copied, in_place);
        if failed {
            prop_assert_eq!(&buffer, &input);
        }

        let _ = Decrypter::new().set_key_from_content(&input, file_type);
        let mut keyed = Decrypter::new();
        keyed.set_key_from_str(DEFAULT_KEY).unwrap();
        let _ = keyed.decrypt(&input);
        let _ = keyed.encrypt(&input);
    }

    // A key string is accepted exactly when it is 32 hexadecimal digits, in either case; otherwise the error names why.
    #[test]
    fn key_string_is_accepted_exactly_when_it_is_32_hex_digits(
        key in prop_oneof![
            any::<String>(),
            "[0-9a-fA-F]{32}",
            "[0-9a-fA-F]{0,31}",
            "[0-9a-fA-F]{33,64}",
            ("[0-9a-fA-F]{32}", 0usize..32, "[g-zG-Z!-/]").prop_map(|(mut key, at, bad)| {
                key.replace_range(at..=at, &bad);
                key
            }),
        ],
    ) {
        let expected = if key.len() != 32 {
            Err(Error::InvalidKeyLength)
        } else if key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            Ok(())
        } else {
            Err(Error::InvalidKey)
        };
        prop_assert_eq!(Decrypter::new().set_key_from_str(&key), expected);
    }
}
