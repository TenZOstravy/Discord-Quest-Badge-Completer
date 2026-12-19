#![windows_subsystem = "windows"] 

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, SIZE, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExA, DefWindowProcA, DispatchMessageA, FindWindowA, GetMessageA, GetWindowLongPtrA,
    KillTimer, PostQuitMessage, RegisterClassA, SetForegroundWindow, SetTimer, SetWindowLongPtrA,
    SetWindowTextA, ShowWindow, TranslateMessage, CW_USEDEFAULT, GWL_EXSTYLE, MSG, SW_HIDE,
    SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WINDOW_EX_STYLE, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_TIMER, WNDCLASSA, WS_CHILD, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetStockObject, GetTextExtentPoint32A, ReleaseDC, SetBkMode, HDC, NULL_BRUSH,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleA;
use windows::core::{PCSTR};
use std::ffi::CString;
use std::env;
use std::path::PathBuf;
use std::process::Command;

mod tray;
use tray::create_tray_icon;

const WIDTH: i32 = 400;
const HEIGHT: i32 = 400;
const ETA_TIMER_ID: usize = 1;

static mut ETA_LABEL: Option<HWND> = None;
static mut REMAINING_MS: u64 = 0;

#[derive(Debug)]
struct Config {
    title: String,
    start_minimized: bool,
    opened: Option<u64>,
    total: Option<u64>,
    remaining_ms: Option<u64>,
    wait_ms: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            title: "Discord Quest Badge Completer".to_string(),
            start_minimized: false,
            opened: None,
            total: None,
            remaining_ms: None,
            wait_ms: None,
        }
    }
}

