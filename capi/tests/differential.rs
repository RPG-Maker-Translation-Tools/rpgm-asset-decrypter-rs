//! The C ABI and the Rust API must agree on every input, and both must match [`reference_payload`], which states the
//! format directly: the first 16 bytes of a payload are`XORed`d with the key, and the rest is stored as it is.
use proptest::{collection::vec, prelude::*, sample::select, test_runner::Config as ProptestConfig};
use rpgm_asset_decrypter_lib::{Error, FileType, HEADER_LENGTH, RPGM_HEADER, decrypt_in_place, encrypt_in_place};
use rpgmasd::{
    RPGMASD_FILE_TYPE_M4A, RPGMASD_FILE_TYPE_OGG, RPGMASD_FILE_TYPE_PNG, RPGMASD_KEY_BUFFER_LENGTH, RpgmasdDecrypter,
    RpgmasdStatus, rpgmasd_decrypt_asset_in_place, rpgmasd_decrypter_decrypt_in_place,
    rpgmasd_decrypter_encrypt_in_place, rpgmasd_decrypter_encrypt_into, rpgmasd_decrypter_init,
    rpgmasd_decrypter_set_key_from_content, rpgmasd_decrypter_set_key_from_str, rpgmasd_decrypter_xor_header,
    rpgmasd_encrypt_asset_in_place,
};
use std::fmt::Write as _;
use std::{
    ffi::{CString, c_char},
    mem::MaybeUninit,
};

fn file_types() -> impl Strategy<Value = (u32, FileType)> {
    select(vec![
        (RPGMASD_FILE_TYPE_PNG, FileType::Png),
        (RPGMASD_FILE_TYPE_OGG, FileType::Ogg),
        (RPGMASD_FILE_TYPE_M4A, FileType::M4a),
    ])
}

