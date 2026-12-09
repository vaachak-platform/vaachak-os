use prepared_txt_real_vfnt::{prepare_cache, FontData, Options};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

struct Args {
    book: PathBuf,
    latin_font: PathBuf,
    devanagari_font: PathBuf,
    gujarati_font: Option<PathBuf>,
    out: PathBuf,
    options: Options,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let text =
        fs::read_to_string(&args.book).map_err(|err| format!("read book as UTF-8: {err}"))?;
    let latin_data = read_required_file(&args.latin_font, "Latin font")?;
    let devanagari_data = read_required_file(&args.devanagari_font, "Devanagari font")?;
    let gujarati_data = args
        .gujarati_font
        .as_ref()
        .map(|path| read_required_file(path, "Gujarati font"))
        .transpose()?;

    let prepared = prepare_cache(
        &text,
        &FontData {
            latin: &latin_data,
            devanagari: &devanagari_data,
            gujarati: gujarati_data.as_deref(),
        },
        &args.options,
    )?;

    let book_id = &prepared.book_id;
    let final_cache_dir = args.out.join(book_id);
    let cache_dir = args.out.join(format!("{book_id}.TMP"));
    let backup_cache_dir = args.out.join(format!("{book_id}.BAK"));
    fs::create_dir_all(&args.out).map_err(|err| format!("create output directory: {err}"))?;
    remove_dir_if_present(&cache_dir, "remove stale staging cache")?;
    remove_dir_if_present(&backup_cache_dir, "remove stale backup cache")?;
    fs::create_dir_all(&cache_dir)
        .map_err(|err| format!("create staging cache directory: {err}"))?;
    for (name, data) in &prepared.files {
        fs::write(cache_dir.join(name), data).map_err(|err| format!("write {name}: {err}"))?;
    }
    replace_cache_directory(&cache_dir, &final_cache_dir, &backup_cache_dir)?;

    println!("book_id={book_id}");
    println!("prepared cache: {}", final_cache_dir.display());
    print!("{}", prepared.summary_lines());
    Ok(())
}

fn remove_dir_if_present(path: &Path, context: &str) -> Result<(), String> {
    if path.exists() {
        fs::remove_dir_all(path).map_err(|err| format!("{context}: {err}"))?;
    }
    Ok(())
}

fn replace_cache_directory(staged: &Path, final_dir: &Path, backup: &Path) -> Result<(), String> {
    let had_previous = final_dir.exists();
    if had_previous {
        fs::rename(final_dir, backup)
            .map_err(|err| format!("move previous cache to backup: {err}"))?;
    }
    match fs::rename(staged, final_dir) {
        Ok(()) => {
            remove_dir_if_present(backup, "remove replaced cache backup")?;
            Ok(())
        }
        Err(err) => {
            if had_previous && backup.exists() {
                let _ = fs::rename(backup, final_dir);
            }
            Err(format!("activate staged cache: {err}"))
        }
    }
}

fn read_required_file(path: &Path, label: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|err| format!("{label} missing or unreadable: {err}"))
}

fn parse_args() -> Result<Args, String> {
    let mut values = BTreeMap::new();
    let mut iter = env::args().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--help" || arg == "-h" {
            return Err(usage());
        }
        if !arg.starts_with("--") {
            return Err(format!("unexpected argument: {arg}\n{}", usage()));
        }
        let Some(value) = iter.next() else {
            return Err(format!("missing value for {arg}"));
        };
        values.insert(arg, value);
    }
    let book = required_path(&values, "--book")?;
    let title = values
        .get("--title")
        .cloned()
        .unwrap_or_else(|| "Prepared TXT Smoke".to_string());
    Ok(Args {
        book,
        latin_font: required_path(&values, "--latin-font")?,
        devanagari_font: required_path(&values, "--devanagari-font")?,
        gujarati_font: optional_path(&values, "--gujarati-font"),
        out: required_path(&values, "--out")?,
        options: Options {
            device_path: required_string(&values, "--device-path")?,
            title,
            latin_size: optional_f32(&values, "--latin-size", 18.0)?,
            devanagari_size: optional_f32(&values, "--devanagari-size", 22.0)?,
            gujarati_size: optional_f32(&values, "--gujarati-size", 22.0)?,
            line_height: optional_i16(&values, "--line-height")?,
            page_width: optional_i16(&values, "--page-width")?.unwrap_or(464),
            page_height: optional_i16(&values, "--page-height")?.unwrap_or(730),
            margin_x: optional_i16(&values, "--margin-x")?.unwrap_or(0),
            margin_y: optional_i16(&values, "--margin-y")?.unwrap_or(4),
        },
    })
}

fn usage() -> String {
    "usage: prepared-txt-real-vfnt --book <TXT> --device-path <PATH> --latin-font <TTF> --devanagari-font <TTF> [--gujarati-font <TTF>] --out <FCACHE>".to_string()
}

fn required_path(values: &BTreeMap<String, String>, key: &str) -> Result<PathBuf, String> {
    Ok(PathBuf::from(required_string(values, key)?))
}

fn optional_path(values: &BTreeMap<String, String>, key: &str) -> Option<PathBuf> {
    values.get(key).map(|value| PathBuf::from(value.as_str()))
}

fn required_string(values: &BTreeMap<String, String>, key: &str) -> Result<String, String> {
    values
        .get(key)
        .cloned()
        .ok_or_else(|| format!("missing required argument {key}"))
}

fn optional_f32(values: &BTreeMap<String, String>, key: &str, default: f32) -> Result<f32, String> {
    match values.get(key) {
        Some(value) => value.parse().map_err(|_| format!("invalid {key}: {value}")),
        None => Ok(default),
    }
}

fn optional_i16(values: &BTreeMap<String, String>, key: &str) -> Result<Option<i16>, String> {
    values
        .get(key)
        .map(|value| value.parse().map_err(|_| format!("invalid {key}: {value}")))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_font_files() {
        let result = read_required_file(Path::new("/definitely/missing/font.ttf"), "font");
        assert!(result.is_err());
    }
}
