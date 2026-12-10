slint::include_modules!();

use slint::{ModelRc, VecModel};

fn format_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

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
                .filter(|value| {
                    !value.trim().is_empty() && !value.eq_ignore_ascii_case("null")
                })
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

    let library_for_navigation = playlists.clone();
    let navigation_window = window.as_weak();
    window.on_open_playlist(move |playlist_id| {
        let Some(window) = navigation_window.upgrade() else {
            return;
        };
        let Some(playlist) = library_for_navigation.iter().find(|playlist| {
            playlist.get("id").and_then(serde_json::Value::as_str)
                == Some(playlist_id.as_str())
        }) else {
            return;
        };

        let title = playlist
            .get("title")
            .and_then(serde_json::Value::as_str)
            .filter(|value| {
                !value.trim().is_empty() && !value.eq_ignore_ascii_case("null")
            })
            .unwrap_or("Без названия");
        let tracks = playlist
            .get("tracks")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .map(|track| {
                let title = track
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| {
                        !value.trim().is_empty() && !value.eq_ignore_ascii_case("null")
                    })
                    .unwrap_or("Без названия");
                let artist = track
                    .get("artist")
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or("Неизвестный исполнитель");
                let duration = track
                    .get("duration")
                    .and_then(serde_json::Value::as_u64)
                    .map(format_duration)
                    .unwrap_or_else(|| "—:—".to_string());
                let id = track
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                TrackInfo {
                    id: id.into(),
                    title: title.into(),
                    artist: artist.into(),
                    duration: duration.into(),
                }
            })
            .collect::<Vec<_>>();

        window.set_selected_playlist_title(title.into());
        window.set_tracks(ModelRc::new(VecModel::from(tracks)));
    });

    let back_window = window.as_weak();
    window.on_back_to_library(move || {
        if let Some(window) = back_window.upgrade() {
            window.set_selected_playlist_title("".into());
            window.set_tracks(ModelRc::new(VecModel::from(Vec::<TrackInfo>::new())));
        }
    });

    window.run()?;
    Ok(())
}
