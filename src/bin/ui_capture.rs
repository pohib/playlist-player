use playlist_player_native::{AppWindow, PlaylistInfo};
use slint::{ComponentHandle, ModelRc, VecModel};

fn main() -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;
    let playlists = [
        ("favorites", "Мне нравится", "128 треков", true, true),
        ("daily", "На каждый день", "42 трека", false, false),
        ("electronic", "Electronic", "86 треков", true, false),
        ("soundtracks", "Саундтреки", "31 трек", false, false),
        ("work", "Для работы", "57 треков", false, false),
        ("archive", "Архив", "214 треков", false, false),
    ]
    .into_iter()
    .map(
        |(id, title, track_count, is_pinned, is_favorites)| PlaylistInfo {
            id: id.into(),
            title: title.into(),
            track_count: track_count.into(),
            is_pinned,
            is_favorites,
            cover: slint::Image::default(),
            cover2: slint::Image::default(),
            cover3: slint::Image::default(),
            cover4: slint::Image::default(),
        },
    )
    .collect::<Vec<_>>();

    app.set_playlists(ModelRc::new(VecModel::from(playlists)));
    app.set_settings_open(std::env::args().any(|arg| arg == "--settings"));
    app.run()
}
