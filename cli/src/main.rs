use anyhow::{Result, bail};
use asset_decrypter::{
    DECRYPTED_ASSET_EXTS, Decrypter, ENCRYPTED_ASSET_EXTS, FileType, HEADER_LENGTH, M4A_EXT, OGG_EXT, PNG_EXT,
    RPGM_HEADER, validate_content_prefix,
};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{Value, from_str};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs::{File, create_dir_all, read_dir, read_to_string, remove_file},
    io::{self, Read, Write, copy},
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Engine {
    MV,
    MZ,
}

#[derive(Parser)]
#[command(
    about = "Decrypt/encrypt RPG Maker MV/MZ audio and image assets.",
    version,
    next_line_help = true,
    term_width = 120
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Encryption key. Not needed for decrypting, which reads the key from the files
    #[arg(short = 'e', long, global = true)]
    key: Option<String>,
    /// Game engine - `mv` or `mz`. Required for encryption
    #[arg(short = 'E', long, global = true)]
    engine: Option<Engine>,
    /// Input directory (not recursive), e.g. `www/img/tilesets`
    #[arg(short, long, default_value = "./", hide_default_value = true, global = true)]
    input_dir: PathBuf,
    /// Output directory (created if missing). Defaults to the input directory, or the file's directory with `--file`
    #[arg(short, long, global = true)]
    output_dir: Option<PathBuf>,
    /// File path (for single file processing or key extraction)
    #[arg(short, long, global = true, conflicts_with = "input_dir")]
    file: Option<PathBuf>,
    /// Overwrite output files that already exist. Without it, existing files are skipped
    #[arg(long, visible_alias = "force", global = true)]
    overwrite: bool,
}

#[derive(Clone, Copy, Eq, PartialEq, Subcommand)]
enum Command {
    /// Encrypts .png/.ogg/.m4a assets. Requires `--engine` and `--key` arguments to be set
    ///
    /// .ogg => .rpgmvo/.ogg_
    ///
    /// .png => .rpgmvp/.png_
    ///
    /// .m4a => .rpgmvm/.m4a_
    Encrypt,

    /// Decrypts encrypted assets. Automatically deduces the key for each processed file
    ///
    /// .rpgmvo/.ogg_ => .ogg
    ///
    /// .rpgmvp/.png_ => .png
    ///
    /// .rpgmvm/.m4a_ => .m4a
    Decrypt,

    /// Extracts the key from the `--file` argument. Works on System.json or an encrypted PNG or OGG file only
    ExtractKey,
}

/// Returns the `allowed` entry matching `path`'s extension, case-insensitively. Canonical spelling, for matching against the extension constants.
fn matching_extension(path: &Path, allowed: &[&'static str]) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    allowed
        .iter()
        .copied()
        .find(|candidate| candidate.eq_ignore_ascii_case(extension))
}

// `decrypt_file` reads this much at once, which also spares small files a second read.
const PREFIX_LENGTH: usize = 256 * 1024;
const _: () = assert!(
    PREFIX_LENGTH >= FileType::Png.validate_prefix_len()
        && PREFIX_LENGTH >= FileType::Ogg.validate_prefix_len()
        && PREFIX_LENGTH >= FileType::M4a.validate_prefix_len()
);

/// `name` in lowercase, for matching without case. Unlike [`str::to_lowercase`], a `Σ` lowers the same wherever it is.
fn fold_case(name: &str) -> String {
    let mut folded = String::with_capacity(name.len());
    folded.extend(name.chars().flat_map(char::to_lowercase));
    folded
}

/// Creates `output` and fills it with `write`. On failure the partial file is removed, since a leftover would be
/// skipped as already existing on the next run.
fn create_with(output: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut output_file = File::create(output)?;
    if let Err(error) = write(&mut output_file) {
        drop(output_file);
        let _ = remove_file(output);
        return Err(error);
    }
    Ok(())
}

struct Processor<'a> {
    decrypter: Decrypter,
    command: Command,
    engine: Engine,
    output_dir: &'a Path,
    input_dir: &'a Path,
    file: Option<&'a PathBuf>,
    global_key_set: bool,
    overwrite: bool,
    claimed_outputs: HashSet<OsString>,
    /// Count of written files that don't look like their type, and the first of them.
    suspicious: usize,
    first_suspicious: Option<PathBuf>,
}

impl<'a> Processor<'a> {
    pub fn new(cli: &'a Cli) -> Result<Self> {
        let mut decrypter = Decrypter::new();
        let mut engine = Engine::MV;

        if let Some(file) = &cli.file {
            if !file.is_file() {
                bail!("--file argument expects file as its argument.");
            }
        } else if cli.command == Command::ExtractKey {
            bail!("--file argument is not specified.");
        }

        if let Some(key) = &cli.key {
            decrypter.set_key_from_str(key)?;
        } else if cli.command == Command::Encrypt {
            bail!("--key argument is not specified.");
        }

        if let Some(eng) = cli.engine {
            engine = eng;
        } else if cli.command == Command::Encrypt {
            bail!("--engine argument is not specified.");
        }

        // Path::new is free, so the eager unwrap_or costs nothing.
        let output_dir = match (&cli.output_dir, &cli.file) {
            (Some(dir), _) => dir.as_path(),
            // A bare file name has an empty parent, which is not a usable directory.
            (None, Some(file)) => file
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new(".")),
            (None, None) => cli.input_dir.as_path(),
        };

