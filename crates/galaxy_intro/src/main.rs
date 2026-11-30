#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::{self, Write};
use std::sync::Mutex;
use tauri::{Manager, RunEvent, WebviewWindow};

const CLOSED_BY_USER: i32 = 2;

enum ParentPipe {
    Standalone,
    AwaitingReady,
    Ready,
}

fn write_parent_line(line: &[u8]) -> Result<(), String> {
    let mut output = io::stdout().lock();
    output
        .write_all(line)
        .and_then(|()| output.flush())
        .map_err(|e| e.to_string())
}

fn present_window(window: &WebviewWindow) -> tauri::Result<()> {
    // Prefer the display the user is working on. Some compositors choose the
    // display themselves and don't expose a global pointer position.
    let monitor = window
        .cursor_position()
        .ok()
        .and_then(|pos| window.monitor_from_point(pos.x, pos.y).ok().flatten());
    if let Some(monitor) = monitor {
        window.set_size(*monitor.size())?;
        window.set_position(*monitor.position())?;
    }
    window.show()?;
    // On macOS simple fullscreen covers this display without switching Spaces.
    // Tauri uses the platform fullscreen operation on Windows and Linux.
    window.set_simple_fullscreen(true)?;
    window.set_focus()
}

#[tauri::command]
fn intro_ready(
    window: WebviewWindow,
    pipe: tauri::State<'_, Mutex<ParentPipe>>,
) -> Result<(), String> {
    if window.label() != "intro" {
        return Err("Unknown intro window".into());
    }
    let mut pipe = pipe.lock().map_err(|e| e.to_string())?;
    if matches!(*pipe, ParentPipe::AwaitingReady) {
        write_parent_line(b"READY\n")?;
        *pipe = ParentPipe::Ready;
    }
    Ok(())
}

#[tauri::command]
fn set_intro_music(
    window: WebviewWindow,
    pipe: tauri::State<'_, Mutex<ParentPipe>>,
    enabled: bool,
) -> Result<(), String> {
    if window.label() != "intro"
        || !matches!(*pipe.lock().map_err(|e| e.to_string())?, ParentPipe::Ready)
    {
        return Err("Galaxy is unavailable to play tutorial music".into());
    }
    write_parent_line(if enabled {
        b"MUSIC ON\n"
    } else {
        b"MUSIC OFF\n"
    })
}

#[tauri::command]
fn finish_intro(app: tauri::AppHandle) {
    app.exit(0);
}

fn main() -> tauri::Result<()> {
    let parent_pipe = std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--galaxy-parent-pipe");
    let app = tauri::Builder::default()
        .manage(Mutex::new(if parent_pipe {
            ParentPipe::AwaitingReady
        } else {
            ParentPipe::Standalone
        }))
        .invoke_handler(tauri::generate_handler![
            intro_ready,
            set_intro_music,
            finish_intro
        ])
        .setup(move |app| {
            let window = app
                .get_webview_window("intro")
                .ok_or("Missing intro window")?;
            present_window(&window)?;
            if parent_pipe {
                // The launcher holds stdin open until this window exits. A crashed
                // or closed launcher must not leave a fullscreen helper behind.
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
                    handle.exit(CLOSED_BY_USER);
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())?;
    app.run(|handle, event| {
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            // Closing the window is distinct from the Next button's explicit exit(0).
            api.prevent_exit();
            handle.exit(CLOSED_BY_USER);
        }
    });
    Ok(())
}
