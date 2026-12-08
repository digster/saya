//! Files by name (the additions plan, checkpoint 5): a project's own files (pictures, models,
//! sounds, levels) read by the name they have in its `assets/` folder, the same call on every
//! platform. [`read`] gives a file's bytes; what they are is the project's to say (saya-assets
//! decodes a picture or a model).
//!
//! Where the folder is, by platform:
//!
//! - **A window** (and the command line): `assets/` beside the binary; else, while it's run by
//!   cargo (`cargo run`, `cargo test`), the crate's own `assets/`, which cargo names in
//!   `CARGO_MANIFEST_DIR`; or wherever `SAYA_ASSETS` says, before either.
//! - **iOS**: `assets/` in the app's bundle, which is beside its binary there too: the app's build
//!   copies the project's folder in (`ios/Config/copy-assets.sh`).
//! - **A page**: fetched from `assets/` beside the page. `saya serve` serves the project's folder
//!   there, and `saya build` copies it beside the page.
//!
//! A name is a path inside the folder, its parts joined by `/` (`textures/ground.jpg`); one that
//! would leave it (`..`, a leading `/`) is refused. A file that isn't there is an error that names
//! it and says where it was looked for.

use std::fmt;

/// Why a file couldn't be read: its name, and what went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    /// The name it was asked for by.
    pub name: String,
    /// What went wrong, and where it was looked for.
    pub reason: String,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "can't read the file {}: {}", self.name, self.reason)
    }
}

impl std::error::Error for FileError {}

impl FileError {
    fn new(name: &str, reason: impl Into<String>) -> Self {
        Self {
            name: name.to_owned(),
            reason: reason.into(),
        }
    }
}

/// The name's parts, unless it's empty or would leave the folder.
pub fn parts(name: &str) -> Result<Vec<&str>, FileError> {
    let parts: Vec<&str> = name.split('/').collect();
    if name.is_empty()
        || parts
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == ".." || part.contains('\\'))
    {
        return Err(FileError::new(
            name,
            "a name is a path inside assets/, its parts joined by /, none of them empty, . or ..",
        ));
    }
    Ok(parts)
}

