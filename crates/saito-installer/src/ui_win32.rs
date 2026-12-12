//! Ultra-lightweight native Win32 installer window for `saito-installer`.
//! Zero heavy GUI framework dependencies: pure `user32` / `gdi32` / `comctl32` + `rfd` folder picker.

#![cfg(windows)]

use crate::elevate_win32::{self, ElevationResult};
use crate::install::{self, INTERNAL_ELEVATED_INSTALL_ARG, INTERNAL_PREPARE_DIR_ARG, Strings, ValidateError};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject,
    FW_NORMAL, FW_SEMIBOLD, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    BCM_SETSHIELD, BST_CHECKED, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT, CreateWindowExW,
    DefWindowProcW, DestroyWindow, DispatchMessageW, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, LoadCursorW, MB_ICONERROR,
    MB_OK, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW,
    SendMessageW, SetProcessDPIAware, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, WM_APP,
    WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const ID_PATH_EDIT: isize = 101;
const ID_BROWSE_BTN: isize = 102;
const ID_DATA_CHECK: isize = 103;
const ID_INSTALL_BTN: isize = 104;
const ID_CANCEL_BTN: isize = 105;

const WM_INSTALL_DONE: u32 = WM_APP + 1;
const WM_SET_STATUS: u32 = WM_APP + 2;

const STATUS_REQUESTING_ADMIN: WPARAM = 1;
const STATUS_INSTALLING: WPARAM = 2;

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
    has_old_data: bool,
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

