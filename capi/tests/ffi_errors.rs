use rpgm_asset_decrypter_lib::{RPGM_HEADER, encrypt};
use rpgmasd::{
    RPGMASD_DECRYPTER_ALIGN, RPGMASD_DECRYPTER_SIZE, RPGMASD_FILE_TYPE_M4A, RPGMASD_FILE_TYPE_OGG,
    RPGMASD_FILE_TYPE_PNG, RPGMASD_HEADER_LENGTH, RPGMASD_KEY_BUFFER_LENGTH, RpgmasdDecrypter, RpgmasdStatus,
    rpgmasd_decrypt_asset_in_place, rpgmasd_decrypter_align, rpgmasd_decrypter_decrypt_in_place,
    rpgmasd_decrypter_encrypt_in_place, rpgmasd_decrypter_encrypt_into, rpgmasd_decrypter_init, rpgmasd_decrypter_key,
    rpgmasd_decrypter_set_key_from_content, rpgmasd_decrypter_set_key_from_str, rpgmasd_decrypter_size,
    rpgmasd_decrypter_xor_header, rpgmasd_default_key, rpgmasd_encrypt_asset_in_place, rpgmasd_header,
    rpgmasd_set_panic_handler, rpgmasd_validate_content,
};
use std::{
    ffi::{CStr, c_char},
    mem::MaybeUninit,
};

const KEY: &str = "00112233445566778899aabbccddeeff";

// A PNG whose IHDR passes the checker (8-bit RGBA, not interlaced), followed by nothing.
fn png() -> Vec<u8> {
    let mut plain = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    plain.extend_from_slice(&16u32.to_be_bytes());
    plain.extend_from_slice(&16u32.to_be_bytes());
    plain.extend_from_slice(&[8, 6, 0, 0, 0]);
    plain
}

/// A decrypter initialized in caller-owned storage, the way C code does it.
fn initialized() -> MaybeUninit<RpgmasdDecrypter> {
    let mut storage = MaybeUninit::<RpgmasdDecrypter>::uninit();

    // SAFETY: `storage` is writable, sized and aligned for a `RpgmasdDecrypter`.
    assert_eq!(
        unsafe { rpgmasd_decrypter_init(storage.as_mut_ptr()) },
        RpgmasdStatus::Ok
    );

    storage
}

/// A decrypter with `KEY` set.
fn keyed() -> MaybeUninit<RpgmasdDecrypter> {
    let mut storage = initialized();
    let key = c"00112233445566778899aabbccddeeff";

    // SAFETY: `storage` was initialized above and `key` is NUL-terminated.
    assert_eq!(
        unsafe { rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), key.as_ptr()) },
        RpgmasdStatus::Ok
    );

    storage
}

#[test]
fn the_storage_constants_match_the_layout() {
    assert_eq!(rpgmasd_decrypter_size(), RPGMASD_DECRYPTER_SIZE);
    assert_eq!(rpgmasd_decrypter_align(), RPGMASD_DECRYPTER_ALIGN);
}

#[test]
fn the_header_is_copied_out_and_null_is_refused() {
    let mut out = [0u8; RPGMASD_HEADER_LENGTH];

    // SAFETY: `out` is writable for the header's length.
    assert_eq!(unsafe { rpgmasd_header(out.as_mut_ptr()) }, RpgmasdStatus::Ok);
    assert_eq!(out, RPGM_HEADER);

    // SAFETY: a null pointer is refused without being written through.
    assert_eq!(
        unsafe { rpgmasd_header(std::ptr::null_mut()) },
        RpgmasdStatus::NullArgument
    );
}

#[test]
fn init_refuses_null() {
    // SAFETY: a null pointer is refused without being written through.
    assert_eq!(
        unsafe { rpgmasd_decrypter_init(std::ptr::null_mut()) },
        RpgmasdStatus::NullArgument
    );
}

