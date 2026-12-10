use playlist_player_native::{AppWindow, PlaylistInfo};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::path::Path;

fn image_from_env(name: &str) -> slint::Image {
    std::env::var(name)
        .ok()
        .map(|path| slint::Image::load_from_path(Path::new(&path)).unwrap_or_default())
        .unwrap_or_default()
}

fn main() -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;
    let covers = [
        image_from_env("PLAYLIST_PLAYER_VISUAL_COVER_0"),
        image_from_env("PLAYLIST_PLAYER_VISUAL_COVER_1"),
        image_from_env("PLAYLIST_PLAYER_VISUAL_COVER_2"),
        image_from_env("PLAYLIST_PLAYER_VISUAL_COVER_3"),
    ];
    let playlists = [
        ("khuniya", "ХУИНЯ", "403 трека · VK", true, false),
        ("for-og", "Для OG", "69 треков · VK", false, false),
        ("separate-tracks", "Отдельные треки", "1 трек", false, false),
        ("favorites", "Мне нравится", "1 трек · Яндекс", false, true),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (id, title, track_count, is_pinned, is_favorites))| PlaylistInfo {
            id: id.into(),
            title: title.into(),
            track_count: track_count.into(),
            is_pinned,
            is_favorites,
            cover: covers[index].clone(),
            cover2: slint::Image::default(),
            cover3: slint::Image::default(),
            cover4: slint::Image::default(),
        },
    )
    .collect::<Vec<_>>();

    let settings = std::env::args().any(|arg| arg == "--settings");
    app.set_playlists(ModelRc::new(VecModel::from(playlists)));
    app.set_theme_choice(if settings { 1 } else { 0 });
    app.set_selected_track_title("Bro".into());
    app.set_selected_track_artist("LILDRUGHILL".into());
    app.set_selected_track_cover(image_from_env("PLAYLIST_PLAYER_VISUAL_TRACK_COVER"));
    app.set_settings_open(settings);
    app.window()
        .set_size(slint::LogicalSize::new(1360.0, 900.0));
    app.run()
}
