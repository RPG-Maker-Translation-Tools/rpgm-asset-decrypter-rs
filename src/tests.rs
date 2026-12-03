use super::create_with;
use std::{
    fs::{read, remove_file},
    io::{self, Write},
    path::PathBuf,
};

fn output_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("rpgmasd-{name}-{}", std::process::id()))
}

#[test]
fn write_error_removes_the_partial_file_and_returns_the_error() {
    let path = output_path("create-with-error");
    let error = create_with(&path, |file| {
        file.write_all(b"partial")?;
        Err(io::Error::other("disk full"))
    })
    .unwrap_err();

    assert_eq!(error.to_string(), "disk full");
    assert!(!path.exists());
}

#[test]
fn success_keeps_the_written_file() {
    let path = output_path("create-with-ok");
    create_with(&path, |file| file.write_all(b"whole")).unwrap();

    assert_eq!(read(&path).unwrap(), b"whole");
    remove_file(&path).unwrap();
}