#[test]
fn the_key_is_refused_while_unset_or_when_the_buffer_is_short() {
    let storage = initialized();
    let mut buffer = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    // SAFETY: the decrypter is initialized and the buffer is writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_key(storage.as_ptr(), buffer.as_mut_ptr(), RPGMASD_KEY_BUFFER_LENGTH - 1),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypter_key(storage.as_ptr(), buffer.as_mut_ptr(), RPGMASD_KEY_BUFFER_LENGTH),
            RpgmasdStatus::KeyNotSet
        );
        assert_eq!(
            rpgmasd_decrypter_key(std::ptr::null(), buffer.as_mut_ptr(), RPGMASD_KEY_BUFFER_LENGTH),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_key(storage.as_ptr(), std::ptr::null_mut(), RPGMASD_KEY_BUFFER_LENGTH),
            RpgmasdStatus::NullArgument
        );
    }
}

#[test]
fn the_key_is_written_once_set() {
    let storage = keyed();
    let mut buffer = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    // SAFETY: the decrypter has a key and the buffer is writable for its length.
    assert_eq!(
        unsafe { rpgmasd_decrypter_key(storage.as_ptr(), buffer.as_mut_ptr(), RPGMASD_KEY_BUFFER_LENGTH) },
        RpgmasdStatus::Ok
    );

    // SAFETY: the buffer holds a NUL-terminated key string.
    let key = unsafe { CStr::from_ptr(buffer.as_ptr()) };
    assert_eq!(key.to_str(), Ok(KEY));
}

#[test]
fn a_key_string_is_checked_before_it_is_set() {
    let mut storage = initialized();

    // SAFETY: the decrypter is initialized and every string is NUL-terminated.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(std::ptr::null_mut(), c"x".as_ptr()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), std::ptr::null()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), c"\xff".as_ptr()),
            RpgmasdStatus::InvalidUtf8
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), c"abc".as_ptr()),
            RpgmasdStatus::InvalidKeyLength
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), c"zz112233445566778899aabbccddeeff".as_ptr()),
            RpgmasdStatus::InvalidKey
        );

        // Uppercase is accepted, and read back in lowercase.
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), c"00112233445566778899AABBCCDDEEFF".as_ptr()),
            RpgmasdStatus::Ok
        );
        let mut buffer = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];
        assert_eq!(
            rpgmasd_decrypter_key(storage.as_ptr(), buffer.as_mut_ptr(), RPGMASD_KEY_BUFFER_LENGTH),
            RpgmasdStatus::Ok
        );
        assert_eq!(CStr::from_ptr(buffer.as_ptr()).to_str(), Ok(KEY));
    }
}

#[test]
fn a_key_is_derived_from_an_encrypted_file() {
    // `encrypt` returns a complete file, RPG Maker header included.
    let file = encrypt(&png(), KEY).unwrap();

    let mut storage = initialized();
    let mut buffer = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    // SAFETY: the decrypter is initialized, `file` is readable for its length and `buffer` is writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                std::ptr::null_mut(),
                file.as_ptr(),
                file.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                file.as_ptr(),
                file.len(),
                9,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::InvalidFileType
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                file.as_ptr(),
                file.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH - 1,
            ),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                file.as_ptr(),
                file.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::Ok
        );

        let key = CStr::from_ptr(buffer.as_ptr());
        assert_eq!(key.to_str(), Ok(KEY));
    }
}

#[test]
fn key_derivation_refuses_null_data_or_out_key_and_leaves_the_buffer_alone() {
    let file = encrypt(&png(), KEY).unwrap();
    let mut storage = initialized();
    let mut buffer = [0x55 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    // SAFETY: the decrypter is initialized, `file` is readable and `buffer` is writable for its length; null arguments are
    // refused before being dereferenced.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                std::ptr::null(),
                file.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                file.as_ptr(),
                file.len(),
                RPGMASD_FILE_TYPE_PNG,
                std::ptr::null_mut(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::NullArgument
        );
    }

    assert!(buffer.iter().all(|&byte| byte == 0x55));
}

