//! Ultra-lightweight native Win32 installer window for `saito-installer`.
//! Zero heavy GUI framework dependencies: pure `user32` / `gdi32` / `comctl32` + `rfd` folder picker.

#![cfg(windows)]

use crate::install::{self, Strings};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, FW_NORMAL, FW_SEMIBOLD, HFONT,
    OUT_DEFAULT_PRECIS, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{BST_CHECKED, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL,
    GWLP_USERDATA, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW,
    IDC_ARROW, LoadCursorW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SendMessageW, SetProcessDPIAware, SetWindowLongPtrW,
    SetWindowTextW, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const ID_PATH_EDIT: isize = 101;
const ID_BROWSE_BTN: isize = 102;
const ID_DATA_CHECK: isize = 103;
const ID_INSTALL_BTN: isize = 104;
const ID_CANCEL_BTN: isize = 105;

const WM_INSTALL_DONE: u32 = WM_APP + 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn message_box_error(title: &str, message: &str) {
    let t = wide(title);
    let m = wide(message);
    unsafe {
        MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

struct UiState {
    strings: Strings,
    edit_hwnd: HWND,
    browse_hwnd: HWND,
    check_hwnd: HWND,
    status_hwnd: HWND,
    install_hwnd: HWND,
    cancel_hwnd: HWND,
    font_regular: HFONT,
    font_bold: HFONT,
    installing: bool,
    last_error: Option<String>,
}

fn scale(px: i32, dpi: u32) -> i32 {
    (px as i64 * dpi as i64 / 96) as i32
}

fn get_edit_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

fn set_font(hwnd: HWND, font: HFONT) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
    }
}

pub fn run_gui() {
    unsafe {
        SetProcessDPIAware();
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let hinst: HINSTANCE = GetModuleHandleW(null());
        let class_name = wide("SaitoInstallerWindow");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let lang = install::system_lang();
        let s = install::strings(lang);
        let dpi = GetDpiForSystem().max(96);
        let win_w = scale(520, dpi);
        let win_h = scale(280, dpi);
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let x = ((screen_w - win_w) / 2).max(CW_USEDEFAULT);
        let y = ((screen_h - win_h) / 2).max(CW_USEDEFAULT);

        let state = Box::new(UiState {
            strings: s,
            edit_hwnd: null_mut(),
            browse_hwnd: null_mut(),
            check_hwnd: null_mut(),
            status_hwnd: null_mut(),
            install_hwnd: null_mut(),
            cancel_hwnd: null_mut(),
            font_regular: null_mut(),
            font_bold: null_mut(),
            installing: false,
            last_error: None,
        });
        let title_w = wide(state.strings.title);
        let state_ptr = Box::into_raw(state);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title_w.as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            state_ptr as *const _,
        );
        if hwnd.is_null() {
            let _ = Box::from_raw(state_ptr);
            return;
        }
        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => unsafe {
            let cs = &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let state_ptr = cs.lpCreateParams as *mut UiState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let state = &mut *state_ptr;

            let dpi = GetDpiForSystem().max(96);
            let font_name = wide("Segoe UI");
            state.font_regular = CreateFontW(
                -scale(14, dpi),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                font_name.as_ptr(),
            );
            state.font_bold = CreateFontW(
                -scale(17, dpi),
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                font_name.as_ptr(),
            );

            let hinst = cs.hInstance;
            let static_cls = wide("STATIC");
            let edit_cls = wide("EDIT");
            let btn_cls = wide("BUTTON");

            let pad = scale(20, dpi);
            let cw = scale(464, dpi);

            let heading_w = wide(state.strings.heading);
            let heading = CreateWindowExW(
                0,
                static_cls.as_ptr(),
                heading_w.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                pad,
                scale(16, dpi),
                cw,
                scale(26, dpi),
                hwnd,
                null_mut(),
                hinst,
                null(),
            );
            set_font(heading, state.font_bold);

            let label_w = wide(state.strings.path_label);
            let label = CreateWindowExW(
                0,
                static_cls.as_ptr(),
                label_w.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                pad,
                scale(50, dpi),
                cw,
                scale(20, dpi),
                hwnd,
                null_mut(),
                hinst,
                null(),
            );
            set_font(label, state.font_regular);

            let default_dir = install::default_install_dir();
            let default_w = wide(&default_dir.to_string_lossy());
            let browse_w_px = scale(90, dpi);
            let gap = scale(8, dpi);

            state.edit_hwnd = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                default_w.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                pad,
                scale(74, dpi),
                cw - browse_w_px - gap,
                scale(28, dpi),
                hwnd,
                ID_PATH_EDIT as _,
                hinst,
                null(),
            );
            set_font(state.edit_hwnd, state.font_regular);

            let browse_txt = wide(state.strings.browse);
            state.browse_hwnd = CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                browse_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                pad + cw - browse_w_px,
                scale(73, dpi),
                browse_w_px,
                scale(30, dpi),
                hwnd,
                ID_BROWSE_BTN as _,
                hinst,
                null(),
            );
            set_font(state.browse_hwnd, state.font_regular);

            let check_txt = wide(state.strings.store_data_local);
            state.check_hwnd = CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                check_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                pad,
                scale(114, dpi),
                cw,
                scale(36, dpi),
                hwnd,
                ID_DATA_CHECK as _,
                hinst,
                null(),
            );
            set_font(state.check_hwnd, state.font_regular);

            let has_old_data = install::has_existing_default_data(&install::default_data_dir());
            if !has_old_data {
                SendMessageW(state.check_hwnd, BM_SETCHECK, BST_CHECKED as WPARAM, 0);
            }

            let status_txt = if has_old_data { wide(state.strings.existing_data_hint) } else { wide("") };
            state.status_hwnd = CreateWindowExW(
                0,
                static_cls.as_ptr(),
                status_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                pad,
                scale(156, dpi),
                cw,
                scale(34, dpi),
                hwnd,
                null_mut(),
                hinst,
                null(),
            );
            set_font(state.status_hwnd, state.font_regular);

            let btn_w = scale(100, dpi);
            let btn_h = scale(32, dpi);
            let btn_y = scale(198, dpi);

            let install_txt = wide(state.strings.install_btn);
            state.install_hwnd = CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                install_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                pad + cw - btn_w * 2 - gap,
                btn_y,
                btn_w,
                btn_h,
                hwnd,
                ID_INSTALL_BTN as _,
                hinst,
                null(),
            );
            set_font(state.install_hwnd, state.font_regular);

            let cancel_txt = wide(state.strings.cancel_btn);
            state.cancel_hwnd = CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                cancel_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                pad + cw - btn_w,
                btn_y,
                btn_w,
                btn_h,
                hwnd,
                ID_CANCEL_BTN as _,
                hinst,
                null(),
            );
            set_font(state.cancel_hwnd, state.font_regular);

            0
        },
        WM_COMMAND => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if state_ptr.is_null() {
                return 0;
            }
            let state = &mut *state_ptr;
            let control_id = (wparam & 0xffff) as isize;
            match control_id {
                ID_BROWSE_BTN if !state.installing => {
                    if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                        let resolved = install::resolve_install_target(&picked);
                        let txt = wide(&resolved.to_string_lossy());
                        SetWindowTextW(state.edit_hwnd, txt.as_ptr());
                    }
                }
                ID_INSTALL_BTN if !state.installing => {
                    start_install(hwnd, state);
                }
                ID_CANCEL_BTN if !state.installing => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        },
        WM_INSTALL_DONE => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if state_ptr.is_null() {
                return 0;
            }
            let state = &mut *state_ptr;
            state.installing = false;
            if wparam == 0 {
                DestroyWindow(hwnd);
            } else {
                EnableWindow(state.edit_hwnd, 1);
                EnableWindow(state.browse_hwnd, 1);
                EnableWindow(state.check_hwnd, 1);
                EnableWindow(state.install_hwnd, 1);
                EnableWindow(state.cancel_hwnd, 1);
                let empty = wide("");
                SetWindowTextW(state.status_hwnd, empty.as_ptr());
                let detail = state.last_error.take().unwrap_or_default();
                let msg = format!("{}\n\n{detail}", state.strings.err_setup_failed);
                message_box_error(state.strings.err_title, &msg);
            }
            0
        },
        WM_CLOSE => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if !state_ptr.is_null() && (*state_ptr).installing {
                return 0;
            }
            DestroyWindow(hwnd);
            0
        },
        WM_DESTROY => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if !state_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(state_ptr);
                if !state.font_regular.is_null() {
                    DeleteObject(state.font_regular as _);
                }
                if !state.font_bold.is_null() {
                    DeleteObject(state.font_bold as _);
                }
            }
            PostQuitMessage(0);
            0
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn start_install(hwnd: HWND, state: &mut UiState) {
    let raw_path = get_edit_text(state.edit_hwnd);
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        message_box_error(state.strings.err_title, state.strings.err_invalid_path);
        return;
    }
    let install_dir = PathBuf::from(trimmed);
    if !install_dir.is_absolute() {
        message_box_error(state.strings.err_title, state.strings.err_invalid_path);
        return;
    }
    if let Err(err) = install::validate_install_dir(&install_dir) {
        let msg = format!("{} {err}", state.strings.err_not_writable);
        message_box_error(state.strings.err_title, &msg);
        return;
    }

    let store_local = unsafe { SendMessageW(state.check_hwnd, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize;
    state.installing = true;
    unsafe {
        EnableWindow(state.edit_hwnd, 0);
        EnableWindow(state.browse_hwnd, 0);
        EnableWindow(state.check_hwnd, 0);
        EnableWindow(state.install_hwnd, 0);
        EnableWindow(state.cancel_hwnd, 0);
        let status_txt = wide(state.strings.installing);
        SetWindowTextW(state.status_hwnd, status_txt.as_ptr());
    }

    let hwnd_raw = hwnd as usize;
    let state_raw = state as *mut UiState as usize;
    std::thread::spawn(move || {
        let default_data = install::default_data_dir();
        let mut wrote_pointer: Option<Option<String>> = None;
        if store_local {
            let local_data = install_dir.join("data");
            match install::write_data_dir_pointer(&default_data, &local_data) {
                Ok(prev) => wrote_pointer = Some(prev),
                Err(err) => {
                    unsafe {
                        (*(state_raw as *mut UiState)).last_error = Some(err.to_string());
                        PostMessageW(hwnd_raw as HWND, WM_INSTALL_DONE, 1, 0);
                    }
                    return;
                }
            }
        }
        match install::run_velopack_setup(Some(&install_dir), &[]) {
            Ok(()) => unsafe {
                PostMessageW(hwnd_raw as HWND, WM_INSTALL_DONE, 0, 0);
            },
            Err(err) => {
                if let Some(prev) = wrote_pointer {
                    install::restore_data_dir_pointer(&default_data, prev);
                }
                unsafe {
                    (*(state_raw as *mut UiState)).last_error = Some(err);
                    PostMessageW(hwnd_raw as HWND, WM_INSTALL_DONE, 1, 0);
                }
            }
        }
    });
}
