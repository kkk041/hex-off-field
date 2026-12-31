use tauri::{App, Emitter, Manager, WebviewWindow, WindowEvent, LogicalSize, PhysicalPosition, PhysicalSize,
    menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
use std::sync::Mutex;

struct Bounds {
    size: PhysicalSize<u32>,
    pos: PhysicalPosition<i32>,
    maximized: bool,
    minimized: bool,
    hidden: bool,
}

#[derive(Default)]
struct Overlay(Mutex<Option<Bounds>>);

fn show(window: &WebviewWindow) -> tauri::Result<()> {
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Overlay::default());
    let main = app.get_webview_window("main").ok_or("no main window")?;
    let open = MenuItem::with_id(app, "open", "打开 HexOffField", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "退出并停止采集", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &exit])?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().ok_or("no app icon")?.clone())
        .tooltip("HexOffField")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => if let Some(window) = app.get_webview_window("main") { let _ = show(&window); },
            "exit" => app.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                if let Some(window) = tray.app_handle().get_webview_window("main") { let _ = show(&window); }
            }
        }).build(app)?;
    let window = main.clone();
    main.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = window.emit("desktop-close", ());
        }
    });
    Ok(())
}

#[tauri::command]
pub fn collector_mode() -> bool {
    std::env::args().any(|arg| arg == "--collector")
}

#[tauri::command]
pub fn window_action(window: WebviewWindow, action: String) -> tauri::Result<()> {
    let state = window.state::<Overlay>();
    let mut overlay = state.0.lock().unwrap();
    match action.as_str() {
        "hide" => window.hide()?,
        "mini" | "full" => {
            if window.is_maximized()? { window.unmaximize()?; }
            let mini = action == "mini";
            window.set_min_size(Some(LogicalSize::new(360., if mini { 180. } else { 560. })))?;
            window.set_size(if mini { LogicalSize::new(392., 210.) } else { LogicalSize::new(1220., 780.) })?;
            window.center()?;
        }
        "draft" if overlay.is_none() => {
            let minimized = window.is_minimized()?;
            let hidden = !window.is_visible()?;
            if minimized { window.unminimize()?; }
            let maximized = window.is_maximized()?;
            if maximized { window.unmaximize()?; }
            *overlay = Some(Bounds { size: window.inner_size()?, pos: window.outer_position()?, maximized, minimized, hidden });
            let mut size = LogicalSize::new(1060., 680.);
            if let Some(m) = window.current_monitor()? {
                let available = m.size().to_logical::<f64>(m.scale_factor());
                size.width = f64::min(size.width, available.width - 32.);
                size.height = f64::min(size.height, available.height - 90.);
            }
            window.set_size(size)?;
            window.center()?;
            window.set_always_on_top(true)?;
            window.show()?;
        }
        "restore" => if let Some(previous) = overlay.take() {
            window.set_always_on_top(false)?;
            if previous.hidden { window.hide()?; }
            window.set_size(previous.size)?;
            window.set_position(previous.pos)?;
            if previous.maximized { window.maximize()?; }
            if previous.minimized { window.minimize()?; }
        },
        _ => (),
    }
    Ok(())
}
