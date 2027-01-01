use tauri::{App, Emitter, Manager, WebviewWindow, WindowEvent, LogicalSize, PhysicalPosition, PhysicalSize,
    menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
use std::sync::Mutex;
use ::windows::core::Interface;
use webview2_com::{ProcessFailedEventHandler, Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Settings3, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
}};
use std::time::{Duration, Instant};

struct Bounds {
    size: PhysicalSize<u32>,
    pos: PhysicalPosition<i32>,
    maximized: bool,
    minimized: bool,
    hidden: bool,
}

#[derive(Default)]
struct Overlay(Mutex<Option<Bounds>>);

#[derive(Default)]
struct Compact(Mutex<Option<Bounds>>);

fn recover(window: &WebviewWindow) -> tauri::Result<()> {
    let previous = window.state::<Overlay>().0.lock().unwrap().take();
    if let Some(old) = previous { restore(window, old)?; }
    window.set_always_on_top(false)?;
    expand(window)?;
    window.reload()
}

fn show(window: &WebviewWindow) -> tauri::Result<()> {
    // A deliberate tray click takes precedence over an automatic draft restore.
    if let Some(mut old) = window.state::<Overlay>().0.lock().unwrap().take() {
        old.hidden = false;
        old.minimized = false;
        restore(window, old)?;
    }
    if !collector_mode() { expand(window)?; }
    window.emit("desktop-open-main", ())?;
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

fn bounds(window: &WebviewWindow) -> tauri::Result<Bounds> {
    let minimized = window.is_minimized()?;
    let hidden = !window.is_visible()?;
    if minimized { window.unminimize()?; }
    let maximized = window.is_maximized()?;
    if maximized { window.unmaximize()?; }
    Ok(Bounds { size: window.inner_size()?, pos: window.outer_position()?, maximized, minimized, hidden })
}

fn restore(window: &WebviewWindow, old: Bounds) -> tauri::Result<()> {
    window.set_always_on_top(false)?;
    if old.hidden { window.hide()?; }
    if window.is_resizable()? {
        window.set_min_size(Some(LogicalSize::new(640., 520.)))?;
    }
    window.set_size(old.size)?;
    window.set_position(old.pos)?;
    if old.maximized { window.maximize()?; }
    if old.minimized { window.minimize()?; }
    Ok(())
}

fn expand(window: &WebviewWindow) -> tauri::Result<()> {
    if let Some(old) = window.state::<Compact>().0.lock().unwrap().take() {
        window.set_resizable(true)?;
        restore(window, old)?;
    }
    Ok(())
}

fn compact(window: &WebviewWindow, login: bool) -> tauri::Result<()> {
    let height = if login { 396. } else { 116. };
    window.set_min_size(Some(LogicalSize::new(352., 114.)))?;
    window.set_size(LogicalSize::new(376., height))?;
    window.set_resizable(false)?;
    Ok(())
}

fn draft_frame(origin: PhysicalPosition<i32>, screen: PhysicalSize<u32>, scale: f64)
    -> (PhysicalPosition<i32>, PhysicalSize<u32>)
{
    let width = (1060. * scale).round().min(screen.width as f64 - 32. * scale) as u32;
    let height = (460. * scale).round().min(screen.height as f64 - 60. * scale) as u32;
    let pos = PhysicalPosition::new(
        origin.x + ((screen.width - width) / 2) as i32,
        origin.y + ((screen.height - height) / 2) as i32,
    );
    (pos, PhysicalSize::new(width, height))
}

fn show_draft(window: &WebviewWindow) -> tauri::Result<()> {
    let screen = window.cursor_position().ok()
        .and_then(|point| window.monitor_from_point(point.x, point.y).ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    if window.is_resizable()? {
        window.set_min_size(Some(LogicalSize::new(640., 380.)))?;
    }
    if let Some(monitor) = screen {
        let (position, size) = draft_frame(*monitor.position(), *monitor.size(), monitor.scale_factor());
        // Move onto the chosen display first so Windows applies its DPI before sizing.
        window.set_position(position)?;
        window.set_size(size)?;
        window.set_position(position)?;
    } else {
        window.set_size(LogicalSize::new(1060., 460.))?;
        window.center()?;
    }
    window.set_always_on_top(true)?;
    window.show()
}

pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(Overlay::default());
    app.manage(Compact::default());
    let config = &app.config().app.windows[0];
    let data = crate::storage::prepare(app, collector_mode())?;
    let mut builder = tauri::WebviewWindowBuilder::from_config(app, config)?
        .data_directory(data)
        .transparent(true)
        .visible(false)
        .min_inner_size(640., 520.);
    if collector_mode() {
        builder = builder.title("HexOffField 网页采集器").inner_size(376., 160.)
            .min_inner_size(352., 114.).resizable(false);
    }
    let main = builder.build()?;
    let host = app.handle().clone();
    main.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let mut last_reload: Option<Instant> = None;
            let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = Default::default();
                args.ProcessFailedKind(&mut kind)?;
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    && last_reload.is_none_or(|at| at.elapsed() >= Duration::from_secs(60)) {
                    last_reload = Some(Instant::now());
                    if let Some(window) = host.get_webview_window("main") {
                        let _ = recover(&window);
                    }
                }
                Ok(())
            }));
            let mut token = 0;
            let _ = core.add_ProcessFailed(&handler, &mut token);
        }
        if let Ok(settings) = webview.controller().CoreWebView2().and_then(|v| v.Settings()) {
            let _ = settings.SetAreDefaultContextMenusEnabled(false);
            if let Ok(keyboard) = settings.cast::<ICoreWebView2Settings3>() {
                let _ = keyboard.SetAreBrowserAcceleratorKeysEnabled(false);
            }
        }
    })?;
    main.center()?;
    main.show()?;
    let label = if collector_mode() { "打开网页采集器" } else { "打开 HexOffField" };
    let open = MenuItem::with_id(app, "open", label, true, None::<&str>)?;
    let reload = MenuItem::with_id(app, "reload", "重新载入界面", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "退出并停止采集", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &reload, &exit])?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().ok_or("no app icon")?.clone())
        .tooltip(if collector_mode() { "HexOffField 网页采集器" } else { "HexOffField" })
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => if let Some(window) = app.get_webview_window("main") { let _ = show(&window); },
            "reload" => if let Some(window) = app.get_webview_window("main") {
                let _ = recover(&window);
                let _ = show(&window);
            },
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
    cfg!(feature = "collector-only")
}