fn parse_args() -> Config {
    let args: Vec<String> = env::args().collect();
    let mut config = Config::default();
    
    let mut i = 1; // Skip program name
    while i < args.len() {
        match args[i].as_str() {
            "--title" => {
                if i + 1 < args.len() {
                    config.title = args[i + 1].clone();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "--tray" => {
                config.start_minimized = true;
                i += 1;
            }
            "--opened" => {
                if i + 1 < args.len() {
                    config.opened = args[i + 1].parse().ok();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "--total" => {
                if i + 1 < args.len() {
                    config.total = args[i + 1].parse().ok();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "--remaining-ms" => {
                if i + 1 < args.len() {
                    config.remaining_ms = args[i + 1].parse().ok();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "--wait-ms" => {
                if i + 1 < args.len() {
                    config.wait_ms = args[i + 1].parse().ok();
                    i += 2;
                } else {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    
    config
}

fn format_duration(ms: u64) -> String {
    let total_secs = (ms + 999) / 1000;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;

    if hours > 0 {
        format!("{}h {}m {}s", hours, minutes, seconds)
    } else if minutes > 0 {
        format!("{}m {}s", minutes, seconds)
    } else {
        format!("{}s", seconds)
    }
}

fn format_wait(ms: u64) -> String {
    if ms % 1000 == 0 {
        format!("{}s", ms / 1000)
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

fn calculate_text_width(hwnd: HWND, text: &str) -> i32 {
    unsafe {
        let hdc = GetDC(Some(hwnd));
        if hdc.is_invalid() {
            return 200; // fallback width
        }
        
        let text_bytes = text.as_bytes();
        let mut size = SIZE::default();
        
        let result = GetTextExtentPoint32A(
            hdc,
            text_bytes,
            &mut size
        );
        
        let _ = ReleaseDC(Some(hwnd), hdc);
        
        if result.as_bool() {
            size.cx + 20 // Add 20px padding
        } else {
            200 // fallback width
        }
    }
}


fn create_label(parent_hwnd: HWND, text: &str, instance: HINSTANCE, x: i32, y:i32, w:Option<i32>, h:i32) -> Option<HWND> {
    unsafe {
        let class_name = CString::new("STATIC").ok()?;
        let window_text = CString::new(text).ok()?;
         // Calculate width dynamically if not provided
        let width = w.unwrap_or_else(|| calculate_text_width(parent_hwnd, text));
        let label_hwnd: Result<HWND, windows::core::Error> = CreateWindowExA(
            WS_EX_TRANSPARENT, // Transparent background
            PCSTR(class_name.as_ptr() as *const u8), // Class name
            PCSTR(window_text.as_ptr() as *const u8), // Window text
            WS_CHILD | WS_VISIBLE, // Basic window style
            x,  // x position
            y,  // y position
            width, // width
            h,  // height
            Some(parent_hwnd), // Parent window
            None, // Menu
            Some(instance), // Instance handle
            None, // Additional application data
        );
        
        match label_hwnd {
            Ok(hwnd) if !hwnd.0.is_null() => Some(hwnd),
            _ => None,
        }
    }
}

/// Finds the main Discord Quest Badge Completer executable.
///
/// Generated dummy games live in `<app dir>/games/<app_id>/<path>/<game>.exe`.
/// Walking up to the `games` folder gives us the folder with the real app exe.
fn find_main_app_exe() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;

    for ancestor in exe.ancestors().skip(1) {
        if ancestor.file_name().and_then(|name| name.to_str()) == Some("games") {
            if let Some(app_dir) = ancestor.parent() {
                for name in ["discord-quest-badge-completer.exe", "Discord Quest Badge Completer.exe"] {
                    let candidate = app_dir.join(name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    // Fallback: look in a few parent folders as well.
    for ancestor in exe.ancestors().skip(1).take(8) {
        let candidate = ancestor.join("discord-quest-badge-completer.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

/// Focuses the running main app window, or starts the real app if it is not running.
fn ensure_main_app_window() {
    unsafe {
        if let Ok(title) = CString::new("Discord Quest Badge Completer") {
            if let Ok(hwnd) = FindWindowA(None, PCSTR(title.as_ptr() as *const u8)) {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                    return;
                }
            }
        }
    }

    if let Some(main_exe) = find_main_app_exe() {
        if let Err(e) = Command::new(&main_exe).spawn() {
            eprintln!("Failed to launch Discord Quest Badge Completer: {}", e);
        }
    }
}

// Window procedure for handling messages
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            // Make static controls (labels) have transparent backgrounds
            let hdc = HDC(wparam.0 as *mut _);
            SetBkMode(hdc, TRANSPARENT);
            LRESULT(GetStockObject(NULL_BRUSH).0 as isize)
        }
        WM_TIMER => {
            if wparam.0 == ETA_TIMER_ID {
                REMAINING_MS = REMAINING_MS.saturating_sub(1000);
                if let Some(label) = ETA_LABEL {
                    let text = format!("Estimated time remaining: {}", format_duration(REMAINING_MS));
                    if let Ok(window_text) = CString::new(text) {
                        let _ = SetWindowTextA(label, PCSTR(window_text.as_ptr() as *const u8));
                    }
                }
                if REMAINING_MS == 0 {
                    let _ = KillTimer(Some(hwnd), ETA_TIMER_ID);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcA(hwnd, msg, wparam, lparam),
    }
}

fn create_native_window(title: &str) -> Result<(HWND, HINSTANCE), Box<dyn std::error::Error>> {
    unsafe {
        let instance = GetModuleHandleA(None)?;
        let class_name = CString::new("DiscordQuestCompleter")?;
        let window_title = CString::new(title)?;

        // Create a white background brush
        let brush = windows::Win32::Graphics::Gdi::CreateSolidBrush(
            COLORREF(0x00FFFFFF) // White
        );

        let wc = WNDCLASSA {
            lpfnWndProc: Some(window_proc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: PCSTR(class_name.as_ptr() as *const u8),
            hbrBackground: brush, // Set background brush
            ..Default::default()
        };

        RegisterClassA(&wc);

        let hwnd = CreateWindowExA(
            WINDOW_EX_STYLE(0),
            PCSTR(class_name.as_ptr() as *const u8),
            PCSTR(window_title.as_ptr() as *const u8),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ); 
        match hwnd {
            Ok(hwnd) if !hwnd.0.is_null() => Ok((hwnd, HINSTANCE(instance.0))),
            _ => Err("Failed to create window".into()),
        }
    }
}

fn main() {
    let config = parse_args();

    // Open (or bring to front) the real Discord Quest Badge Completer UI.
    ensure_main_app_window();
    
    let tray_menu = tray_icon::menu::Menu::new();
    let quit_i = tray_icon::menu::MenuItem::new("Quit", true, None);
    let show_i = tray_icon::menu::MenuItem::new("Show", true, None);
    let hide_i = tray_icon::menu::MenuItem::new("Hide", true, None);

    let _tray_menu = tray_menu.append_items(&[
        &show_i,
        &hide_i,
        &tray_icon::menu::PredefinedMenuItem::separator(),
        &quit_i
    ]);

    let _tray = create_tray_icon(tray_menu, &config.title);
 

    // Create native Windows window
    let (hwnd, instance) = match create_native_window(&config.title) {
        Ok(result) => result,
        Err(e) => {
            eprintln!("Failed to create window: {}", e);
            return;
        }
    };
    
    // App title and game title at the top
    let _app_label_hwnd = create_label(hwnd, "Discord Quest Badge Completer", instance, 10, 14, Some(WIDTH - 20), 22);
    let _title_label_hwnd = create_label(hwnd, &config.title, instance, 10, 44, Some(WIDTH - 20), 22);

    let mut eta_label_hwnd: Option<HWND> = None;

    if let (Some(opened), Some(total)) = (config.opened, config.total) {
        let progress_text = format!("Opened games: {} / {}", opened.min(total), total);
        let _progress_label_hwnd = create_label(hwnd, &progress_text, instance, 10, 104, Some(WIDTH - 20), 24);

        let remaining_ms = config.remaining_ms.unwrap_or(0);
        let eta_text = format!("Estimated time remaining: {}", format_duration(remaining_ms));
        eta_label_hwnd = create_label(hwnd, &eta_text, instance, 10, 138, Some(WIDTH - 20), 24);

        if let Some(wait_ms) = config.wait_ms {
            let wait_text = format!("Wait per game: {}", format_wait(wait_ms));
            let _wait_label_hwnd = create_label(hwnd, &wait_text, instance, 10, 172, Some(WIDTH - 20), 22);
        }
    } else {
        let _app_label_hwnd = create_label(hwnd, "This program is part of the Discord Quest Badge Completer", instance, 10, 80, Some(WIDTH - 20), 20);
    }
    
    // Store control references in static variables
    unsafe {
        ETA_LABEL = eta_label_hwnd;
        REMAINING_MS = config.remaining_ms.unwrap_or(0);
        if eta_label_hwnd.is_some() && REMAINING_MS > 0 {
            SetTimer(Some(hwnd), ETA_TIMER_ID, 1000, None);
        }
    }
    
    unsafe { 
        if config.start_minimized {
            // Only modify window styles when starting minimized
            let ex_style = GetWindowLongPtrA(hwnd, GWL_EXSTYLE);
            let new_ex_style = (ex_style & !WS_EX_APPWINDOW.0 as isize) |
                WS_EX_TOOLWINDOW.0 as isize | // Make the window a tool window (so it doesn't show in the taskbar)
                WS_EX_TRANSPARENT.0 as isize | // Make the window transparent
                WS_EX_LAYERED.0 as isize; // WS_EX_LAYERED make the window layered (for transparency)
            
            SetWindowLongPtrA(hwnd, GWL_EXSTYLE, new_ex_style);
            let _ = ShowWindow(hwnd, SW_HIDE);
        } else {
            // For normal window, just show it without modifying styles
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        
        // Windows message loop
        let mut msg = MSG::default();
        loop {
            // Handle tray event
            if let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                if event.id == quit_i.id() {
                    PostQuitMessage(0);
                }

                if event.id == show_i.id() {
                    // Always restore window styles for normal display when showing from tray
                    let ex_style = GetWindowLongPtrA(hwnd, GWL_EXSTYLE);
                    let new_ex_style = (ex_style & !(WS_EX_TOOLWINDOW.0 as isize | WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize)) |
                        WS_EX_APPWINDOW.0 as isize; // Restore WS_EX_APPWINDOW to show in taskbar
                    
                    SetWindowLongPtrA(hwnd, GWL_EXSTYLE, new_ex_style);
                    let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
                }

                if event.id == hide_i.id() {
                    // Hide window to tray (similar to --tray startup behavior)
                    let ex_style = GetWindowLongPtrA(hwnd, GWL_EXSTYLE);
                    let new_ex_style = (ex_style & !WS_EX_APPWINDOW.0 as isize) |
                        WS_EX_TOOLWINDOW.0 as isize | // Make the window a tool window (so it doesn't show in the taskbar)
                        WS_EX_TRANSPARENT.0 as isize | // Make the window transparent
                        WS_EX_LAYERED.0 as isize; // WS_EX_LAYERED make the window layered (for transparency)
                    
                    SetWindowLongPtrA(hwnd, GWL_EXSTYLE, new_ex_style);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }

            let ret = GetMessageA(&mut msg, None, 0, 0);
            if ret.0 == 0 || ret.0 == -1 {
                break;
            }
            
            let _ = TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
}