#[test]
fn key_derivation_maps_a_bad_file_to_its_status_and_leaves_the_buffer_alone() {
    let mut storage = initialized();
    let mut buffer = [0x55 as c_char; RPGMASD_KEY_BUFFER_LENGTH];
    let no_header = [0u8; 64];

    // SAFETY: the decrypter is initialized, the inputs are readable and `buffer` is writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                no_header.as_ptr(),
                no_header.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::InvalidHeader
        );
        // Only the header: the encrypted block that follows it is missing.
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                RPGM_HEADER.as_ptr(),
                RPGM_HEADER.len(),
                RPGMASD_FILE_TYPE_PNG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::UnexpectedEof
        );

        // Zeros after a valid header aren't an OGG.
        let mut garbage = [0u8; 300];
        garbage[..RPGMASD_HEADER_LENGTH].copy_from_slice(RPGM_HEADER);
        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                garbage.as_ptr(),
                garbage.len(),
                RPGMASD_FILE_TYPE_OGG,
                buffer.as_mut_ptr(),
                RPGMASD_KEY_BUFFER_LENGTH,
            ),
            RpgmasdStatus::InvalidContent
        );
    }

    assert!(buffer.iter().all(|&byte| byte == 0x55));
}

#[test]
fn decrypting_refuses_null_unknown_types_and_missing_keys() {
    let mut data = png();
    let mut storage = initialized();

    // SAFETY: the decrypter is initialized and `data` is readable and writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_decrypt_in_place(std::ptr::null(), data.as_mut_ptr(), data.len()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_decrypt_in_place(storage.as_ptr(), std::ptr::null_mut(), data.len()),
            RpgmasdStatus::NullArgument
        );
        // Decryption through a decrypter needs a key already set; this one has none.
        assert_eq!(
            rpgmasd_decrypter_decrypt_in_place(storage.as_ptr(), data.as_mut_ptr(), data.len()),
            RpgmasdStatus::KeyNotSet
        );
        assert_eq!(
            rpgmasd_decrypt_asset_in_place(data.as_mut_ptr(), data.len(), 9),
            RpgmasdStatus::InvalidFileType
        );
        // Empty input is a normal error, not a crash.
        assert_eq!(
            rpgmasd_decrypt_asset_in_place(data.as_mut_ptr(), 0, RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::InvalidHeader
        );

        let mut header_only: [u8; RPGMASD_HEADER_LENGTH] = RPGM_HEADER.try_into().unwrap();
        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(storage.as_mut_ptr(), c"00112233445566778899aabbccddeeff".as_ptr()),
            RpgmasdStatus::Ok
        );
        assert_eq!(
            rpgmasd_decrypter_decrypt_in_place(storage.as_ptr(), header_only.as_mut_ptr(), header_only.len()),
            RpgmasdStatus::UnexpectedEof
        );
    }
}

