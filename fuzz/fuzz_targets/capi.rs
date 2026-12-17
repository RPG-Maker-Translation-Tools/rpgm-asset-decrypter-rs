use rpgm_asset_decrypter_lib::{Decrypter, FileType, decrypt};
use rpgmasd::{
    RPGMASD_FILE_TYPE_M4A, RPGMASD_FILE_TYPE_OGG, RPGMASD_FILE_TYPE_PNG, RPGMASD_HEADER_LENGTH,
    RPGMASD_KEY_BUFFER_LENGTH, RpgmasdDecrypter, RpgmasdStatus, rpgmasd_decrypt_asset_in_place,
    rpgmasd_decrypter_decrypt_in_place, rpgmasd_decrypter_encrypt_in_place, rpgmasd_decrypter_encrypt_into,
    rpgmasd_decrypter_init, rpgmasd_decrypter_key, rpgmasd_decrypter_set_key_from_content,
    rpgmasd_decrypter_set_key_from_str, rpgmasd_decrypter_xor_header, rpgmasd_encrypt_asset_in_place, rpgmasd_header,
};
use std::fmt::Write as _;
use std::{
    ffi::{CStr, CString, c_char},
    mem::MaybeUninit,
};

// The safe API's file type for a raw ABI value; `None` for values the ABI must reject.
const fn core_file_type(file_type: u32) -> Option<FileType> {
    match file_type {
        RPGMASD_FILE_TYPE_PNG => Some(FileType::Png),
        RPGMASD_FILE_TYPE_OGG => Some(FileType::Ogg),
        RPGMASD_FILE_TYPE_M4A => Some(FileType::M4a),
        _ => None,
    }
}

// Whole-buffer decryption. Success must match the safe API byte for byte, and a failure must leave the buffer alone.
fn decrypt_in_place_whole(data: &[u8], file_type: u32, core: Option<FileType>) {
    let mut buffer = data.to_vec();
    let status = unsafe { rpgmasd_decrypt_asset_in_place(buffer.as_mut_ptr(), buffer.len(), file_type) };

    // A handle keyed from the same file must end in the same status and bytes.
    let mut slot = MaybeUninit::<RpgmasdDecrypter>::uninit();
    let mut handle_buffer = data.to_vec();
    let mut key_out = [0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];
    let handle_status = unsafe {
        assert_eq!(rpgmasd_decrypter_init(slot.as_mut_ptr()), RpgmasdStatus::Ok);
        match rpgmasd_decrypter_set_key_from_content(
            slot.as_mut_ptr(),
            handle_buffer.as_ptr(),
            handle_buffer.len(),
            file_type,
            key_out.as_mut_ptr(),
            key_out.len(),
        ) {
            RpgmasdStatus::Ok => {
                rpgmasd_decrypter_decrypt_in_place(slot.as_ptr(), handle_buffer.as_mut_ptr(), handle_buffer.len())
            }
            error => error,
        }
    };
    assert_eq!(handle_status, status);
    assert!(handle_buffer == buffer);

    let Some(core) = core else {
        assert_eq!(status, RpgmasdStatus::InvalidFileType);
        assert!(buffer == data, "a rejected file type modified the buffer");
        return;
    };

    let expected = decrypt(data, core);
    assert_eq!(status == RpgmasdStatus::Ok, expected.is_ok());
    match expected {
        Ok(plain) => assert!(buffer[RPGMASD_HEADER_LENGTH..] == plain[..]),
        Err(_) => assert!(buffer == data, "a failed decryption modified the buffer"),
    }
}

// Key derivation from the file, the key string it reports, the keyed decryption after it, and the key buffer's size check.
fn derive_key_then_decrypt(data: &[u8], file_type: u32, core: Option<FileType>) {
    let Some(core) = core else {
        return;
    };

    let mut expected_decrypter = Decrypter::new();
    let derived = expected_decrypter.set_key_from_content(data, core).is_ok();

    let mut slot = MaybeUninit::<RpgmasdDecrypter>::uninit();
    // Heap buffers sized exactly, so ASan reports any write or read past their end.
    let mut key_out = vec![0 as c_char; RPGMASD_KEY_BUFFER_LENGTH];

    unsafe {
        assert_eq!(rpgmasd_decrypter_init(slot.as_mut_ptr()), RpgmasdStatus::Ok);
        let status = rpgmasd_decrypter_set_key_from_content(
            slot.as_mut_ptr(),
            data.as_ptr(),
            data.len(),
            file_type,
            key_out.as_mut_ptr(),
            key_out.len(),
        );
        assert_eq!(status == RpgmasdStatus::Ok, derived);
        if !derived {
            // A failed derivation leaves no key behind.
            assert_eq!(
                rpgmasd_decrypter_key(slot.as_ptr(), key_out.as_mut_ptr(), key_out.len()),
                RpgmasdStatus::KeyNotSet
            );
            return;
        }

        let key = CStr::from_ptr(key_out.as_ptr()).to_str().unwrap();
        assert_eq!(Some(key), expected_decrypter.key());

        // A buffer too small for the key and its NUL must be refused.
        let small_len = usize::from(data.first().copied().unwrap_or(0)) % RPGMASD_KEY_BUFFER_LENGTH;
        let mut small = vec![0 as c_char; small_len];
        assert_eq!(
            rpgmasd_decrypter_key(slot.as_ptr(), small.as_mut_ptr(), small.len()),
            RpgmasdStatus::BufferTooSmall
        );

        let mut copy = data.to_vec();
        let status = rpgmasd_decrypter_decrypt_in_place(slot.as_ptr(), copy.as_mut_ptr(), copy.len());
        let mut scratch = data.to_vec();
        let expected = expected_decrypter.decrypt_in_place(&mut scratch).map(<[u8]>::to_vec);
        assert_eq!(status == RpgmasdStatus::Ok, expected.is_ok());
        if let Ok(plain) = expected {
            assert!(copy[RPGMASD_HEADER_LENGTH..] == plain[..]);
        }
    }
}

