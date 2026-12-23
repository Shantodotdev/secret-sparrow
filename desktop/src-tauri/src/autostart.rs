//! The entry that starts the app, hidden in the tray, when the user logs in.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const FILE: &str = "autostart/secret-sparrow.desktop";

/// Whether the app starts at login. `config` is the user's configuration folder.
pub fn enabled(config: &Path) -> bool {
    config.join(FILE).symlink_metadata().is_ok()
}

/// Writes or removes the entry.
pub fn set(config: &Path, on: bool) -> io::Result<()> {
    let path = config.join(FILE);
    if !on {
        return match fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }

    let entry = entry(&program()?)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    ssp_core::files::write_atomic(&path, entry.as_bytes()).map_err(io::Error::other)
}

/// The program to start. An AppImage runs from a mount that is gone at the next login, so its
/// own file is named instead.
fn program() -> io::Result<PathBuf> {
    match env::var_os("APPIMAGE").map(PathBuf::from).filter(|path| path.is_absolute()) {
        Some(image) => Ok(image),
        None => env::current_exe(),
    }
}

/// The text of the entry, with the path quoted as the desktop entry specification asks.
fn entry(program: &Path) -> io::Result<String> {
    let path = program
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("the program's path cannot be written to an entry"))?;

    let mut quoted = String::new();
    for letter in path.chars() {
        match letter {
            // Escaped once for the quoted argument and once more for the string value.
            '"' | '`' | '$' => quoted.push_str("\\\\"),
            '\\' => quoted.push_str("\\\\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(letter);
    }

    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Secret Sparrow\n\
         Exec=\"{quoted}\" --hidden\nIcon=secret-sparrow\nTerminal=false\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_is_written_and_removed() {
        let config = tempfile::tempdir().unwrap();
        assert!(!enabled(config.path()));

        set(config.path(), true).unwrap();
        assert!(enabled(config.path()));
        let text = fs::read_to_string(config.path().join(FILE)).unwrap();
        assert!(text.contains("\" --hidden\n"));

        set(config.path(), false).unwrap();
        set(config.path(), false).unwrap();
        assert!(!enabled(config.path()));
    }

    #[test]
    fn a_path_cannot_break_out_of_the_command_line() {
        let text = entry(Path::new("/opt/a \"b\" $c 100%/app")).unwrap();
        assert!(text.contains(r#"Exec="/opt/a \\"b\\" \\$c 100%%/app" --hidden"#));

        assert!(entry(Path::new("/opt/app\nExec=sh")).is_err());
    }
}
