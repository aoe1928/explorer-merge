use crate::Result;
use std::{mem::size_of, thread, time::Duration};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::{Com::*, Registry::*, Threading::*},
        UI::{HiDpi::*, Shell::SetCurrentProcessExplicitAppUserModelID, WindowsAndMessaging::*},
    },
};

pub struct Session(HANDLE);
impl Session {
    pub fn start() -> Result<Option<Self>> {
        unsafe {
            let mut build = [0u16; 32];
            let mut size = std::mem::size_of_val(&build) as u32;
            let status = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(build.as_mut_ptr().cast()),
                Some(&mut size),
            );
            let end = build.iter().position(|&x| x == 0).unwrap_or(build.len());
            if status != ERROR_SUCCESS
                || String::from_utf16_lossy(&build[..end])
                    .parse::<u32>()
                    .unwrap_or(0)
                    < 22621
            {
                return Err("Windows 11 22H2 or later is required.");
            }
            let lock = CreateMutexW(None, true, w!("Local\\ExplorerMerge.Portable"))
                .map_err(|_| "Cannot acquire the application lock.")?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(lock);
                return Ok(None);
            }
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                let _ = ReleaseMutex(lock);
                let _ = CloseHandle(lock);
                return Err("Cannot initialize the Windows Shell.");
            }
            let _ = SetCurrentProcessExplicitAppUserModelID(w!("ExplorerMerge.Portable"));
            Ok(Some(Self(lock)))
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn show_error(text: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Explorer Merge"),
            MB_ICONINFORMATION | MB_OK,
        );
    }
}
pub fn pause() {
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    thread::sleep(Duration::from_millis(20));
}
fn class_is(h: HWND, expected: &str) -> bool {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(h, &mut buf) } as usize;
    buf[..len].iter().copied().eq(expected.encode_utf16())
}
pub fn exists(h: HWND) -> bool {
    unsafe { IsWindow(h).as_bool() }
}
pub fn visible(h: HWND) -> bool {
    let mut cloaked = 1u32;
    unsafe {
        class_is(h, "CabinetWClass")
            && IsWindowVisible(h).as_bool()
            && DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4).is_ok()
            && cloaked == 0
    }
}
pub fn parent(h: HWND) -> HWND {
    unsafe { GetAncestor(h, GA_ROOT) }
}
pub fn is_tab(h: HWND) -> bool {
    class_is(h, "ShellTabWindowClass")
}

// EnumWindows and EnumChildWindows invoke the callback synchronously on the
// calling thread. The Vec outlives that call and is only mutated here.
unsafe extern "system" fn frame(h: HWND, data: LPARAM) -> BOOL {
    if visible(h) {
        (*(data.0 as *mut Vec<HWND>)).push(h);
    }
    BOOL(1)
}
unsafe extern "system" fn child(h: HWND, data: LPARAM) -> BOOL {
    if is_tab(h) {
        (*(data.0 as *mut Vec<HWND>)).push(h);
    }
    BOOL(1)
}
pub fn windows() -> Result<Vec<HWND>> {
    let mut out = Vec::new();
    unsafe { EnumWindows(Some(frame), LPARAM(&mut out as *mut Vec<HWND> as isize)) }
        .map_err(|_| "Cannot list Explorer windows.")?;
    Ok(out)
}
pub fn tabs(h: HWND) -> Vec<HWND> {
    let mut out = Vec::new();
    if exists(h) {
        unsafe {
            let _ = EnumChildWindows(h, Some(child), LPARAM(&mut out as *mut Vec<HWND> as isize));
        }
    }
    out
}
pub fn request_tab(tab: HWND) -> Result<()> {
    // Explorer's internal new tab command. No synthetic keyboard input.
    unsafe { PostMessageW(tab, WM_COMMAND, WPARAM(0xA21B), LPARAM(0)) }
        .map_err(|_| "Explorer rejected the new tab request.")
}
pub fn request_close(h: HWND) -> Result<()> {
    unsafe { PostMessageW(h, WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) }
        .map_err(|_| "Explorer rejected the window close request.")
}

struct DpiGuard(DPI_AWARENESS_CONTEXT);
impl Drop for DpiGuard {
    fn drop(&mut self) {
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}
fn center(h: HWND) -> windows::core::Result<()> {
    unsafe {
        let _dpi = DpiGuard(SetThreadDpiAwarenessContext(
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ));
        let _ = ShowWindow(h, SW_RESTORE);
        if IsZoomed(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let mut area = RECT::default();
        let mut rect = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
        GetWindowRect(h, &mut rect)?;
        let width = (rect.right - rect.left).min(area.right - area.left);
        let height = (rect.bottom - rect.top).min(area.bottom - area.top);
        if width <= 0 || height <= 0 {
            return Err(E_FAIL.into());
        }
        SetWindowPos(
            h,
            None,
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 2,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

pub struct Restore {
    h: HWND,
    original: WINDOWPLACEMENT,
    done: bool,
}
impl Restore {
    pub fn minimize(h: HWND) -> Result<Self> {
        let mut original = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe {
            GetWindowPlacement(h, &mut original)
                .map_err(|_| "Cannot save Explorer window position.")?;
            if !IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
            }
        }
        Ok(Self {
            h,
            original,
            done: false,
        })
    }
    pub fn finish(mut self) -> Result<()> {
        center(self.h).map_err(|_| "Could not center the merged Explorer window.")?;
        self.done = true;
        unsafe {
            let _ = SetForegroundWindow(self.h);
        }
        Ok(())
    }
}
impl Drop for Restore {
    fn drop(&mut self) {
        if !self.done && exists(self.h) {
            unsafe {
                if SetWindowPlacement(self.h, &self.original).is_err() {
                    let _ = ShowWindow(self.h, SW_RESTORE);
                }
                if !IsIconic(self.h).as_bool() {
                    let _ = SetForegroundWindow(self.h);
                }
            }
        }
    }
}
