//! Validates and decrypts the input as every file type, and uses it as a key. The input is the raw file, so any asset
//! is a seed.

use rpgm_asset_decrypter_lib::{
    Decrypter, FileType, HEADER_LENGTH, decrypt, decrypt_in_place, validate_content, validate_content_prefix,
};
use std::fmt::Write as _;

fn main() {
    afl::fuzz!(|data: &[u8]| {
        for file_type in [FileType::Png, FileType::Ogg, FileType::M4a] {
            decrypt_as(data, file_type);
        }
        keys(data);
    });
}

fn decrypt_as(file: &[u8], file_type: FileType) {
    let first = decrypt(file, file_type);

    // Key recovery and validation may be given just the prefix they read (the bindings pass nothing more): the result
    // must be the whole file's.
    let key_prefix = &file[..file.len().min(file_type.key_prefix_len())];
    if let Ok(key) = Decrypter::new().set_key_from_content(key_prefix, file_type) {
        assert!(
            Decrypter::new().set_key_from_content(file, file_type) == Ok(key),
            "a prefix of the file gave another key"
        );
    }

    let validate_prefix = &file[..file.len().min(file_type.validate_prefix_len())];
    assert!(
        validate_content_prefix(validate_prefix, file.len() as u64, file_type) == validate_content(file, file_type),
        "validating a prefix of the file disagrees with validating the file"
    );

    // Validation reads everything key recovery reads, so a file that passes it must decrypt.
    if validate_content(file, file_type).is_ok() {
        assert!(first.is_ok(), "a validated file failed to decrypt");
    }

    let mut in_place = file.to_vec();
    let in_place_result = decrypt_in_place(&mut in_place, file_type).map(<[u8]>::to_vec);

    // A failed decryption must leave the buffer alone.
    if in_place_result.is_err() {
        assert!(in_place == file, "failed decrypt_in_place modified the buffer");
    }

    // The same file encrypted with another key must decrypt to the same plaintext.
    if let Ok(plain) = &first {
        let mut other = file.to_vec();
        for byte in &mut other[HEADER_LENGTH..HEADER_LENGTH * 2] {
            *byte ^= 0x5a;
        }
        assert!(
            decrypt(&other, file_type).as_ref() == Ok(plain),
            "deriving another key changed the result"
        );
    }

    assert!(first == in_place_result, "decrypt and decrypt_in_place disagree");
    let Ok(first) = first else {
        return;
    };

    // The key is rebuilt from the type's magic bytes, so the decrypted file must start with them.
    assert!(
        file_type.check_plain(&first).is_ok(),
        "the decrypted file lacks its magic bytes"
    );

    // A decrypter keyed from the file must agree with the one-shot call.
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_content(file, file_type).unwrap();
    assert!(
        decrypter.decrypt(file).as_ref() == Ok(&first),
        "Decrypter::decrypt disagrees"
    );

    // Encrypting with the key just derived must give the original file back.
    assert!(
        decrypter.encrypt(&first).unwrap() == file,
        "encrypt(decrypt(file)) != file"
    );
}

// The bytes PNG, Ogg and M4A files start with.
const MAGICS: [&[u8]; 3] = [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR", b"OggS", b"\0\0\0\x1cftypM4A "];

// Whatever the key is, a file of every type encrypted with it must decrypt back to the original.
fn assert_round_trip(decrypter: &Decrypter, body: &[u8]) {
    for magic in MAGICS {
        let plain = [magic, body].concat();
        let encrypted = decrypter.encrypt(&plain).unwrap();
        assert!(decrypter.decrypt(&encrypted).unwrap() == plain);
    }
}

fn keys(input: &[u8]) {
    // Any UTF-8 input as a key string: accepted only as 32 hex digits, and stored in lowercase.
    if let Ok(key) = std::str::from_utf8(input) {
        let mut decrypter = Decrypter::new();
        if decrypter.set_key_from_str(key).is_ok() {
            let stored = decrypter.key().unwrap();
            assert!(stored.eq_ignore_ascii_case(key) && stored.bytes().all(|byte| !byte.is_ascii_uppercase()));
            assert_round_trip(&decrypter, input);
        }
    }

    // Any 16 bytes are a valid key once hex-encoded.
    if input.len() >= 16 {
        let (key, body) = input.split_at(16);
        let hex: String = key.iter().fold(String::with_capacity(key.len() * 2), |mut out, byte| {
            write!(out, "{byte:02x}").unwrap();
            out
        });

        let mut decrypter = Decrypter::new();
        decrypter.set_key_from_str(&hex).unwrap();
        assert_eq!(decrypter.key(), Some(hex.as_str()));
        assert_round_trip(&decrypter, body);
    }
}