#[test]
fn encrypting_in_place_needs_a_key() {
    let mut data = png();
    let unset = initialized();
    let keyed_storage = keyed();

    // SAFETY: the decrypters are initialized and `data` is readable and writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_encrypt_in_place(std::ptr::null(), data.as_mut_ptr(), data.len()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_encrypt_in_place(unset.as_ptr(), data.as_mut_ptr(), data.len()),
            RpgmasdStatus::KeyNotSet
        );
        assert_eq!(data, png(), "a refused call must leave the data as it was");
        assert_eq!(
            rpgmasd_decrypter_encrypt_in_place(keyed_storage.as_ptr(), data.as_mut_ptr(), data.len()),
            RpgmasdStatus::Ok
        );
    }

    // The first 16 bytes are XORed with the key (`00 11 22 .. ff`), the rest is left as it is.
    let mut expected = png();
    for (index, byte) in expected.iter_mut().take(16).enumerate() {
        *byte ^= index as u8 * 0x11;
    }
    assert_eq!(data, expected);

    // `xor_header` shares the same key/null checks and is its own inverse.
    let mut xor_data = png();
    // SAFETY: the decrypters are initialized and `xor_data` is readable and writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_xor_header(std::ptr::null(), xor_data.as_mut_ptr(), xor_data.len()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_xor_header(unset.as_ptr(), xor_data.as_mut_ptr(), xor_data.len()),
            RpgmasdStatus::KeyNotSet
        );
        assert_eq!(xor_data, png());
        assert_eq!(
            rpgmasd_decrypter_xor_header(keyed_storage.as_ptr(), xor_data.as_mut_ptr(), xor_data.len()),
            RpgmasdStatus::Ok
        );
        assert_eq!(xor_data, expected);
        assert_eq!(
            rpgmasd_decrypter_xor_header(keyed_storage.as_ptr(), xor_data.as_mut_ptr(), xor_data.len()),
            RpgmasdStatus::Ok
        );
        assert_eq!(xor_data, png());
    }
}

#[test]
fn in_place_entry_points_refuse_null_data_and_keep_the_key() {
    let unset = initialized();
    let keyed_storage = keyed();
    let mut key_buf = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    // SAFETY: the decrypters are initialized; null `data` is rejected before any slice is formed, even at length 0.
    unsafe {
        for len in [0, 32] {
            assert_eq!(
                rpgmasd_decrypter_decrypt_in_place(unset.as_ptr(), std::ptr::null_mut(), len),
                RpgmasdStatus::NullArgument
            );
            assert_eq!(
                rpgmasd_decrypter_decrypt_in_place(keyed_storage.as_ptr(), std::ptr::null_mut(), len),
                RpgmasdStatus::NullArgument
            );
            assert_eq!(
                rpgmasd_decrypter_encrypt_in_place(keyed_storage.as_ptr(), std::ptr::null_mut(), len,),
                RpgmasdStatus::NullArgument
            );
            assert_eq!(
                rpgmasd_decrypter_xor_header(keyed_storage.as_ptr(), std::ptr::null_mut(), len),
                RpgmasdStatus::NullArgument
            );
            assert_eq!(
                rpgmasd_decrypt_asset_in_place(std::ptr::null_mut(), len, RPGMASD_FILE_TYPE_PNG),
                RpgmasdStatus::NullArgument
            );
        }

        assert_eq!(
            rpgmasd_decrypter_key(keyed_storage.as_ptr(), key_buf.as_mut_ptr(), key_buf.len()),
            RpgmasdStatus::Ok
        );
        assert_eq!(CStr::from_ptr(key_buf.as_ptr()).to_str(), Ok(KEY));
    }
}

#[test]
fn encrypt_into_writes_the_header_and_the_payload_and_reports_its_length() {
    let plain = png();
    let storage = keyed();
    let total = RPGMASD_HEADER_LENGTH + plain.len();
    let mut out = Vec::with_capacity(total);
    let mut out_len = 0usize;

    // SAFETY: the decrypter has a key, `plain` is readable, `out` is writable for `total` bytes and does not overlap `plain`.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                std::ptr::null(),
                plain.as_ptr(),
                plain.len(),
                out.as_mut_ptr(),
                total,
                std::ptr::addr_of_mut!(out_len),
            ),
            RpgmasdStatus::NullArgument
        );

        // Too short for the output: the length is still reported, so the caller knows what to allocate.
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                storage.as_ptr(),
                plain.as_ptr(),
                plain.len(),
                out.as_mut_ptr(),
                total - 1,
                std::ptr::addr_of_mut!(out_len),
            ),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(out_len, total);

        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                storage.as_ptr(),
                plain.as_ptr(),
                plain.len(),
                out.as_mut_ptr(),
                total,
                std::ptr::addr_of_mut!(out_len),
            ),
            RpgmasdStatus::Ok
        );
        assert_eq!(out_len, total);
        // SAFETY: successful encryption initialized exactly `total` bytes.
        out.set_len(total);
    }

    assert_eq!(&out[..RPGMASD_HEADER_LENGTH], RPGM_HEADER);

    // The first 16 payload bytes are XORed with the key (`00 11 22 .. ff`), the rest is stored as it is.
    let mut expected = plain;
    for (index, byte) in expected.iter_mut().take(16).enumerate() {
        *byte ^= index as u8 * 0x11;
    }
    assert_eq!(&out[RPGMASD_HEADER_LENGTH..], &expected[..]);
}

