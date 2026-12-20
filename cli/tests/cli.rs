use std::{
    ffi::OsStr,
    fs::{self, create_dir_all, read, write},
    path::{Path, PathBuf},
    process::{Command, Output},
};

const ABOBA_KEY: &str = "150f15e73422e0a5ba5b59f997fc2350";
const DEFAULT_KEY: &str = "d41d8cd98f00b204e9800998ecf8427e";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rpgmasd-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        create_dir_all(&path).unwrap();
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/assets");
    let mz = assets.join("mz").join(name);
    if mz.exists() { mz } else { assets.join("mv").join(name) }
}

/// Creates `<dir>/in` holding copies of the named fixtures and returns it.
fn input_with(dir: &TempDir, names: &[&str]) -> PathBuf {
    let input = dir.join("in");
    create_dir_all(&input).unwrap();
    for name in names {
        fs::copy(fixture(name), input.join(name)).unwrap();
    }
    input
}

/// Decrypts the `test-aboba.png_` fixture into `<dir>/<name>` and returns that path. Valid PNG input for encrypt.
fn write_plain_png(dir: &TempDir, name: &str) -> PathBuf {
    let input = input_with(dir, &["test-aboba.png_"]);
    let scratch = dir.join("decrypt");
    success(&run(&[&"decrypt", &"-i", &input, &"-o", &scratch, &"-e", &ABOBA_KEY]));
    let path = dir.join(name);
    fs::copy(scratch.join("test-aboba.png"), &path).unwrap();
    path
}

fn run(args: &[&dyn AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rpgmasd"))
        .args(args.iter().map(std::convert::AsRef::as_ref))
        .output()
        .unwrap()
}

/// Asserts a successful run and returns its stdout.
fn success(out: &Output) -> String {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Asserts a run that failed with exit code 1 and returns its stderr.
fn failure(out: &Output) -> String {
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn decrypt_names_outputs_and_runs_without_a_key() {
    let dir = TempDir::new("derive-key");
    let input = input_with(&dir, &["test-aboba.png_", "test-aboba.ogg_", "test-default.rpgmvp"]);
    let output = dir.join("out");

    let stdout = success(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));

    assert!(stdout.contains("Processed 3 file(s), skipped 0."), "{stdout}");
    assert!(stdout.contains("Elapsed:"), "{stdout}");
    assert!(output.join("test-aboba.png").exists());
    assert!(output.join("test-aboba.ogg").exists());
    assert!(output.join("test-default.png").exists());
}

#[test]
fn wrong_key_writes_output_and_warns_once() {
    let dir = TempDir::new("wrong-key");
    let input = input_with(&dir, &["test-aboba.png_"]);
    fs::copy(fixture("test-aboba.png_"), input.join("second.png_")).unwrap();
    let output = dir.join("out");

    let out = run(&[&"decrypt", &"-i", &input, &"-o", &output, &"-e", &DEFAULT_KEY]);

    assert!(success(&out).contains("Processed 2 file(s), skipped 0."));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.matches("Warning:").count(), 1, "{stderr}");
    assert!(
        stderr.contains("2 decrypted file(s) don't look like valid data"),
        "{stderr}"
    );
    assert!(output.join("test-aboba.png").exists());
    assert!(output.join("second.png").exists());
}

#[test]
fn one_broken_file_does_not_stop_the_batch() {
    let dir = TempDir::new("batch-failure");
    let input = input_with(&dir, &["test-aboba.png_"]);
    write(input.join("bad.png_"), b"not an rpg maker file").unwrap();
    write(input.join("notes.txt"), b"ignored").unwrap();
    let output = dir.join("out");

    let stderr = failure(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));

    assert!(stderr.contains("bad.png_:"), "{stderr}");
    assert!(stderr.contains("1 file(s) failed to process."), "{stderr}");
    assert!(output.join("test-aboba.png").exists());
    assert!(!output.join("bad.png").exists());
    assert!(!output.join("notes.png").exists());
}

#[test]
fn existing_output_is_skipped_unless_overwrite_is_given() {
    let dir = TempDir::new("overwrite");
    let input = input_with(&dir, &["test-aboba.png_"]);
    let output = dir.join("out");
    let target = output.join("test-aboba.png");

    success(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));
    let clean = read(&target).unwrap();
    write(&target, b"old").unwrap();

    let stdout = success(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));
    assert!(stdout.contains("Processed 0 file(s), skipped 1."), "{stdout}");
    assert!(stdout.contains("Use --overwrite"), "{stdout}");
    assert_eq!(read(&target).unwrap(), b"old");

    for flag in ["--overwrite", "--force"] {
        write(&target, b"old").unwrap();
        let stdout = success(&run(&[&"decrypt", &"-i", &input, &"-o", &output, &flag]));
        assert!(stdout.contains("Processed 1 file(s), skipped 0."), "{flag}: {stdout}");
        assert_eq!(read(&target).unwrap(), clean, "{flag}");
    }
}

