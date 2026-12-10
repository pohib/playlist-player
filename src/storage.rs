use anyhow::{Context, Result};
use directories::ProjectDirs;
use std::path::PathBuf;

/// Keep the Windows data location stable during migration. The native app uses
/// a dedicated subdirectory until the compatibility importer is implemented;
/// it never overwrites the existing Electron userData directory.
pub fn data_directory() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("ru", "Pohib", "Playlist Player")
        .context("could not resolve the application data directory")?;
    Ok(dirs.data_dir().join("native"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_directory_is_dedicated_to_native_migration() {
        let path = data_directory().expect("data directory");
        assert!(path.ends_with("native"));
        assert!(path.to_string_lossy().to_lowercase().contains("playlist"));
    }
}