/// The file named `name`'s bytes, from the project's `assets/` folder.
pub async fn read(name: &str) -> Result<Vec<u8>, FileError> {
    let parts = parts(name)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        native::read(name, &parts)
    }
    #[cfg(all(target_arch = "wasm32", feature = "web"))]
    {
        page::read(name, &parts).await
    }
    #[cfg(all(target_arch = "wasm32", not(feature = "web")))]
    {
        let _ = parts;
        Err(FileError::new(
            name,
            "a page reads files with saya-run's `web` feature on",
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::{Path, PathBuf};

    use super::FileError;

    /// The folders a file is looked for in, in order: `SAYA_ASSETS`, `assets/` beside the
    /// binary, and the crate's own `assets/` while cargo runs it.
    pub fn folders() -> Vec<PathBuf> {
        let mut folders = Vec::new();
        if let Some(asked) = std::env::var_os("SAYA_ASSETS") {
            folders.push(PathBuf::from(asked));
        }
        if let Some(beside) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("assets")))
        {
            folders.push(beside);
        }
        if let Some(crate_dir) = std::env::var_os("CARGO_MANIFEST_DIR") {
            folders.push(Path::new(&crate_dir).join("assets"));
        }
        folders
    }

    /// `name`'s bytes from the first of `folders` that exists.
    pub fn read_from(
        folders: &[PathBuf],
        name: &str,
        parts: &[&str],
    ) -> Result<Vec<u8>, FileError> {
        let Some(folder) = folders.iter().find(|folder| folder.is_dir()) else {
            let looked: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
            return Err(FileError::new(
                name,
                format!("no assets folder: looked for {}", looked.join(", ")),
            ));
        };
        let path = parts
            .iter()
            .fold(folder.clone(), |path, part| path.join(part));
        std::fs::read(&path).map_err(|e| FileError::new(name, format!("{} ({e})", path.display())))
    }

    pub fn read(name: &str, parts: &[&str]) -> Result<Vec<u8>, FileError> {
        let bytes = read_from(&folders(), name, parts)?;
        tracing::debug!("read {name}: {} bytes", bytes.len());
        Ok(bytes)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{folders, read_from};

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod page {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    use super::FileError;

    /// What a promise refused with, as text.
    fn said(value: wasm_bindgen::JsValue) -> String {
        value
            .dyn_ref::<js_sys::Error>()
            .map(|e| String::from(e.message()))
            .or_else(|| value.as_string())
            .unwrap_or_else(|| format!("{value:?}"))
    }

    /// `name`'s bytes, fetched from `assets/` beside the page.
    pub async fn read(name: &str, parts: &[&str]) -> Result<Vec<u8>, FileError> {
        let url = format!("assets/{}", parts.join("/"));
        let window =
            web_sys::window().ok_or_else(|| FileError::new(name, "no window to fetch it from"))?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&url))
            .await
            .map_err(|e| FileError::new(name, format!("{url}: {}", said(e))))?
            .dyn_into()
            .map_err(|_| FileError::new(name, format!("{url}: no response")))?;
        if !response.ok() {
            return Err(FileError::new(
                name,
                format!(
                    "{url}: HTTP {} {}",
                    response.status(),
                    response.status_text()
                ),
            ));
        }
        let buffer = response
            .array_buffer()
            .map_err(|e| FileError::new(name, format!("{url}: {}", said(e))))?;
        let buffer = JsFuture::from(buffer)
            .await
            .map_err(|e| FileError::new(name, format!("{url}: {}", said(e))))?;
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        tracing::debug!("fetched {url}: {} bytes", bytes.len());
        Ok(bytes)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A folder of its own under the target directory, with `files` in it.
    fn folder(test: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("saya-files-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, bytes) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        dir
    }

    #[test]
    fn a_name_is_a_path_inside_the_folder() {
        assert_eq!(
            parts("textures/ground.jpg").unwrap(),
            ["textures", "ground.jpg"]
        );
        for bad in [
            "",
            "/etc/passwd",
            "../secret",
            "a//b",
            "a/./b",
            "a\\b",
            "dir/",
        ] {
            let error = parts(bad).unwrap_err();
            assert_eq!(error.name, bad);
            assert!(
                error.to_string().contains("a path inside assets/"),
                "{error}"
            );
        }
    }

    #[test]
    fn reads_from_the_first_folder_there_is_and_names_a_missing_file() {
        let there = folder("first", &[("sign.png", b"PNG"), ("deep/a.txt", b"deep")]);
        let nowhere = there.with_extension("missing");
        let folders = [nowhere.clone(), there.clone()];
        assert_eq!(
            read_from(&folders, "sign.png", &["sign.png"]).unwrap(),
            b"PNG"
        );
        assert_eq!(
            read_from(&folders, "deep/a.txt", &["deep", "a.txt"]).unwrap(),
            b"deep"
        );
        let missing = read_from(&folders, "gone.jpg", &["gone.jpg"]).unwrap_err();
        assert_eq!(missing.name, "gone.jpg");
        let message = missing.to_string();
        assert!(
            message.starts_with("can't read the file gone.jpg:"),
            "{message}"
        );
        assert!(
            message.contains(&there.join("gone.jpg").display().to_string()),
            "{message}"
        );
        let none = read_from(&[nowhere], "x", &["x"]).unwrap_err();
        assert!(none.reason.starts_with("no assets folder"), "{none}");
        let _ = std::fs::remove_dir_all(there);
    }

    #[test]
    fn run_by_cargo_it_looks_beside_the_binary_then_in_the_crates_own_folder() {
        let folders = folders();
        let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert_eq!(folders.last(), Some(&crate_dir));
        let exe = std::env::current_exe().unwrap();
        assert!(folders.contains(&exe.parent().unwrap().join("assets")));
    }

    #[test]
    fn read_names_a_missing_file_however_it_was_asked() {
        let error = pollster::block_on(read("no/such/file.png")).unwrap_err();
        assert_eq!(error.name, "no/such/file.png");
        assert!(error.to_string().contains("no/such/file.png"), "{error}");
    }
}