#[tauri::command]
pub fn window_action(window: WebviewWindow, action: String) -> tauri::Result<()> {
    let state = window.state::<Overlay>();
    let mut overlay = state.0.lock().unwrap();
    match action.as_str() {
        "hide" => {
            if let Some(mut previous) = overlay.take() {
                previous.hidden = true;
                restore(&window, previous)?;
            } else {
                window.hide()?;
            }
        }
        "minimize" => window.minimize()?,
        "close" => window.close()?,
        "mini" if !collector_mode() && overlay.is_none() => {
            let compact_state = window.state::<Compact>();
            let mut old = compact_state.0.lock().unwrap();
            if old.is_none() {
                *old = Some(bounds(&window)?);
                compact(&window, false)?;
                window.center()?;
            }
        }
        "full" if !collector_mode() => expand(&window)?,
        "login" | "status" if collector_mode() && overlay.is_none() => {
            compact(&window, action == "login")?;
            if action == "login" { window.center()?; }
        }
        "draft" if overlay.is_none() => {
            let previous = bounds(&window)?;
            if let Err(error) = show_draft(&window) {
                let _ = restore(&window, previous);
                return Err(error);
            }
            *overlay = Some(previous);
        }
        "restore" => if let Some(previous) = overlay.take() {
            restore(&window, previous)?;
        },
        _ => (),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_centers_on_scaled_and_offset_displays() {
        for (x, y, width, height, scale) in [
            (0, 0, 1920, 1080, 1.0),
            (-2560, -270, 2560, 1440, 1.5),
            (1920, 0, 1366, 768, 1.25),
            (0, 0, 1280, 720, 1.5),
        ] {
            let (pos, size) = draft_frame(PhysicalPosition::new(x, y), PhysicalSize::new(width, height), scale);
            assert!((2 * (pos.x - x) + size.width as i32 - width as i32).abs() <= 1);
            assert!((2 * (pos.y - y) + size.height as i32 - height as i32).abs() <= 1);
            assert!(size.width < width && size.height < height);
            assert!(size.height as f64 <= 460. * scale);
        }
    }
}