#[test]
fn encrypt_into_refuses_each_null_argument_without_writing_the_length() {
    let plain = png();
    let storage = keyed();
    let mut out = [0u8; 64];
    let mut out_len = 7usize;
    let out_len_ptr = std::ptr::addr_of_mut!(out_len);

    // SAFETY: `plain` is readable, `out` is writable for its length; null arguments are refused before being dereferenced.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                storage.as_ptr(),
                std::ptr::null(),
                plain.len(),
                out.as_mut_ptr(),
                out.len(),
                out_len_ptr,
            ),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                storage.as_ptr(),
                plain.as_ptr(),
                plain.len(),
                std::ptr::null_mut(),
                out.len(),
                out_len_ptr,
            ),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                storage.as_ptr(),
                plain.as_ptr(),
                plain.len(),
                out.as_mut_ptr(),
                out.len(),
                std::ptr::null_mut(),
            ),
            RpgmasdStatus::NullArgument
        );
    }

    assert_eq!(out_len, 7);
    assert!(out.iter().all(|&byte| byte == 0));
}

#[test]
fn c_entry_points_refuse_lengths_above_isize_max_without_reading_or_writing() {
    let mut plain = png();
    let mut storage = keyed();
    let mut out = [0u8; 4];
    let mut out_len = 0usize;
    let mut key_buf = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];
    let too_large = (isize::MAX as usize) + 1;

    // SAFETY: lengths above `isize::MAX` are rejected before any slice is formed or pointer dereferenced.
    unsafe {
        for len in [too_large, usize::MAX] {
            assert_eq!(
                rpgmasd_decrypter_encrypt_into(
                    storage.as_ptr(),
                    plain.as_ptr(),
                    len,
                    out.as_mut_ptr(),
                    out.len(),
                    std::ptr::addr_of_mut!(out_len),
                ),
                RpgmasdStatus::BufferTooSmall
            );
            assert_eq!(out_len, 0);
        }

        assert_eq!(
            rpgmasd_decrypter_set_key_from_content(
                storage.as_mut_ptr(),
                plain.as_ptr(),
                too_large,
                RPGMASD_FILE_TYPE_PNG,
                key_buf.as_mut_ptr(),
                key_buf.len(),
            ),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypter_decrypt_in_place(storage.as_ptr(), plain.as_mut_ptr(), too_large),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypter_encrypt_in_place(storage.as_ptr(), plain.as_mut_ptr(), too_large),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypter_xor_header(storage.as_ptr(), plain.as_mut_ptr(), too_large),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_decrypt_asset_in_place(plain.as_mut_ptr(), too_large, RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_encrypt_asset_in_place(
                plain.as_mut_ptr(),
                too_large,
                c"00112233445566778899aabbccddeeff".as_ptr(),
            ),
            RpgmasdStatus::BufferTooSmall
        );
        assert_eq!(
            rpgmasd_validate_content(plain.as_ptr(), too_large, RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::BufferTooSmall
        );
    }
}

#[test]
fn a_failed_encrypt_into_leaves_the_output_alone() {
    let plain = png();
    let unset = initialized();
    let total = RPGMASD_HEADER_LENGTH + plain.len();
    let mut out = vec![0xaau8; total];
    let mut out_len = 0usize;

    // SAFETY: `plain` is readable and `out` is writable for `total` bytes; the call fails before writing.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                unset.as_ptr(),
                plain.as_ptr(),
                plain.len(),
                out.as_mut_ptr(),
                total,
                std::ptr::addr_of_mut!(out_len),
            ),
            RpgmasdStatus::KeyNotSet
        );
    }
    assert_eq!(out_len, 0);
    assert!(out.iter().all(|&byte| byte == 0xaa));
}