fn update_path_feedback(state: &UiState) {
    if state.install_hwnd.is_null() || state.edit_hwnd.is_null() {
        return;
    }
    let path = install::normalize_install_path(&get_edit_text(state.edit_hwnd));
    let is_protected = install::is_protected_windows_dir(&path);
    let needs_uac = !is_protected && elevate_win32::dir_needs_elevation_hint(&path);
    unsafe {
        SendMessageW(state.install_hwnd, BCM_SETSHIELD, 0, isize::from(needs_uac));
        if !state.status_hwnd.is_null() {
            let status = if is_protected {
                state.strings.err_protected_dir
            } else if state.has_old_data {
                state.strings.existing_data_hint
            } else {
                ""
            };
            let txt = wide(status);
            SetWindowTextW(state.status_hwnd, txt.as_ptr());
        }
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
            has_old_data: false,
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
            state.has_old_data = has_old_data;
            if has_old_data {
                EnableWindow(state.check_hwnd, 0);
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

            let btn_w = scale(110, dpi);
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

            update_path_feedback(state);

            0
        },
        WM_COMMAND => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if state_ptr.is_null() {
                return 0;
            }
            let state = &mut *state_ptr;
            let control_id = (wparam & 0xffff) as isize;
            let notify_code = ((wparam >> 16) & 0xffff) as u32;
            match control_id {
                ID_PATH_EDIT if notify_code == EN_CHANGE && !state.installing => {
                    update_path_feedback(state);
                }
                ID_BROWSE_BTN if !state.installing => {
                    if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                        let resolved = install::resolve_install_target(&picked);
                        if install::is_protected_windows_dir(&resolved) {
                            message_box_error(state.strings.err_title, state.strings.err_protected_dir);
                        } else {
                            let txt = wide(&resolved.to_string_lossy());
                            SetWindowTextW(state.edit_hwnd, txt.as_ptr());
                            update_path_feedback(state);
                        }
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
        WM_SET_STATUS => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut UiState;
            if state_ptr.is_null() {
                return 0;
            }
            let state = &*state_ptr;
            let text = match wparam {
                STATUS_REQUESTING_ADMIN => state.strings.requesting_admin,
                STATUS_INSTALLING => state.strings.installing,
                _ => "",
            };
            let txt_w = wide(text);
            SetWindowTextW(state.status_hwnd, txt_w.as_ptr());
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
                EnableWindow(state.check_hwnd, i32::from(!state.has_old_data));
                EnableWindow(state.install_hwnd, 1);
                EnableWindow(state.cancel_hwnd, 1);
                update_path_feedback(state);
                let msg = state.last_error.take().unwrap_or_else(|| state.strings.err_setup_failed.to_string());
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
    let install_dir = install::normalize_install_path(&raw_path);
    if install_dir.as_os_str().is_empty() || !install_dir.is_absolute() {
        message_box_error(state.strings.err_title, state.strings.err_invalid_path);
        return;
    }
    if install::is_root_path(&install_dir) {
        message_box_error(state.strings.err_title, state.strings.err_root_path);
        return;
    }
    if install::is_protected_windows_dir(&install_dir) {
        message_box_error(state.strings.err_title, state.strings.err_protected_dir);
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

    let lang = install::system_lang();
    let hwnd_raw = hwnd as usize;
    let state_raw = state as *mut UiState as usize;
    std::thread::spawn(move || {
        let s = install::strings(lang);
        let finish_err = |msg: String| unsafe {
            (*(state_raw as *mut UiState)).last_error = Some(msg);
            PostMessageW(hwnd_raw as HWND, WM_INSTALL_DONE, 1, 0);
        };
        let post_status = |code: WPARAM| unsafe {
            PostMessageW(hwnd_raw as HWND, WM_SET_STATUS, code, 0);
        };

        let already_elevated = elevate_win32::is_process_elevated();
        let user_sid = elevate_win32::current_user_sid();
        let default_data = install::default_data_dir();
        let local_data = install_dir.join("data");
        let store_local = store_local && !install::has_existing_default_data(&default_data);
        if let Err(err) = crate::preserve::check_paths(&install_dir, &default_data) {
            finish_err(err);
            return;
        }

        // Determine whether the destination (or its parent, if overwriting a non-empty folder)
        // requires UAC elevation.
        let non_empty_existing = install_dir.is_dir() && install::is_dir_non_empty(&install_dir);
        let parent_protected = non_empty_existing && !install::is_parent_writable(&install_dir);
        let validate_res = install::validate_install_dir(&install_dir);

        let needs_elevated_setup = match &validate_res {
            Ok(()) => parent_protected && !already_elevated,
            Err(ValidateError::PermissionDenied(_)) if !already_elevated => non_empty_existing || parent_protected,
            Err(ValidateError::PermissionDenied(e)) => {
                finish_err(format!("{} {e}", s.err_not_writable));
                return;
            }
            Err(ValidateError::NotAbsolute) => {
                finish_err(s.err_invalid_path.to_string());
                return;
            }
            Err(ValidateError::RootDirectory) => {
                finish_err(s.err_root_path.to_string());
                return;
            }
            Err(ValidateError::ProtectedDirectory) => {
                finish_err(s.err_protected_dir.to_string());
                return;
            }
            Err(ValidateError::Io(e)) => {
                finish_err(format!("{} {e}", s.err_not_writable));
                return;
            }
        };

        let error_file = std::env::temp_dir().join(format!("saito-installer-elev-{}.err", std::process::id()));

        // Case 1: Fresh/empty install folder inside a protected parent (e.g. `D:\Program Files\saito`).
        // Request UAC once to create `<install_dir>` and grant the current user SID `(OI)(CI)F`, then
        // run Velopack `Setup.exe` normally (non-elevated) so shortcuts, HKCU Uninstall, `<dir>\data`,
        // first-run launch, and future Velopack auto-updates all work cleanly for the logged-in user.
        if !needs_elevated_setup && matches!(validate_res, Err(ValidateError::PermissionDenied(_))) {
            post_status(STATUS_REQUESTING_ADMIN);
            let args = install::build_internal_args(
                INTERNAL_PREPARE_DIR_ARG,
                &install_dir,
                user_sid.as_deref(),
                &error_file,
            );
            match elevate_win32::run_elevated_self(hwnd_raw as HWND, &args, &error_file, false) {
                ElevationResult::Ok => {}
                ElevationResult::Cancelled => {
                    finish_err(s.err_admin_cancelled.to_string());
                    return;
                }
                ElevationResult::Failed(detail) => {
                    finish_err(format!("{}\n\n{detail}", s.err_admin_failed));
                    return;
                }
            }
            if let Err(err) = install::validate_install_dir(&install_dir) {
                finish_err(format!("{} {err}", s.err_not_writable));
                return;
            }
        }

        // Write `data-dir.txt` in the current (non-elevated) user's `%APPDATA%\saito` before running
        // Setup.exe so first-run `saito.exe` picks it up immediately, without pre-creating `<dir>\data`.
        let mut wrote_pointer: Option<Option<String>> = None;
        if store_local {
            match install::write_data_dir_pointer(&default_data, &local_data) {
                Ok(prev) => wrote_pointer = Some(prev),
                Err(err) => {
                    finish_err(format!("{}\n\n{err}", s.err_setup_failed));
                    return;
                }
            }
        }

        // Case 2: Overwriting an existing non-empty folder inside a protected parent requires running
        // Velopack `Setup.exe` elevated (so its rename/rollback inside the parent succeeds), followed
        // by granting the original user SID full control on `<install_dir>`.
        let run_result = if needs_elevated_setup {
            post_status(STATUS_REQUESTING_ADMIN);
            let args = install::build_internal_args(
                INTERNAL_ELEVATED_INSTALL_ARG,
                &install_dir,
                user_sid.as_deref(),
                &error_file,
            );
            match elevate_win32::run_elevated_self(hwnd_raw as HWND, &args, &error_file, true) {
                ElevationResult::Ok => Ok(()),
                ElevationResult::Cancelled => Err(s.err_admin_cancelled.to_string()),
                ElevationResult::Failed(detail) => Err(format!("{}\n\n{detail}", s.err_setup_failed)),
            }
        } else {
            post_status(STATUS_INSTALLING);
            install::run_velopack_setup(Some(&install_dir), &[])
                .map_err(|err| format!("{}\n\n{err}", s.err_setup_failed))
        };

        match run_result {
            Ok(()) => {
                // If the user started Setup.exe directly via "Run as Administrator", ensure the
                // target folder remains writable when `saito.exe` later runs non-elevated.
                if already_elevated
                    && elevate_win32::should_grant_user_acl_after_elevated_install(&install_dir)
                    && let Some(sid) = user_sid.as_deref()
                {
                    let _ = elevate_win32::grant_dir_full_control(&install_dir, sid);
                }
                if store_local {
                    let _ = std::fs::create_dir_all(&local_data);
                }
                unsafe {
                    PostMessageW(hwnd_raw as HWND, WM_INSTALL_DONE, 0, 0);
                }
            }
            Err(err_msg) => {
                if let Some(prev) = wrote_pointer {
                    install::restore_data_dir_pointer(&default_data, prev);
                }
                finish_err(err_msg);
            }
        }
    });
}
