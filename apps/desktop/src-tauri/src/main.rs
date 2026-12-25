#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use mcdev_core::{ipc, service::Request};
use serde_json::{Value, json};
use std::{fs::File, time::Duration};
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_dialog::DialogExt;

fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[tauri::command]
async fn rpc(op: String, args: Value) -> Result<Value, String> {
    if !matches!(
        op.as_str(),
        "snapshot"
            | "scan"
            | "add"
            | "forget"
            | "inspect"
            | "config"
            | "jdks"
            | "revision"
            | "launch"
            | "status"
            | "logs"
            | "history"
            | "stop"
            | "control"
            | "focus"
            | "verify.start"
            | "verify.submit"
            | "verify.cancel"
            | "verify.requeue"
            | "verify.get"
            | "verify.list"
            | "verify.create"
    ) {
        return Err("不支持的操作".into());
    }
    ipc::call(
        Request {
            op,
            args,
            desktop: true,
        },
        true,
    )
    .await
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("选择 Gradle 工程目录")
        .blocking_pick_folder()?
        .into_path()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
async fn pick_image(app: tauri::AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .set_title("选择本轮游戏截图")
        .add_filter("图片", &["png", "jpg", "jpeg"])
        .blocking_pick_file()?
        .into_path()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
fn pin(window: tauri::WebviewWindow, value: bool) -> Result<(), String> {
    window.set_always_on_top(value).map_err(|e| e.to_string())
}

fn main() {
    let home = ipc::home().expect("无法访问 MCDev 数据目录");
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("desktop.lock"))
        .expect("无法锁定桌面");
    let wake = home.join("desktop.show");
    if lock.try_lock().is_err() {
        let _ = File::create(wake);
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![rpc, pick_folder, pick_image, pin])
        .on_window_event(|win, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = win.hide();
            }
        })
        .setup(move |app| {
            let config = &app.config().app.windows[0];
            let builder = tauri::WebviewWindowBuilder::from_config(app, config)?;
            #[cfg(not(target_os = "macos"))]
            let builder = builder.data_directory(home.join("webview"));
            // Leave room for the taskbar on short or scaled displays.
            let mut builder = builder;
            if let Some(monitor) = app.primary_monitor()? {
                let available = monitor.work_area().size.height as f64 / monitor.scale_factor();
                if available < 762.0 {
                    builder = builder
                        .inner_size(388.0, (available - 20.0).max(480.0))
                        .center();
                }
            }
            builder.build()?;
            let open = MenuItem::with_id(app, "open", "打开 MCDev", true, None::<&str>)?;
            let quit = MenuItem::with_id(
                app,
                "quit",
                "退出小窗（保留运行中的任务）",
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("MCDev · 运行与验收")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "quit" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = tokio::time::timeout(
                                Duration::from_secs(2),
                                ipc::call(
                                    Request {
                                        op: "service.stop".into(),
                                        args: json!({}),
                                        desktop: true,
                                    },
                                    false,
                                ),
                            )
                            .await;
                            handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle())
                    }
                })
                .build(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(450));
                    if wake.is_file() && std::fs::remove_file(&wake).is_ok() {
                        show(&handle)
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("MCDev 启动失败");
    drop(lock);
}
