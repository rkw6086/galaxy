#![cfg_attr(windows, windows_subsystem = "windows")]

use std::time::Duration;

#[tauri::command]
fn finish_intro(app: tauri::AppHandle) {
    app.exit(0);
}

fn main() -> tauri::Result<()> {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![finish_intro])
        .setup(|app| {
            // A failed webview or renderer must always give the user back the setup window.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(20));
                handle.exit(0);
            });
            Ok(())
        })
        .run(tauri::generate_context!())
}
