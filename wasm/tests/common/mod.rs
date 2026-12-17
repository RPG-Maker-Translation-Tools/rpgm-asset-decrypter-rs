use rpgmasd_wasm::{
    Decrypter, FileType, JsUint8Array, decrypt_asset, default_key, encrypt_asset, file_type_from_extension,
    validate_asset_content,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;

const PNG: &[u8] = include_bytes!("../../../tests/assets/mz/test-default.png_");
const PNG_OTHER_KEY: &[u8] = include_bytes!("../../../tests/assets/mz/test-aboba.png_");
const OGG: &[u8] = include_bytes!("../../../tests/assets/mz/test-aboba.ogg_");
const M4A: &[u8] = include_bytes!("../../../tests/assets/variants/m4a-moov-last.rpgmvm");
const M4A_PLAIN: &[u8] = include_bytes!("../../../tests/assets/variants/m4a-moov-last.m4a");
const DEFAULT_KEY: &str = "d41d8cd98f00b204e9800998ecf8427e";
const ABOBA_KEY: &str = "150f15e73422e0a5ba5b59f997fc2350";

fn bytes(array: JsUint8Array) -> Vec<u8> {
    js_sys::Uint8Array::from(JsValue::from(array)).to_vec()
}

fn array(bytes: &[u8]) -> JsUint8Array {
    JsValue::from(js_sys::Uint8Array::from(bytes)).unchecked_into()
}

fn error_name(error: &JsValue) -> String {
    String::from(
        error
            .dyn_ref::<js_sys::Error>()
            .expect("thrown value is a JS Error")
            .name(),
    )
}

#[wasm_bindgen_test]
#[allow(clippy::similar_names)]
fn each_file_yields_its_own_projects_key() {
    let mut decrypter = Decrypter::new();
    assert_eq!(decrypter.key(), None);

    for (png, key) in [(PNG, DEFAULT_KEY), (PNG_OTHER_KEY, ABOBA_KEY)] {
        assert_eq!(
            decrypter
                .set_key_from_content(&array(png), FileType::Png.into())
                .unwrap(),
            key
        );
        assert_eq!(decrypter.key().as_deref(), Some(key));

        let decrypted = bytes(decrypter.decrypt(&array(png)).unwrap());
        assert_eq!(&decrypted[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(
            bytes(decrypt_asset(&array(png), FileType::Png.into()).unwrap()),
            decrypted
        );
    }
}

#[wasm_bindgen_test]
#[allow(clippy::similar_names)]
fn encrypt_includes_header_and_roundtrips() {
    let decrypted = bytes(decrypt_asset(&array(PNG), FileType::Png.into()).unwrap());
    assert_eq!(bytes(encrypt_asset(&array(&decrypted), DEFAULT_KEY).unwrap()), PNG);

    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
    assert_eq!(bytes(decrypter.encrypt(&array(&decrypted)).unwrap()), PNG);
}

#[wasm_bindgen_test]
#[allow(clippy::similar_names)]
fn decrypt_needs_a_key() {
    let mut decrypter = Decrypter::new();
    let error = decrypter.decrypt(&array(PNG)).err().unwrap();
    assert_eq!(error_name(&error), "KeyNotSet");

    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
    let decrypted = bytes(decrypter.decrypt(&array(PNG)).unwrap());
    assert_eq!(&decrypted[..8], b"\x89PNG\r\n\x1a\n");
}

#[wasm_bindgen_test]
fn default_key_is_exported() {
    assert_eq!(default_key(), DEFAULT_KEY);
}

#[wasm_bindgen_test]
#[allow(clippy::similar_names)]
fn ogg_and_m4a_keys_are_derived() {
    let mut decrypter = Decrypter::new();
    let key = decrypter
        .set_key_from_content(&array(OGG), FileType::Ogg.into())
        .unwrap();
    assert_eq!(key.len(), 32);
    assert_eq!(decrypter.key(), Some(key));

    // The key's last two bytes come from the stream serial number, which both pages of the stream carry.
    let decrypted = bytes(decrypter.decrypt(&array(OGG)).unwrap());
    let segments = usize::from(decrypted[26]);
    let second = 27
        + segments
        + decrypted[27..27 + segments]
            .iter()
            .map(|&len| usize::from(len))
            .sum::<usize>();
    assert_eq!(&decrypted[second..second + 4], b"OggS");
    assert_eq!(decrypted[14..18], decrypted[second + 14..second + 18]);

    // The fixture was encrypted with the default key. A key derived from an M4A is exact only in its first 8 bytes, so the
    // decrypted file is exact only in its first 8 bytes and from offset 16 on.
    let key = Decrypter::new()
        .set_key_from_content(&array(M4A), FileType::M4a.into())
        .unwrap();
    assert_eq!(key[..16], DEFAULT_KEY[..16]);

    let decrypted = bytes(decrypt_asset(&array(M4A), FileType::M4a.into()).unwrap());
    assert_eq!(decrypted[..8], M4A_PLAIN[..8]);
    assert_eq!(decrypted[16..], M4A_PLAIN[16..]);
}

#[wasm_bindgen_test]
fn key_and_decrypt_read_a_prefix_of_a_large_file() {
    // Padding past the key prefix must not change the key, and the output keeps the full length.
    let mut padded = OGG.to_vec();
    padded.resize(200_000, 0);

    let key = Decrypter::new()
        .set_key_from_content(&array(&padded), FileType::Ogg.into())
        .unwrap();
    assert_eq!(key, ABOBA_KEY);
    assert_eq!(
        bytes(decrypt_asset(&array(&padded), FileType::Ogg.into()).unwrap()).len(),
        padded.len() - 16
    );
}

#[wasm_bindgen_test]
fn a_bad_key_string_keeps_the_previous_key() {
    let mut decrypter = Decrypter::default();
    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

    let error = decrypter.set_key_from_str("abc").unwrap_err();
    assert_eq!(error_name(&error), "InvalidKeyLength");
    let error = decrypter
        .set_key_from_str("z41d8cd98f00b204e9800998ecf8427e")
        .unwrap_err();
    assert_eq!(error_name(&error), "InvalidKey");

    assert_eq!(decrypter.key().as_deref(), Some(DEFAULT_KEY));
}

#[wasm_bindgen_test]
fn failed_key_derivation_keeps_the_previous_key() {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

    let error = decrypter
        .set_key_from_content(&array(b"nope"), FileType::Png.into())
        .unwrap_err();
    assert_eq!(error_name(&error), "InvalidHeader");

    // Zeros after a valid header aren't an OGG.
    let mut garbage = PNG[..16].to_vec();
    garbage.resize(300, 0);
    let error = decrypter
        .set_key_from_content(&array(&garbage), FileType::Ogg.into())
        .unwrap_err();
    assert_eq!(error_name(&error), "InvalidContent");

    assert_eq!(decrypter.key().as_deref(), Some(DEFAULT_KEY));
}

#[wasm_bindgen_test]
fn validate_content_checks_what_key_recovery_does_not_read() {
    assert!(validate_asset_content(&array(PNG), FileType::Png.into()).is_ok());
    assert!(validate_asset_content(&array(OGG), FileType::Ogg.into()).is_ok());
    assert!(validate_asset_content(&array(M4A), FileType::M4a.into()).is_ok());

    // Zeros after a valid header have no IHDR.
    let mut garbage = PNG[..16].to_vec();
    garbage.resize(300, 0);
    let error = validate_asset_content(&array(&garbage), FileType::Png.into()).unwrap_err();
    assert_eq!(error_name(&error), "InvalidContent");

    assert!(validate_asset_content(&JsValue::NULL.unchecked_into(), FileType::M4a.into()).is_err());
}

#[wasm_bindgen_test]
fn file_types_come_from_extensions() {
    assert!(file_type_from_extension("rpgmvp").unwrap() == FileType::Png);
    assert!(file_type_from_extension(".OGG_").unwrap() == FileType::Ogg);
    assert!(file_type_from_extension("m4a_").unwrap() == FileType::M4a);

    let error = file_type_from_extension("txt").err().unwrap();
    assert_eq!(error_name(&error), "UnsupportedExtension");
}

#[wasm_bindgen_test]
fn errors_are_js_errors_named_after_the_variant() {
    let mut decrypter = Decrypter::new();

    let error = decrypt_asset(&array(b"not an rpg maker file"), FileType::Png.into())
        .err()
        .unwrap();
    assert_eq!(error_name(&error), "InvalidHeader");

    let error = decrypter.set_key_from_str("short").unwrap_err();
    assert_eq!(error_name(&error), "InvalidKeyLength");

    let error = decrypter
        .set_key_from_str("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")
        .unwrap_err();
    assert_eq!(error_name(&error), "InvalidKey");

    let error = decrypter.encrypt(&array(b"data")).err().unwrap();
    assert_eq!(error_name(&error), "KeyNotSet");

    let error = decrypt_asset(&array(&PNG[..20]), FileType::Png.into()).err().unwrap();
    assert_eq!(error_name(&error), "UnexpectedEOF");

    // Zeros after a valid header aren't an OGG.
    let mut garbage = PNG[..16].to_vec();
    garbage.resize(300, 0);
    let error = decrypt_asset(&array(&garbage), FileType::Ogg.into()).err().unwrap();
    assert_eq!(error_name(&error), "InvalidContent");
}

#[wasm_bindgen_test]
#[allow(clippy::similar_names)]
fn invalid_file_type_throws_named_error_without_locking_decrypter() {
    let mut decrypter = Decrypter::new();

    for bad in [
        JsValue::UNDEFINED,
        JsValue::NULL,
        JsValue::from_str("ogg"),
        JsValue::from_f64(-1.0),
        JsValue::from_f64(99.0),
    ] {
        let error = decrypter.set_key_from_content(&array(PNG), bad.clone()).unwrap_err();
        assert_eq!(error_name(&error), "InvalidFileType");

        let error = decrypt_asset(&array(PNG), bad).err().unwrap();
        assert_eq!(error_name(&error), "InvalidFileType");
    }

    // `decrypter` must remain usable after rejecting invalid `fileType` values.
    decrypter
        .set_key_from_content(&array(PNG), FileType::Png.into())
        .unwrap();
    let decrypted = bytes(decrypter.decrypt(&array(PNG)).unwrap());
    assert_eq!(&decrypted[..8], b"\x89PNG\r\n\x1a\n");
}

#[wasm_bindgen_test]
fn encrypt_asset_rejects_bad_keys() {
    let decrypted = bytes(decrypt_asset(&array(PNG), FileType::Png.into()).unwrap());

    for (key, expected) in [
        ("short", "InvalidKeyLength"),
        ("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", "InvalidKey"),
    ] {
        let error = encrypt_asset(&array(&decrypted), key).err().unwrap();
        assert_eq!(error_name(&error), expected);
    }
}

#[wasm_bindgen_test]
fn decrypt_leaves_its_input_alone() {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();

    let input = array(PNG);
    let view = js_sys::Uint8Array::from(JsValue::from(decrypter.decrypt(&input).unwrap()));
    assert_eq!(
        view.to_vec(),
        bytes(decrypt_asset(&array(PNG), FileType::Png.into()).unwrap())
    );
    assert_eq!(bytes(input), PNG);

    // A value that isn't a `Uint8Array` is an error, not a trap.
    assert!(decrypter.decrypt(&JsValue::NULL.unchecked_into()).is_err());
}

#[wasm_bindgen_test]
fn encrypt_leaves_its_input_alone() {
    let mut decrypter = Decrypter::new();
    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
    let plain = bytes(decrypt_asset(&array(PNG), FileType::Png.into()).unwrap());

    let input = array(&plain);
    assert_eq!(bytes(decrypter.encrypt(&input).unwrap()), PNG);
    assert_eq!(bytes(input), plain);

    // Any length encrypts: the header, then the input.
    let encrypted = bytes(decrypter.encrypt(&array(b"Ogg")).unwrap());
    assert_eq!(encrypted.len(), 19);
    assert_eq!(encrypted[..16], PNG[..16]);

    // A value that isn't a `Uint8Array` is an error, not a trap.
    assert!(decrypter.encrypt(&JsValue::NULL.unchecked_into()).is_err());
}

#[wasm_bindgen_test]
fn xor_header_needs_a_key_and_is_an_involution() {
    let mut decrypter = Decrypter::new();
    let error = decrypter.xor_header(&array(b"data")).err().unwrap();
    assert_eq!(error_name(&error), "KeyNotSet");

    decrypter.set_key_from_str(DEFAULT_KEY).unwrap();
    let plain = bytes(decrypt_asset(&array(PNG), FileType::Png.into()).unwrap());

    // Empty, short (< 16), and full (> 16) buffers all roundtrip and leave the input untouched.
    for slice in [&[][..], &plain[..5], &plain[..]] {
        let input = array(slice);
        let xored = decrypter.xor_header(&input).unwrap();
        assert_eq!(bytes(input), slice);
        let restored = bytes(decrypter.xor_header(&xored).unwrap());
        assert_eq!(restored, slice);
    }

    let xored_full = bytes(decrypter.xor_header(&array(&plain)).unwrap());
    assert_eq!(xored_full, PNG[16..]);

    assert!(decrypter.xor_header(&JsValue::NULL.unchecked_into()).is_err());
}

#[wasm_bindgen_test]
fn wider_typed_arrays_are_rejected() {
    let wide: JsValue = js_sys::Uint16Array::new_with_length(32).into();
    let error = encrypt_asset(wide.unchecked_ref(), DEFAULT_KEY).err().unwrap();
    assert_eq!(error_name(&error), "InvalidContent");
}