        Ok(Self {
            decrypter,
            command: cli.command,
            engine,
            output_dir,
            input_dir: &cli.input_dir,
            file: cli.file.as_ref(),
            global_key_set: cli.key.is_some(),
            overwrite: cli.overwrite,
            claimed_outputs: HashSet::new(),
            suspicious: 0,
            first_suspicious: None,
        })
    }

    /// Two inputs mapping to one output is an error, even with `--overwrite`. Returns the key to insert into
    /// `claimed_outputs` once `output` is written or skipped, so a broken input doesn't block a good one.
    fn unclaimed_output(&self, output: &Path) -> Result<OsString> {
        // Names match without case on every platform, so `Foo.png` and `foo.png` are one file.
        // Only valid UTF-8 is folded. Lossy conversion would merge different non-UTF-8 names into one key.
        let key = output.as_os_str().to_str().map_or_else(
            || output.as_os_str().to_os_string(),
            |name| OsString::from(fold_case(name)),
        );
        if self.claimed_outputs.contains(&key) {
            bail!(
                "{} is also produced by another input file in this run.",
                output.display()
            );
        }
        Ok(key)
    }

    /// `extension` must be the canonical spelling returned by [`matching_extension`].
    /// Returns `Ok(false)` if skipped because the output already exists.
    fn decrypt_file(&mut self, file: &Path, extension: &str) -> Result<bool> {
        // `Path::extension` is `Some` only if `Path::file_name` is, and callers only pass paths with an extension.
        let file_name = unsafe { file.file_name().unwrap_unchecked() };

        // `extension` comes from `ENCRYPTED_ASSET_EXTS`, so it always has a file type.
        let file_type = FileType::try_from(extension).unwrap();
        let output = self
            .output_dir
            .join(file_name)
            .with_extension(file_type.decrypted_extension());
        let claim = self.unclaimed_output(&output)?;
        if !self.overwrite && output.exists() {
            self.claimed_outputs.insert(claim);
            return Ok(false);
        }

        let mut input = File::open(file)?;
        // Content checks only warn: the file is written anyway.
        let mut looks_valid = true;
        let mut prefix = if self.global_key_set {
            let mut buf = Vec::with_capacity(HEADER_LENGTH * 2);
            Read::by_ref(&mut input)
                .take((HEADER_LENGTH * 2) as u64)
                .read_to_end(&mut buf)?;
            buf
        } else {
            let file_len = input.metadata()?.len();
            let mut buf = Vec::with_capacity(PREFIX_LENGTH.min(file_len as usize));
            Read::by_ref(&mut input)
                .take(PREFIX_LENGTH as u64)
                .read_to_end(&mut buf)?;
            looks_valid = validate_content_prefix(&buf, file_len, file_type).is_ok();
            self.decrypter.set_key_from_content(&buf, file_type)?;
            buf
        };

        let decrypted = self.decrypter.decrypt_in_place(&mut prefix)?;

        // Without `--key` the key is derived from the same header this check reads, so it can only fail with `--key`.
        if self.global_key_set {
            looks_valid = file_type.check_plain(decrypted).is_ok();
        }

        // Create first: if creating fails (e.g. read-only output), the existing file is left alone.
        // No temp file: a run takes about a second on a 500-SLoC tool, and a failed run is simply repeated, so a rename
        // step is not worth it.
        create_with(&output, |output_file| {
            output_file
                .write_all(decrypted)
                .and_then(|()| copy(&mut input, output_file).map(|_| ()))
        })?;
        self.claimed_outputs.insert(claim);
        if !looks_valid {
            self.suspicious += 1;
            self.first_suspicious.get_or_insert_with(|| file.to_path_buf());
        }

        Ok(true)
    }

    /// `extension` must be the canonical spelling returned by [`matching_extension`].
    /// Returns `Ok(false)` if skipped because the output already exists.
    fn encrypt_file(&mut self, file: &Path, extension: &str) -> Result<bool> {
        // `Path::extension` is `Some` only if `Path::file_name` is, and callers only pass paths with an extension.
        let file_name = unsafe { file.file_name().unwrap_unchecked() };

        let file_type = match extension {
            PNG_EXT => FileType::Png,
            OGG_EXT => FileType::Ogg,
            M4A_EXT => FileType::M4a,
            _ => unreachable!(),
        };
        let new_extension = file_type.encrypted_extension(matches!(self.engine, Engine::MZ));
        let output = self.output_dir.join(file_name).with_extension(new_extension);
        let claim = self.unclaimed_output(&output)?;
        if !self.overwrite && output.exists() {
            self.claimed_outputs.insert(claim);
            return Ok(false);
        }

        let mut input = File::open(file)?;
        let mut head = [0u8; HEADER_LENGTH];
        let mut head_len = 0;
        while head_len < HEADER_LENGTH {
            let read = input.read(&mut head[head_len..])?;
            if read == 0 {
                break;
            }
            head_len += read;
        }

        // An empty payload encrypts to a bare header, which `decrypt` rejects.
        if head_len == 0 {
            bail!("File is empty.");
        }

        self.decrypter.encrypt_in_place(&mut head[..head_len])?;
        create_with(&output, |output_file| {
            output_file
                .write_all(RPGM_HEADER)
                .and_then(|()| output_file.write_all(&head[..head_len]))
                .and_then(|()| copy(&mut input, output_file).map(|_| ()))
        })?;
        self.claimed_outputs.insert(claim);

        Ok(true)
    }

    pub fn extract_key(&mut self) -> Result<()> {
        // `Processor::new` rejects `ExtractKey` without `--file`, and `self.file` is set only from `cli.file`, so it is `Some` here.
        let file_path = unsafe { self.file.unwrap_unchecked() };

        if file_path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("System.json"))
        {
            let content = read_to_string(file_path)?;
            // Some editors prepend a BOM, which serde_json rejects.
            let system: Value = from_str(content.trim_start_matches('\u{feff}'))?;

            let key = match system["encryptionKey"].as_str() {
                Some("") => bail!("`encryptionKey` is empty in System.json."),
                Some(key) => key,
                None => bail!("`encryptionKey` not found in System.json. The game is probably not encrypted."),
            };
            self.decrypter.set_key_from_str(key)?;

            println!("Encryption key: {key}");
        } else if let Some(extension) = matching_extension(file_path, ENCRYPTED_ASSET_EXTS) {
            // `extension` is one of `ENCRYPTED_ASSET_EXTS`, which all have a file type.
            let file_type = FileType::try_from(extension).unwrap();
            // The M4A key is partly guessed, so it may not be the project key.
            if file_type.is_m4a() {
                bail!("M4A keys are guessed, so they can't be extracted. Use a PNG or OGG file, or `System.json`.");
            }
            let input = File::open(file_path)?;
            let file_len = input.metadata()?.len();
            let prefix_len = file_type.validate_prefix_len();
            let mut prefix = Vec::with_capacity(prefix_len.min(file_len as usize));
            input.take(prefix_len as u64).read_to_end(&mut prefix)?;
            validate_content_prefix(&prefix, file_len, file_type)?;
            let key = self.decrypter.set_key_from_content(&prefix, file_type)?;
            println!("Encryption key: {key}");
        } else {
            bail!("Key can be extracted only from `System.json` file or RPG Maker encrypted file.");
        }

        Ok(())
    }

    pub fn process(&mut self) -> Result<()> {
        if self.command == Command::ExtractKey {
            return self.extract_key();
        }

        let allowed_extensions = if self.command == Command::Encrypt {
            DECRYPTED_ASSET_EXTS
        } else {
            ENCRYPTED_ASSET_EXTS
        };

        // Read the input first, so a mistyped path fails without creating an empty output folder
        let entries: Vec<std::io::Result<PathBuf>> = if let Some(file) = self.file {
            if matching_extension(file, allowed_extensions).is_none() {
                bail!("{} has unsupported extension.", file.display());
            }
            vec![Ok(file.clone())]
        } else {
            read_dir(self.input_dir)?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        };
        create_dir_all(self.output_dir)?;

        let mut processed: usize = 0;
        let mut skipped: usize = 0;
        let mut failed: usize = 0;

        for entry in entries {
            let path = match entry {
                Ok(path) => path,
                Err(error) => {
                    eprintln!("{}: {error}", self.input_dir.display());
                    failed += 1;
                    continue;
                }
            };
            let Some(extension) = matching_extension(&path, allowed_extensions) else {
                continue;
            };
            if !path.is_file() {
                continue;
            }

            // A single broken file shouldn't throw away the rest of the batch.
            let result = if self.command == Command::Decrypt {
                self.decrypt_file(&path, extension)
            } else {
                self.encrypt_file(&path, extension)
            };
            match result {
                Ok(true) => processed += 1,
                Ok(false) => skipped += 1,
                Err(error) => {
                    eprintln!("{}: {error:#}", path.display());
                    failed += 1;
                }
            }
        }

        println!("Processed {processed} file(s), skipped {skipped}.");
        if skipped > 0 {
            println!("Use --overwrite to overwrite skipped files.");
        }

        if let Some(first) = &self.first_suspicious {
            eprintln!(
                "Warning: {} decrypted file(s) don't look like valid data, such as {}. The key may be wrong, or the \
                 file corrupted or misnamed.",
                self.suspicious,
                first.display()
            );
        }

        if failed > 0 {
            bail!("{failed} file(s) failed to process.");
        }

        Ok(())
    }
}

fn main() -> Result<()> {
    let start_time = Instant::now();

    let cli = Cli::parse();
    let mut processor = Processor::new(&cli)?;
    processor.process()?;

    println!("Elapsed: {:.2}s", start_time.elapsed().as_secs_f32());
    Ok(())
}

#[cfg(test)]
mod tests;
