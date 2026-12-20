use rpgm_asset_decrypter_lib::{DEFAULT_KEY, Decrypter, FileType, decrypt, validate_content};
use std::{env, fs, fs::File, io::Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [source, png, output] = args.as_slice() else {
        return Err("usage: basic image.rpgmvp image.png converted.rpgmvp".into());
    };

    let asset = fs::read(source)?;
    validate_content(&asset, FileType::Png)?;
    let plain = decrypt(&asset, FileType::Png)?;
    File::create_new(png)?.write_all(&plain)?;

    let mut project = Decrypter::new();
    project.set_key_from_str(DEFAULT_KEY)?;
    File::create_new(output)?.write_all(&project.encrypt(&plain)?)?;
    Ok(())
}