fn key_hex(key: &[u8; 16]) -> String {
    key.iter().fold(String::with_capacity(key.len() * 2), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

// A PNG whose IHDR passes the checker (8-bit RGBA, not interlaced), followed by `tail`.
fn png(width: u32, height: u32, tail: &[u8]) -> Vec<u8> {
    let mut plain = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    plain.extend_from_slice(&width.to_be_bytes());
    plain.extend_from_slice(&height.to_be_bytes());
    plain.extend_from_slice(&[8, 6, 0, 0, 0]);
    plain.extend_from_slice(tail);
    plain
}

// The payload as the format describes it: the first 16 bytes XORed with the key, the rest unchanged.
fn reference_payload(payload: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let (head, tail) = payload.split_at(payload.len().min(16));
    let mut out: Vec<u8> = head.iter().zip(key).map(|(byte, key)| byte ^ key).collect();
    out.extend_from_slice(tail);
    out
}

// The status the C ABI reports for each error a decryption of framed bytes can end in.
fn expected_status(error: &Error) -> RpgmasdStatus {
    match error {
        Error::InvalidHeader => RpgmasdStatus::InvalidHeader,
        Error::UnexpectedEOF => RpgmasdStatus::UnexpectedEof,
        Error::InvalidContent => RpgmasdStatus::InvalidContent,
        other => unreachable!("{other:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(if cfg!(miri) { 4 } else { 256 }))]

    // Encrypting in place gives the same result through the C ABI and the Rust API, and both match the reference.
    // The key is valid, so all of them always succeed, whatever the content.
    #[test]
    fn encrypt_in_place_agrees_across_the_c_abi_and_the_rust_api(
        key in any::<[u8; 16]>(),
        plain in vec(any::<u8>(), 0..256),
    ) {
        let key_hex = key_hex(&key);
        let key_c = CString::new(key_hex.as_bytes()).unwrap();

        let mut rust = plain.clone();
        let rust_result = encrypt_in_place(&mut rust, &key_hex);

        let mut c = plain.clone();
        // SAFETY: `c` is readable and writable for `c.len()` bytes and nothing else touches it during the call;
        // `key_c` is a NUL-terminated string that lives past the call.
        let status = unsafe { rpgmasd_encrypt_asset_in_place(c.as_mut_ptr(), c.len(), key_c.as_ptr()) };

        prop_assert_eq!(rust_result, Ok(()));
        prop_assert_eq!(status, RpgmasdStatus::Ok);
        prop_assert_eq!(&c, &reference_payload(&plain, &key));
        prop_assert_eq!(&c, &rust);

        // Handle-based encrypt_in_place, encrypt_into, and decrypt_in_place must also agree.
        let mut slot = MaybeUninit::<RpgmasdDecrypter>::uninit();
        let mut handle_in_place = plain.clone();
        let mut framed = vec![0u8; HEADER_LENGTH + plain.len()];
        let mut written = 0usize;
        unsafe {
            prop_assert_eq!(rpgmasd_decrypter_init(slot.as_mut_ptr()), RpgmasdStatus::Ok);
            prop_assert_eq!(
                rpgmasd_decrypter_set_key_from_str(slot.as_mut_ptr(), key_c.as_ptr()),
                RpgmasdStatus::Ok
            );
            prop_assert_eq!(
                rpgmasd_decrypter_encrypt_in_place(slot.as_ptr(), handle_in_place.as_mut_ptr(), handle_in_place.len()),
                RpgmasdStatus::Ok
            );
            let mut xor_buf = plain.clone();
            prop_assert_eq!(
                rpgmasd_decrypter_xor_header(slot.as_ptr(), xor_buf.as_mut_ptr(), xor_buf.len()),
                RpgmasdStatus::Ok
            );
            prop_assert_eq!(&xor_buf, &c);
            prop_assert_eq!(
                rpgmasd_decrypter_xor_header(slot.as_ptr(), xor_buf.as_mut_ptr(), xor_buf.len()),
                RpgmasdStatus::Ok
            );
            prop_assert_eq!(&xor_buf, &plain);
            prop_assert_eq!(

                    rpgmasd_decrypter_encrypt_into(slot.as_ptr(),
                    plain.as_ptr(),
                    plain.len(),
                    framed.as_mut_ptr(),
                    framed.len(),
                    &raw mut written,
                ),
                RpgmasdStatus::Ok
            );
            prop_assert_eq!(written, framed.len());
            prop_assert_eq!(&handle_in_place, &c);
            prop_assert_eq!(&framed[..HEADER_LENGTH], RPGM_HEADER);
            prop_assert_eq!(&framed[HEADER_LENGTH..], &c[..]);

            // A header with no payload is not decryptable.
            let expected = if plain.is_empty() {
                RpgmasdStatus::UnexpectedEof
            } else {
                RpgmasdStatus::Ok
            };
            prop_assert_eq!(
                rpgmasd_decrypter_decrypt_in_place(slot.as_ptr(), framed.as_mut_ptr(), framed.len()),
                expected
            );
            prop_assert_eq!(&framed[HEADER_LENGTH..], &plain[..]);
        }
    }

    // Framed input is accepted by the C ABI exactly when the Rust API accepts it, and the bytes after the header agree.
    // Arbitrary bodies are almost never accepted, so half of the cases are a valid encrypted PNG, to reach that branch.
    #[test]
    #[allow(clippy::option_if_let_else, reason = "Keep the existing explicit API and format-oriented organization.")]
    fn decrypt_in_place_agrees_across_the_c_abi_and_the_rust_api(
        (code, file_type) in file_types(),
        body in vec(any::<u8>(), 0..512),
        valid_png_key in proptest::option::of(any::<[u8; 16]>()),
    ) {
        let (code, file_type, input) = match valid_png_key {
            Some(key) => (
                RPGMASD_FILE_TYPE_PNG,
                FileType::Png,
                [RPGM_HEADER, &reference_payload(&png(1, 1, &body), &key)[..]].concat(),
            ),
            None => (code, file_type, [RPGM_HEADER, &body[..]].concat()),
        };

        let mut rust = input.clone();
        let rust_result = decrypt_in_place(&mut rust, file_type).map(<[u8]>::to_vec);

        let mut c = input.clone();
        // SAFETY: as in the encrypt test above, `c` is valid for its length and exclusively ours during the call.
        let status = unsafe { rpgmasd_decrypt_asset_in_place(c.as_mut_ptr(), c.len(), code) };

        // A handle keyed from the same file gives the same result as the one-shot call.
        let mut slot = MaybeUninit::<RpgmasdDecrypter>::uninit();
        let mut handle_c = input.clone();
        let mut key_out = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];
        let handle_status = unsafe {
            assert_eq!(rpgmasd_decrypter_init(slot.as_mut_ptr()), RpgmasdStatus::Ok);
            match rpgmasd_decrypter_set_key_from_content(
                slot.as_mut_ptr(),
                handle_c.as_ptr(),
                handle_c.len(),
                code,
                key_out.as_mut_ptr(),
                key_out.len(),
            ) {
                RpgmasdStatus::Ok => {
                    rpgmasd_decrypter_decrypt_in_place(slot.as_ptr(), handle_c.as_mut_ptr(), handle_c.len())
                }
                error => error,
            }
        };
        prop_assert_eq!(handle_status, status);
        prop_assert_eq!(&handle_c, &c);

        match rust_result {
            Ok(_) => {
                prop_assert_eq!(status, RpgmasdStatus::Ok);
                prop_assert_eq!(&c[HEADER_LENGTH..], &rust[HEADER_LENGTH..]);
                // The format leaves everything after the first 16 payload bytes as it is, whatever the key.
                prop_assert_eq!(c.get(HEADER_LENGTH + 16..), input.get(HEADER_LENGTH + 16..));
            }
            Err(error) => prop_assert_eq!(status, expected_status(&error)),
        }
    }

    // A PNG encrypted with a known key decrypts back to the original through both APIs, and the key is derived from its
    // header, so no key is passed.
    #[test]
    fn encrypted_png_decrypts_to_the_original_through_both_apis(
        key in any::<[u8; 16]>(),
        width in any::<u32>(),
        height in any::<u32>(),
        tail in vec(any::<u8>(), 0..256),
    ) {
        let plain = png(width, height, &tail);
        let encrypted = [RPGM_HEADER, &reference_payload(&plain, &key)[..]].concat();

        let mut rust = encrypted.clone();
        prop_assert!(decrypt_in_place(&mut rust, FileType::Png).is_ok());
        prop_assert_eq!(&rust[HEADER_LENGTH..], &plain[..]);

        let mut c = encrypted;
        // SAFETY: as in the tests above, `c` is valid for its length and exclusively ours during the call.
        let status = unsafe { rpgmasd_decrypt_asset_in_place(c.as_mut_ptr(), c.len(), RPGMASD_FILE_TYPE_PNG) };
        prop_assert_eq!(status, RpgmasdStatus::Ok);
        prop_assert_eq!(&c[HEADER_LENGTH..], &plain[..]);
    }
}
