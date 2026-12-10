slint::include_modules!();

mod storage;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "playlist_player_native=info".into()),
        )
        .init();

    let data_dir = storage::data_directory()?;
    std::fs::create_dir_all(&data_dir)?;
    tracing::info!(path = %data_dir.display(), "user data directory ready");

    let window = AppWindow::new()?;
    window.run()?;
    Ok(())
}
