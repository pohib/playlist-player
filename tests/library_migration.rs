use serde_json::json;
use std::fs;

#[test]
fn legacy_import_is_byte_preserving_and_idempotent() {
    let root = tempfile::tempdir().unwrap();
    let legacy = root.path().join("legacy");
    let native = root.path().join("native");
    fs::create_dir_all(legacy.join("data")).unwrap();
    let source = r#"[{"id":"favorites","title":"Избранное","tracks":[{"id":"t1","title":"Song","artist":"Artist","duration":180,"extra":{"future":true}}],"extraPlaylist":42}]"#;
    fs::write(legacy.join("data/library.json"), source).unwrap();

    let imported = playlist_player_native::storage::import_library_from(&legacy, &native).unwrap();
    assert_eq!(imported[0]["extraPlaylist"], json!(42));
    assert_eq!(imported[0]["tracks"][0]["extra"]["future"], json!(true));
    assert_eq!(
        fs::read_to_string(native.join("library.json")).unwrap(),
        source
    );

    let second = playlist_player_native::storage::import_library_from(&legacy, &native).unwrap();
    assert_eq!(second, imported);
}
