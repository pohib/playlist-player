use std::fs::File;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=SLINT_EMIT_DEBUG_INFO");
    slint_build::compile("ui/main.slint").expect("failed to compile the native Slint interface");
    println!("cargo:rerun-if-changed=assets/app-icon.png");

    #[cfg(target_os = "windows")]
    {
        let source = image::open("assets/app-icon.png")
            .expect("failed to load the Electron application icon")
            .resize_exact(256, 256, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let icon_image = ico::IconImage::from_rgba_data(256, 256, source.into_raw());
        let mut icon_dir = ico::IconDir::new(ico::ResourceType::Icon);
        icon_dir.add_entry(
            ico::IconDirEntry::encode(&icon_image)
                .expect("failed to encode Windows application icon"),
        );

        let icon_path = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is not set"))
            .join("playlist-player.ico");
        let mut icon_file = File::create(&icon_path).expect("failed to create Windows icon file");
        icon_dir
            .write(&mut icon_file)
            .expect("failed to write Windows icon file");

        winres::WindowsResource::new()
            .set_icon(icon_path.to_str().expect("icon path is not valid UTF-8"))
            .compile()
            .expect("failed to embed Windows application icon");
    }
}
