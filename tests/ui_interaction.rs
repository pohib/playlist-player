use i_slint_backend_testing::ElementHandle;
use playlist_player_native::AppWindow;
use slint::platform::PointerEventButton;

#[test]
fn settings_controls_receive_real_pointer_clicks() {
    i_slint_backend_testing::init_integration_test_with_system_time();

    slint::spawn_local(async move {
        let app = AppWindow::new().expect("create AppWindow");
        app.set_settings_open(true);
        app.set_theme_choice(4);

        let default_theme = ElementHandle::find_by_element_id(
            &app,
            "AppWindow::theme_default_touch",
        )
        .next()
        .expect("default theme swatch is present");
        default_theme.single_click(PointerEventButton::Left).await;
        assert_eq!(app.get_theme_choice(), 0, "theme swatch must react to pointer input");

        let cover_toggle = ElementHandle::find_by_element_id(
            &app,
            "AppWindow::cover_animation_toggle",
        )
        .next()
        .expect("cover animation toggle is present");
        let before = app.get_cover_animation();
        cover_toggle.single_click(PointerEventButton::Left).await;
        assert_ne!(
            app.get_cover_animation(),
            before,
            "settings toggle must react to pointer input"
        );

        let done = ElementHandle::find_by_element_id(&app, "AppWindow::settings_done")
            .next()
            .expect("settings Done button is present");
        done.single_click(PointerEventButton::Left).await;
        assert!(!app.get_settings_open(), "Done must close settings");

        slint::quit_event_loop().expect("quit test event loop");
    })
    .expect("schedule UI interaction test");

    slint::run_event_loop().expect("run UI interaction test event loop");
}