#[test]
fn encrypt_into_rejects_empty_data_and_leaves_the_output_alone() {
    let decrypter = keyed();
    let mut out = vec![0xaau8; RPGMASD_HEADER_LENGTH];
    let mut out_len = 0usize;

    // SAFETY: `data` is never read for zero bytes, and `out` is writable for its length.
    unsafe {
        assert_eq!(
            rpgmasd_decrypter_encrypt_into(
                decrypter.as_ptr(),
                out.as_ptr(),
                0,
                out.as_mut_ptr(),
                RPGMASD_HEADER_LENGTH,
                std::ptr::addr_of_mut!(out_len),
            ),
            RpgmasdStatus::UnexpectedEof
        );
    }
    assert_eq!(out_len, 0);
    assert!(out.iter().all(|&byte| byte == 0xaa));
}

#[test]
fn the_one_shot_encrypt_checks_its_arguments() {
    let mut data = png();

    // SAFETY: `data` is readable and writable for its length, and the key strings are NUL-terminated.
    unsafe {
        assert_eq!(
            rpgmasd_encrypt_asset_in_place(std::ptr::null_mut(), data.len(), c"x".as_ptr()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_encrypt_asset_in_place(data.as_mut_ptr(), data.len(), std::ptr::null()),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_encrypt_asset_in_place(data.as_mut_ptr(), data.len(), c"\xff".as_ptr()),
            RpgmasdStatus::InvalidUtf8
        );
        assert_eq!(
            rpgmasd_encrypt_asset_in_place(data.as_mut_ptr(), data.len(), c"abc".as_ptr()),
            RpgmasdStatus::InvalidKeyLength
        );
    }
}

#[test]
fn abi_values_are_stable() {
    // C code compares against these numbers through the generated header.
    assert_eq!(RpgmasdStatus::Ok as u32, 0);
    assert_eq!(RpgmasdStatus::KeyNotSet as u32, 1);
    assert_eq!(RpgmasdStatus::InvalidKeyLength as u32, 2);
    assert_eq!(RpgmasdStatus::InvalidHeader as u32, 3);
    assert_eq!(RpgmasdStatus::UnexpectedEof as u32, 4);
    assert_eq!(RpgmasdStatus::NullArgument as u32, 5);
    assert_eq!(RpgmasdStatus::InvalidUtf8 as u32, 6);
    assert_eq!(RpgmasdStatus::InvalidKey as u32, 7);
    assert_eq!(RpgmasdStatus::InvalidFileType as u32, 8);
    assert_eq!(RpgmasdStatus::InvalidContent as u32, 9);
    assert_eq!(RpgmasdStatus::BufferTooSmall as u32, 10);
    assert_eq!(RpgmasdStatus::Unknown as u32, 11);
    assert_eq!(
        (RPGMASD_FILE_TYPE_PNG, RPGMASD_FILE_TYPE_OGG, RPGMASD_FILE_TYPE_M4A),
        (0, 1, 2)
    );
}

#[test]
fn ogg_and_m4a_keys_are_derived_through_the_c_api() {
    // The variants' keys are the ones their plain files were encrypted with. A key derived from an M4A is exact only
    // in its first 8 bytes, so the decrypted M4A is exact only in its first 8 bytes and from offset 16 on.
    for (encrypted, plain, file_type, key) in [
        (
            &include_bytes!("../../tests/assets/variants/ogg-multipage.ogg_")[..],
            &include_bytes!("../../tests/assets/variants/ogg-multipage.ogg")[..],
            RPGMASD_FILE_TYPE_OGG,
            "0123456789abcdef0123456789abcdef",
        ),
        (
            &include_bytes!("../../tests/assets/variants/m4a-moov-last.rpgmvm")[..],
            &include_bytes!("../../tests/assets/variants/m4a-moov-last.m4a")[..],
            RPGMASD_FILE_TYPE_M4A,
            "d41d8cd98f00b204e9800998ecf8427e",
        ),
    ] {
        let exact = file_type == RPGMASD_FILE_TYPE_OGG;
        let mut file = encrypted.to_vec();
        let mut storage = initialized();
        let mut buffer = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

        // SAFETY: the decrypter is initialized, `file` is readable and writable and `buffer` is writable for its length.
        let derived = unsafe {
            assert_eq!(
                rpgmasd_decrypter_set_key_from_content(
                    storage.as_mut_ptr(),
                    file.as_ptr(),
                    file.len(),
                    file_type,
                    buffer.as_mut_ptr(),
                    RPGMASD_KEY_BUFFER_LENGTH,
                ),
                RpgmasdStatus::Ok,
                "file type {file_type}"
            );
            assert_eq!(
                rpgmasd_decrypter_decrypt_in_place(storage.as_ptr(), file.as_mut_ptr(), file.len()),
                RpgmasdStatus::Ok,
                "file type {file_type}"
            );
            CStr::from_ptr(buffer.as_ptr()).to_str().unwrap()
        };

        let length = if exact { key.len() } else { 16 };
        assert_eq!(derived[..length], key[..length], "file type {file_type}");

        let decrypted = &file[RPGMASD_HEADER_LENGTH..];
        assert_eq!(decrypted[16..], plain[16..], "file type {file_type}");
        assert_eq!(decrypted[..8], plain[..8], "file type {file_type}");
        if exact {
            assert_eq!(decrypted, plain, "file type {file_type}");
        }
    }
}

#[test]
fn the_default_key_is_the_empty_key_hash() {
    // SAFETY: the pointer refers to static, NUL-terminated storage.
    let key = unsafe { CStr::from_ptr(rpgmasd_default_key()) };

    assert_eq!(key.to_str(), Ok("d41d8cd98f00b204e9800998ecf8427e"));
}

#[test]
fn panic_handler_accepts_a_function_and_null() {
    unsafe extern "C" fn host_panic() -> ! {
        std::process::abort()
    }

    // SAFETY: `host_panic` never returns or unwinds, and `None` clears the handler.
    unsafe {
        rpgmasd_set_panic_handler(Some(host_panic));
        rpgmasd_set_panic_handler(None);
    }
}

#[test]
fn validate_content_checks_arguments_and_file_fields() {
    let valid_png = encrypt(&png(), KEY).unwrap();
    let mut bad_png = valid_png.clone();
    bad_png[40] = 0;

    // SAFETY: all non-null pointers are readable for their lengths; null is refused before dereferencing.
    unsafe {
        assert_eq!(
            rpgmasd_validate_content(std::ptr::null(), valid_png.len(), RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::NullArgument
        );
        assert_eq!(
            rpgmasd_validate_content(valid_png.as_ptr(), valid_png.len(), 9),
            RpgmasdStatus::InvalidFileType
        );
        assert_eq!(
            rpgmasd_validate_content(b"nope".as_ptr(), 4, RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::InvalidHeader
        );
        assert_eq!(
            rpgmasd_validate_content(valid_png.as_ptr(), 40, RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::UnexpectedEof
        );
        assert_eq!(
            rpgmasd_validate_content(bad_png.as_ptr(), bad_png.len(), RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::InvalidContent
        );
        assert_eq!(
            rpgmasd_validate_content(valid_png.as_ptr(), valid_png.len(), RPGMASD_FILE_TYPE_PNG),
            RpgmasdStatus::Ok
        );
    }
}
