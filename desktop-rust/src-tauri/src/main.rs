#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::{Color, DownloadEvent},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const NAME: &str = "The Ninth Coven";
const TRAY: &[u8] = include_bytes!("../icons/tray.png");

fn site_url() -> Option<Url> {
    let raw = std::env::var("SITE_URL")
        .ok()
        .or_else(|| option_env!("SITE_URL").map(String::from))?;
    let raw = raw.trim();
    let full = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    Url::parse(&full)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn dot(base: &Image<'_>) -> Image<'static> {
    let (w, h) = (base.width(), base.height());
    let mut px = base.rgba().to_vec();
    let r = w as f32 * 0.27;
    let (cx, cy) = (w as f32 - r, h as f32 - r);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[237, 66, 69, 255]);
            }
        }
    }
    Image::new_owned(px, w, h)
}

#[tauri::command]
fn badge(app: AppHandle, n: i64) {
    let n = n.clamp(0, 999);
    let base = Image::from_bytes(TRAY).ok();
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(not(windows))]
        let _ = w.set_badge_count((n > 0).then_some(n));
        #[cfg(windows)]
        let _ = w.set_overlay_icon(base.as_ref().filter(|_| n > 0).map(dot));
    }
    if let (Some(tray), Some(base)) = (app.tray_by_id("main"), base) {
        let tip = if n > 0 {
            format!("{NAME} ({n} unread)")
        } else {
            NAME.to_string()
        };
        let _ = tray.set_icon(Some(if n > 0 { dot(&base) } else { base }));
        let _ = tray.set_tooltip(Some(tip));
    }
}

#[tauri::command]
fn notify(app: AppHandle, title: String, body: String) {
    let _ = app.notification().builder().title(title).body(body).show();
}

#[tauri::command]
fn open(app: AppHandle, url: String) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}

fn bridge(site: Option<&Url>) -> String {
    let url = site.map(Url::as_str).unwrap_or("");
    let origin = site
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default();
    let platform = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    format!(
        "window.__SITE={url:?};window.__ORIGIN={origin:?};window.__PLATFORM={platform:?};\n{}",
        include_str!("bridge.js")
    )
}

#[cfg(target_os = "linux")]
fn allow_media(win: &tauri::WebviewWindow, origin: String) {
    use webkit2gtk::{
        glib::prelude::*, PermissionRequestExt, SettingsExt, UserMediaPermissionRequest, WebViewExt,
    };
    let _ = win.with_webview(move |pv| {
        let view = pv.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
            settings.set_enable_mediasource(true);
            settings.set_media_playback_requires_user_gesture(false);
            settings.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Always);
            settings.set_enable_smooth_scrolling(true);
        }
        view.connect_permission_request(move |view, req| {
            let from_site = !origin.is_empty()
                && view
                    .uri()
                    .map(|u| u.as_str().starts_with(origin.as_str()))
                    .unwrap_or(false);
            if from_site && req.is::<UserMediaPermissionRequest>() {
                req.allow();
                true
            } else {
                false
            }
        });
    });
}

fn main() {
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia").exists()
        && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![badge, notify, open])
        .setup(|app| {
            let site = site_url();
            if let Some(u) = &site {
                let cap = format!(
                    r#"{{"identifier":"site","windows":["main"],"local":false,"remote":{{"urls":["{}/*"]}},"permissions":["allow-badge","allow-notify","allow-open"]}}"#,
                    u.origin().ascii_serialization()
                );
                app.add_capability(cap.as_str())?;
            }

            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title(NAME)
                .inner_size(1200.0, 820.0)
                .min_inner_size(380.0, 480.0)
                .background_color(Color(10, 10, 18, 255))
                .initialization_script(&bridge(site.as_ref()))
                .disable_drag_drop_handler()
                .on_download(|webview, event| {
                    if let DownloadEvent::Requested { destination, .. } = event {
                        if let (Ok(dir), Some(name)) =
                            (webview.path().download_dir(), destination.file_name())
                        {
                            *destination = dir.join(name);
                        }
                    }
                    true
                });
            #[cfg(windows)]
            let win = win.additional_browser_args(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required",
            );
            #[allow(unused_variables)]
            let win = win.build()?;
            #[cfg(target_os = "linux")]
            allow_media(
                &win,
                site.as_ref()
                    .map(|u| u.origin().ascii_serialization())
                    .unwrap_or_default(),
            );

            let open_item = MenuItem::with_id(app, "open", format!("Open {NAME}"), true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &quit_item])?;
            TrayIconBuilder::with_id("main")
                .icon(Image::from_bytes(TRAY)?)
                .tooltip(NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show(_app);
            }
        });
}
