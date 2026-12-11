use i_slint_backend_testing::ElementHandle;
use playlist_player_native::AppWindow;
use slint::{platform::PointerEventButton, ComponentHandle};
use std::{cell::Cell, rc::Rc};

#[test]
fn settings_controls_receive_real_pointer_clicks() {
    i_slint_backend_testing::init_no_event_loop();

    let app = AppWindow::new().expect("create AppWindow");
    let preference_events = Rc::new(Cell::new(0));
    let event_counter = Rc::clone(&preference_events);
    app.on_preferences_changed(move || event_counter.set(event_counter.get() + 1));

    let settings_button =
        ElementHandle::find_by_element_id(&app, "AppWindow::settings_open_button")
            .next()
            .expect("settings toolbar button is present");
    let settings_button_size = settings_button.size();
    assert_eq!(settings_button_size.width, 36.0);
    assert_eq!(settings_button_size.height, 36.0);
    settings_button.mock_single_click(PointerEventButton::Left);
    assert!(
        app.get_settings_open(),
        "toolbar settings button must open settings"
    );
    app.set_theme_choice(4);

    let default_theme = ElementHandle::find_by_element_id(&app, "AppWindow::theme_default_touch")
        .next()
        .expect("default theme swatch is present");
    default_theme.mock_single_click(PointerEventButton::Left);
    assert_eq!(
        app.get_theme_choice(),
        0,
        "theme swatch must react to pointer input"
    );
    assert_eq!(
        preference_events.get(),
        1,
        "theme changes must emit a persistence event"
    );

    let cover_toggle = ElementHandle::find_by_element_id(&app, "AppWindow::cover_animation_toggle")
        .next()
        .expect("cover animation toggle is present");
    let before = app.get_cover_animation();
    cover_toggle.mock_single_click(PointerEventButton::Left);
    assert_ne!(
        app.get_cover_animation(),
        before,
        "settings toggle must react to pointer input"
    );
    assert_eq!(
        preference_events.get(),
        2,
        "toggle changes must emit a persistence event"
    );

    let done = ElementHandle::find_by_element_id(&app, "AppWindow::settings_done")
        .next()
        .expect("settings Done button is present");
    let done_size = done.size();
    assert_eq!(done_size.width, 104.0);
    assert_eq!(done_size.height, 38.0);
    let panel = ElementHandle::find_by_element_id(&app, "AppWindow::settings_panel")
        .next()
        .expect("settings panel is present");
    let panel_position = panel.absolute_position();
    let panel_size = panel.size();
    let done_position = done.absolute_position();
    let done_right = done_position.x + done_size.width;
    let panel_right = panel_position.x + panel_size.width;
    assert!(
        done_position.x > panel_position.x + panel_size.width / 2.0,
        "Done must stay in the right half of the settings header"
    );
    assert!(
        done_right <= panel_right - 12.0,
        "Done must stay inside the settings panel with right padding"
    );
    done.mock_single_click(PointerEventButton::Left);
    assert!(!app.get_settings_open(), "Done must close settings");
}

#[test]
fn full_player_sleep_timer_control_emits_cycle_callback() {
    i_slint_backend_testing::init_no_event_loop();

    let app = AppWindow::new().expect("create AppWindow");
    app.set_full_player_open(true);
    let weak = app.as_weak();
    app.on_cycle_sleep_timer(move || {
        let app = weak.upgrade().expect("AppWindow remains alive");
        let next = (app.get_sleep_timer_mode() + 1) % 5;
        app.set_sleep_timer_mode(next);
    });

    let timer = ElementHandle::find_by_element_id(&app, "AppWindow::full_player_sleep_timer")
        .next()
        .expect("sleep timer button is present");
    for expected in 1..=4 {
        timer.mock_single_click(PointerEventButton::Left);
        assert_eq!(app.get_sleep_timer_mode(), expected);
    }
    timer.mock_single_click(PointerEventButton::Left);
    assert_eq!(app.get_sleep_timer_mode(), 0);
}

#[test]
fn playback_queue_panel_opens_and_clear_action_is_wired() {
    i_slint_backend_testing::init_no_event_loop();

    let app = AppWindow::new().expect("create AppWindow");
    app.set_selected_playlist_id("test-playlist".into());
    app.set_selected_playlist_title("Тестовый плейлист".into());
    let queue_button = ElementHandle::find_by_element_id(&app, "AppWindow::queue_open_button")
        .next()
        .expect("playlist queue button is present");
    queue_button.mock_single_click(PointerEventButton::Left);
    assert!(
        app.get_queue_open(),
        "queue button must open the queue panel"
    );

    let clear_events = Rc::new(Cell::new(0));
    let events = Rc::clone(&clear_events);
    app.on_queue_clear(move || events.set(events.get() + 1));
    let clear_button = ElementHandle::find_by_element_id(&app, "AppWindow::queue_clear_button")
        .next()
        .expect("queue clear button is present");
    clear_button.mock_single_click(PointerEventButton::Left);
    assert_eq!(
        clear_events.get(),
        1,
        "clear action must reach the playback controller"
    );
}