#[test]
fn single_file_decrypts_next_to_itself_and_ignores_siblings() {
    let dir = TempDir::new("single-file");
    let input = input_with(&dir, &["test-aboba.png_", "test-default.rpgmvp"]);

    success(&run(&[&"decrypt", &"-f", &input.join("test-aboba.png_")]));

    assert!(input.join("test-aboba.png").exists());
    assert!(!input.join("test-default.png").exists());
}

#[test]
fn extract_key_prints_key_from_encrypted_file() {
    // Ogg keys come from the first two pages, so this also checks that the CLI reads enough of the file.
    let stdout = success(&run(&[&"extract-key", &"-f", &fixture("test-aboba.ogg_")]));

    assert!(
        stdout.starts_with(&format!("Encryption key: {ABOBA_KEY}\n")),
        "{stdout}"
    );
}

#[test]
fn extract_key_reads_system_json_with_bom() {
    let dir = TempDir::new("system-json");
    let path = dir.join("System.json");
    write(&path, format!("\u{feff}{{\"encryptionKey\": \"{ABOBA_KEY}\"}}")).unwrap();

    let stdout = success(&run(&[&"extract-key", &"-f", &path]));

    assert!(
        stdout.starts_with(&format!("Encryption key: {ABOBA_KEY}\n")),
        "{stdout}"
    );
}