// Encryption with a key taken from the input: its first 16 bytes as hex, so the key is always valid. The output buffer's
// capacity comes from the input too, so both the success and the `BufferTooSmall` paths run.
fn encrypt_with_key(data: &[u8]) {
    // Also skips an empty payload, which `encrypt` rejects.
    if data.len() <= 16 {
        return;
    }

    let key_hex: String = data[..16]
        .iter()
        .fold(String::with_capacity(data[..16].len() * 2), |mut out, byte| {
            write!(out, "{byte:02x}").unwrap();
            out
        });
    let key = CString::new(key_hex.as_str()).unwrap();
    let plain = &data[16..];

    let mut reference = Decrypter::new();
    reference.set_key_from_str(&key_hex).unwrap();
    let encrypted = reference.encrypt(plain).unwrap();

    let mut slot = MaybeUninit::<RpgmasdDecrypter>::uninit();
    let capacity = [0, encrypted.len() - 1, encrypted.len(), encrypted.len() + 16][usize::from(data[0]) % 4];
    let mut out = vec![0xaau8; capacity];
    let mut written = 0usize;

    unsafe {
        assert_eq!(rpgmasd_decrypter_init(slot.as_mut_ptr()), RpgmasdStatus::Ok);

        // Without a key, xor_header must refuse and leave the buffer alone.
        let mut unkeyed = plain.to_vec();
        assert_eq!(
            rpgmasd_decrypter_xor_header(slot.as_ptr(), unkeyed.as_mut_ptr(), unkeyed.len()),
            RpgmasdStatus::KeyNotSet
        );
        assert!(unkeyed == plain, "an unkeyed xor_header modified the buffer");

        assert_eq!(
            rpgmasd_decrypter_set_key_from_str(slot.as_mut_ptr(), key.as_ptr()),
            RpgmasdStatus::Ok
        );

        // Exactly sized, so ASan reports a write past the header.
        let mut header = vec![0u8; RPGMASD_HEADER_LENGTH];
        assert_eq!(rpgmasd_header(header.as_mut_ptr()), RpgmasdStatus::Ok);
        assert!(
            header == encrypted[..RPGMASD_HEADER_LENGTH],
            "rpgmasd_header disagrees with the safe API"
        );

        let status = rpgmasd_decrypter_encrypt_into(
            slot.as_ptr(),
            plain.as_ptr(),
            plain.len(),
            out.as_mut_ptr(),
            out.len(),
            &raw mut written,
        );
        assert_eq!(written, encrypted.len());
        if capacity >= encrypted.len() {
            assert_eq!(status, RpgmasdStatus::Ok);
            assert!(
                out[..written] == encrypted[..],
                "encrypt_into disagrees with the safe API"
            );
            assert!(
                out[written..].iter().all(|&byte| byte == 0xaa),
                "encrypt_into wrote past out_len"
            );
        } else {
            assert_eq!(status, RpgmasdStatus::BufferTooSmall);
            assert!(out.iter().all(|&byte| byte == 0xaa), "BufferTooSmall modified out");
        }

        let mut handle_in_place = plain.to_vec();
        let status =
            rpgmasd_decrypter_encrypt_in_place(slot.as_ptr(), handle_in_place.as_mut_ptr(), handle_in_place.len());
        assert_eq!(status, RpgmasdStatus::Ok);
        assert!(
            handle_in_place == encrypted[RPGMASD_HEADER_LENGTH..],
            "decrypter_encrypt_in_place disagrees with the safe API"
        );

        // Only the first 16 bytes are XORed, which is all encryption does to the payload.
        let mut xored = plain.to_vec();
        let status = rpgmasd_decrypter_xor_header(slot.as_ptr(), xored.as_mut_ptr(), xored.len());
        assert_eq!(status, RpgmasdStatus::Ok);
        assert!(
            xored == encrypted[RPGMASD_HEADER_LENGTH..],
            "decrypter_xor_header disagrees with the safe API"
        );

        let mut in_place = plain.to_vec();
        let status = rpgmasd_encrypt_asset_in_place(in_place.as_mut_ptr(), in_place.len(), key.as_ptr());
        assert_eq!(status, RpgmasdStatus::Ok);
        assert!(
            in_place == encrypted[RPGMASD_HEADER_LENGTH..],
            "encrypt_asset_in_place disagrees with the safe API"
        );
    }
}

fn main() {
    afl::fuzz!(|data: &[u8]| run(data));
}

fn run(data: &[u8]) {
    // The file type comes from the last byte without consuming it, so that the input stays a plain file. Raw values past
    // M4A are out of range on purpose: the ABI must reject them rather than misread them.
    let file_type = u32::from(data.last().copied().unwrap_or(0) % 4);
    let core = core_file_type(file_type);

    decrypt_in_place_whole(data, file_type, core);
    derive_key_then_decrypt(data, file_type, core);
    encrypt_with_key(data);
}
