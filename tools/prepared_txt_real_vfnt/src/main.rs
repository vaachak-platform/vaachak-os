use prepared_txt_real_vfnt::{prepare_cache, FontData, Options, Script, SCRIPTS, SCRIPT_COUNT};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

struct Args {
    book: PathBuf,
    /// Font file per script, indexed by `Script::index()`; Latin is required.
    font_paths: [Option<PathBuf>; SCRIPT_COUNT],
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
    let mut font_bytes: Vec<Option<Vec<u8>>> = Vec::with_capacity(SCRIPT_COUNT);
    for script in SCRIPTS {
        font_bytes.push(
            args.font_paths[script.index()]
                .as_ref()
                .map(|path| read_required_file(path, &format!("{} font", script.name())))
                .transpose()?,
        );
    }
    let mut fonts = FontData::default();
    for script in SCRIPTS {
        if let Some(data) = font_bytes[script.index()].as_deref() {
            fonts.set(script, data);
        }
    }

    let prepared = prepare_cache(&text, &fonts, &args.options)?;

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
    let mut options = Options::new(required_string(&values, "--device-path")?);
    options.title = title;
    for script in SCRIPTS {
        let key = format!("--{}-size", script.key());
        options.sizes[script.index()] = optional_f32(&values, &key, script.default_size())?;
    }
    options.line_height = optional_i16(&values, "--line-height")?;
    options.page_width = optional_i16(&values, "--page-width")?.unwrap_or(464);
    options.page_height = optional_i16(&values, "--page-height")?.unwrap_or(730);
    options.margin_x = optional_i16(&values, "--margin-x")?.unwrap_or(0);
    options.margin_y = optional_i16(&values, "--margin-y")?.unwrap_or(4);
    options.word_wrap = optional_i16(&values, "--word-wrap")?.unwrap_or(0) != 0;

    let mut font_paths: [Option<PathBuf>; SCRIPT_COUNT] = Default::default();
    font_paths[Script::Latin.index()] = Some(required_path(&values, "--latin-font")?);
    for script in SCRIPTS.into_iter().skip(1) {
        font_paths[script.index()] = optional_path(&values, &format!("--{}-font", script.key()));
    }
    for key in values.keys() {
        let known = matches!(
            key.as_str(),
            "--book"
                | "--device-path"
                | "--out"
                | "--title"
                | "--line-height"
                | "--page-width"
                | "--page-height"
                | "--margin-x"
                | "--margin-y"
        ) || SCRIPTS.iter().any(|s| {
            *key == format!("--{}-font", s.key()) || *key == format!("--{}-size", s.key())
        });
        if !known {
            return Err(format!("unknown option {key}\n{}", usage()));
        }
    }
    Ok(Args {
        book,
        font_paths,
        out: required_path(&values, "--out")?,
        options,
    })
}

fn usage() -> String {
    let scripts: Vec<String> = SCRIPTS
        .iter()
        .skip(1)
        .map(|s| format!("--{}-font", s.key()))
        .collect();
    format!(
        "usage: prepared-txt-real-vfnt --book <TXT> --device-path <PATH> --latin-font <TTF> --out <FCACHE>\n  plus a font for each script the book uses: {}\n  optional sizes: --<script>-size <PX>",
        scripts.join(", ")
    )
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
