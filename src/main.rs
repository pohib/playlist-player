slint::include_modules!();

use slint::{ModelRc, VecModel};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "playlist_player_native=info".into()),
        )
        .init();

    let data_dir = playlist_player_native::storage::data_directory()?;
    std::fs::create_dir_all(&data_dir)?;
    let playlists = playlist_player_native::storage::load_or_import_library(&data_dir)?;
    tracing::info!(
        path = %data_dir.display(),
        playlists = playlists.len(),
        "native library loaded"
    );

    let rows = playlists
        .iter()
        .map(|playlist| {
            let title = playlist
                .get("title")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.trim().is_empty() && !value.eq_ignore_ascii_case("null"))
                .unwrap_or("Без названия");
            let id = playlist
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let count = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .map_or(0, Vec::len);
            PlaylistInfo {
                id: id.into(),
                title: title.into(),
                track_count: format!("{count} треков").into(),
            }
        })
        .collect::<Vec<_>>();

    let window = AppWindow::new()?;
    window.set_playlists(ModelRc::new(VecModel::from(rows)));
    window.run()?;
    Ok(())
}