#[test]
fn extract_key_rejects_unusable_system_json() {
    for (label, content, message) in [
        ("empty", r#"{"encryptionKey": ""}"#, "`encryptionKey` is empty"),
        ("missing", r#"{"currentVersion": 1}"#, "`encryptionKey` not found"),
        ("invalid", r#"{"encryptionKey": "zz"}"#, "Key must have a fixed length"),
    ] {
        let dir = TempDir::new(&format!("system-json-{label}"));
        let path = dir.join("System.json");
        write(&path, content).unwrap();

        let stderr = failure(&run(&[&"extract-key", &"-f", &path]));
        assert!(stderr.contains(message), "{label}: {stderr}");
    }
}

#[test]
fn extract_key_rejects_m4a_unsupported_and_missing_file() {
    let dir = TempDir::new("extract-key-rejects");
    let text = dir.join("notes.txt");
    write(&text, b"text").unwrap();

    let stderr = failure(&run(&[&"extract-key", &"-f", &fixture("test-aboba.m4a_")]));
    assert!(stderr.contains("M4A keys are guessed"), "{stderr}");

    let stderr = failure(&run(&[&"extract-key", &"-f", &text]));
    assert!(stderr.contains("Key can be extracted only from"), "{stderr}");

    let stderr = failure(&run(&[&"extract-key"]));
    assert!(stderr.contains("--file argument is not specified"), "{stderr}");
}

#[test]
fn encrypt_requires_key_and_engine() {
    let dir = TempDir::new("encrypt-args");

    let stderr = failure(&run(&[&"encrypt", &"-i", &dir.0, &"-E", &"mv"]));
    assert!(stderr.contains("--key argument is not specified"), "{stderr}");

    let stderr = failure(&run(&[&"encrypt", &"-i", &dir.0, &"-e", &ABOBA_KEY]));
    assert!(stderr.contains("--engine argument is not specified"), "{stderr}");
}

#[test]
fn file_and_input_dir_are_mutually_exclusive() {
    let out = run(&[&"decrypt", &"-f", &fixture("test-aboba.png_"), &"-i", &"."]);

    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot be used with"));
}

#[test]
fn rejects_wrong_extension_in_either_direction_or_missing_file() {
    let dir = TempDir::new("bad-file");
    let text = dir.join("notes.txt");
    let plain = dir.join("plain.png");
    let encrypted = dir.join("test-aboba.rpgmvp");
    write(&text, b"text").unwrap();
    write(&plain, PNG_MAGIC).unwrap();
    write(&encrypted, b"encrypted").unwrap();

    let stderr = failure(&run(&[&"decrypt", &"-f", &text]));
    assert!(stderr.contains("unsupported extension"), "{stderr}");

    // Decrypt takes encrypted extensions only, and encrypt takes plain ones only.
    let stderr = failure(&run(&[&"decrypt", &"-f", &plain]));
    assert!(stderr.contains("unsupported extension"), "{stderr}");

    let stderr = failure(&run(&[&"encrypt", &"-f", &encrypted, &"-E", &"mv", &"-e", &ABOBA_KEY]));
    assert!(stderr.contains("unsupported extension"), "{stderr}");

    let stderr = failure(&run(&[&"decrypt", &"-f", &dir.join("missing.rpgmvp")]));
    assert!(stderr.contains("--file argument expects file"), "{stderr}");
}

#[test]
fn encrypt_names_output_by_engine() {
    let dir = TempDir::new("engine-names");
    write_plain_png(&dir, "a.png");

    success(&run(&[
        &"encrypt",
        &"-i",
        &dir.0,
        &"-o",
        &dir.join("mv"),
        &"-E",
        &"mv",
        &"-e",
        &ABOBA_KEY,
    ]));
    success(&run(&[
        &"encrypt",
        &"-i",
        &dir.0,
        &"-o",
        &dir.join("mz"),
        &"-E",
        &"mz",
        &"-e",
        &ABOBA_KEY,
    ]));

    assert!(dir.join("mv/a.rpgmvp").exists());
    assert!(dir.join("mz/a.png_").exists());
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn two_inputs_mapping_to_one_output_fail_the_run() {
    let dir = TempDir::new("duplicate-output");
    let png = write_plain_png(&dir, "a.png");
    fs::copy(&png, dir.join("a.PNG")).unwrap();

    let stderr = failure(&run(&[
        &"encrypt",
        &"-i",
        &dir.0,
        &"-o",
        &dir.join("out"),
        &"-E",
        &"mv",
        &"-e",
        &ABOBA_KEY,
    ]));

    assert!(stderr.contains("also produced by another input file"), "{stderr}");
}

#[test]
fn outputs_differing_only_in_case_collide_on_every_system() {
    let dir = TempDir::new("case-collision");
    let input = input_with(&dir, &[]);
    // Both inputs exist on every file system, and both decrypt to a name that only differs in case.
    fs::copy(fixture("test-aboba.png_"), input.join("Foo.rpgmvp")).unwrap();
    fs::copy(fixture("test-aboba.png_"), input.join("foo.png_")).unwrap();
    let output = dir.join("out");

    let stderr = failure(&run(&[&"decrypt", &"-i", &input, &"-o", &output, &"-e", &ABOBA_KEY]));

    assert!(stderr.contains("also produced by another input file"), "{stderr}");
}

#[test]
fn a_broken_input_does_not_claim_the_output_name() {
    let dir = TempDir::new("broken-claim");
    let input = input_with(&dir, &[]);
    write(input.join("a.png_"), b"broken").unwrap();
    fs::copy(fixture("test-aboba.png_"), input.join("a.rpgmvp")).unwrap();
    let output = dir.join("out");

    let stderr = failure(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));

    assert!(stderr.contains("1 file(s) failed to process."), "{stderr}");
    assert!(output.join("a.png").exists());
}

#[test]
fn encrypt_rejects_an_empty_file() {
    let dir = TempDir::new("encrypt-empty");
    write(dir.join("empty.png"), b"").unwrap();
    let output = dir.join("out");

    let stderr = failure(&run(&[
        &"encrypt", &"-i", &dir.0, &"-o", &output, &"-E", &"mv", &"-e", &ABOBA_KEY,
    ]));

    assert!(stderr.contains("File is empty."), "{stderr}");
    assert!(!output.join("empty.rpgmvp").exists());
}

#[test]
fn encrypt_skips_existing_output_unless_overwrite_is_given() {
    let dir = TempDir::new("encrypt-overwrite");
    write_plain_png(&dir, "a.png");
    let output = dir.join("out");
    let target = output.join("a.rpgmvp");

    success(&run(&[
        &"encrypt", &"-i", &dir.0, &"-o", &output, &"-E", &"mv", &"-e", &ABOBA_KEY,
    ]));
    let clean = read(&target).unwrap();
    write(&target, b"old").unwrap();

    let stdout = success(&run(&[
        &"encrypt", &"-i", &dir.0, &"-o", &output, &"-E", &"mv", &"-e", &ABOBA_KEY,
    ]));
    assert!(stdout.contains("Processed 0 file(s), skipped 1."), "{stdout}");
    assert_eq!(read(&target).unwrap(), b"old");

    success(&run(&[
        &"encrypt",
        &"-i",
        &dir.0,
        &"-o",
        &output,
        &"-E",
        &"mv",
        &"-e",
        &ABOBA_KEY,
        &"--overwrite",
    ]));
    assert_eq!(read(&target).unwrap(), clean);
}

#[test]
fn encrypt_accepts_input_shorter_than_the_header() {
    let dir = TempDir::new("encrypt-short");
    let input = dir.join("in");
    create_dir_all(&input).unwrap();
    write(input.join("short.png"), b"\x89PNG").unwrap();
    let output = dir.join("out");

    success(&run(&[
        &"encrypt", &"-i", &input, &"-o", &output, &"-E", &"mv", &"-e", &ABOBA_KEY,
    ]));

    // The 16-byte RPG Maker header, then the 4 input bytes.
    assert_eq!(read(output.join("short.rpgmvp")).unwrap().len(), 20);
}

#[test]
fn decrypt_without_output_dir_writes_next_to_inputs() {
    let dir = TempDir::new("default-output");
    let input = input_with(&dir, &["test-default.rpgmvp"]);

    success(&run(&[&"decrypt", &"-i", &input]));

    assert!(input.join("test-default.png").exists());
    assert!(!dir.join("out").exists());
}

#[cfg(windows)]
#[test]
fn non_utf8_output_names_that_differ_only_in_unpaired_surrogate_do_not_collide() {
    use std::os::windows::ffi::OsStringExt;

    let dir = TempDir::new("surrogate-names");
    let input = dir.join("in");
    create_dir_all(&input).unwrap();
    // Two names that differ only in an unpaired surrogate. Lossy conversion would make both `x\u{FFFD}.png`.
    for unit in [0xD800_u16, 0xD801] {
        let mut wide: Vec<u16> = "x".encode_utf16().collect();
        wide.push(unit);
        wide.extend("_.png_".encode_utf16());
        let name = std::ffi::OsString::from_wide(&wide);
        fs::copy(fixture("test-aboba.png_"), input.join(name)).unwrap();
    }
    let output = dir.join("out");

    success(&run(&[&"decrypt", &"-i", &input, &"-o", &output, &"-e", &ABOBA_KEY]));

    assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
}

#[test]
fn subdirectories_with_matching_extensions_are_ignored() {
    let dir = TempDir::new("subdir-ext");
    let input = input_with(&dir, &["test-aboba.png_"]);
    create_dir_all(input.join("test-aboba.rpgmvp")).unwrap();
    let output = dir.join("out");

    let stdout = success(&run(&[&"decrypt", &"-i", &input, &"-o", &output]));

    assert!(stdout.contains("Processed 1 file(s), skipped 0."), "{stdout}");
    assert!(output.join("test-aboba.png").exists());
}

#[test]
fn encrypt_ogg_and_m4a_use_engine_extension_and_header() {
    let dir = TempDir::new("ogg-m4a");
    let input = dir.join("in");
    create_dir_all(&input).unwrap();
    write(input.join("a.ogg"), b"OggS\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
    write(input.join("b.m4a"), b"\0\0\0\x18ftypM4A \0\0\0\0M4A mp42").unwrap();

    for (engine, ogg_ext, m4a_ext) in [("mv", "rpgmvo", "rpgmvm"), ("mz", "ogg_", "m4a_")] {
        let output = dir.join(engine);
        success(&run(&[
            &"encrypt", &"-i", &input, &"-o", &output, &"-E", &engine, &"-e", &ABOBA_KEY,
        ]));

        for (name, ext) in [("a", ogg_ext), ("b", m4a_ext)] {
            let encrypted = read(output.join(format!("{name}.{ext}"))).unwrap();
            assert_eq!(&encrypted[..16], asset_decrypter::RPGM_HEADER, "{engine} {name}");
        }
    }
}

#[test]
fn corrupt_or_misnamed_assets_warn_on_decrypt_and_fail_extract_key() {
    let dir = TempDir::new("validate-content");
    let input = dir.join("in");
    create_dir_all(&input).unwrap();

    // Valid RPGMV header followed by zero bytes: not a valid PNG IHDR.
    let mut corrupt_png = asset_decrypter::RPGM_HEADER.to_vec();
    corrupt_png.resize(64, 0);
    let corrupt_path = input.join("corrupt.png_");
    write(&corrupt_path, &corrupt_png).unwrap();

    // A valid encrypted PNG renamed to `.m4a_` must not decrypt as an M4A.
    let misnamed_m4a = input.join("wrong.m4a_");
    fs::copy(fixture("test-aboba.png_"), &misnamed_m4a).unwrap();

    let output = dir.join("out");
    let out = run(&[&"decrypt", &"-i", &input, &"-o", &output]);
    success(&out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("2 decrypted file(s) don't look like valid data"),
        "{stderr}"
    );
    assert!(output.join("corrupt.png").exists());
    assert!(output.join("wrong.m4a").exists());

    let stderr = failure(&run(&[&"extract-key", &"-f", &corrupt_path]));
    assert!(stderr.contains("doesn't look like the file type"), "{stderr}");
}
