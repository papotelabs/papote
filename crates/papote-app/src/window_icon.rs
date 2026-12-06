//! Gives the main window icons drawn at the sizes Windows shows them, so the taskbar button is
//! crisp.
//!
//! tauri 2.11 decodes only the first image of `icons/icon.ico` (16 px) and tao sends it as the
//! window's `ICON_SMALL`; `ICON_BIG` and the class icons stay empty. The taskbar then has only
//! that 16 px bitmap and enlarges it to its 24 px button (at 100 %), which looks pixelated; a
//! bigger first image is shrunk instead, which looks blurry. Here both icons are loaded from the
//! exe's icon resource (the bundle's `.ico`, or `icons/icon-dev.ico` in a dev build: build.rs has
//! tauri-build embed it as resource 32512) at the sizes they are drawn at for the window's DPI,
//! so Windows picks a hand-fitted image instead of scaling one: `ICON_SMALL` at the small-icon
//! metric (16 px at 100 %, title bar) and `ICON_BIG` at the taskbar's icon size (24 px at 100 %).
//!
//! Called once the window exists and again when its DPI changes (it moved to another monitor or
//! the scale was changed), as the sizes follow the DPI.

use anyhow::Context;
use std::sync::Mutex;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXSMICON,
    SendMessageW, WM_SETICON,
};
use windows::core::PCWSTR;

/// The id tauri-build gives the app icon in the exe's resources (`IDI_APPLICATION`'s value).
const APP_ICON_RESOURCE: u16 = 32512;

/// The DPI at which Windows sizes are given in pixels as they are (100 %).
const BASE_DPI: u32 = 96;

/// The Windows 11 (and 10) taskbar's icon size at 100 %. No system metric gives it.
const TASKBAR_ICON_AT_BASE: u32 = 24;

/// The icons this module set last, as raw handles (an `HICON` is not `Send`), so they are
/// destroyed once replaced. WM_SETICON does not take ownership, and tao's own first icon is
/// never in here, so it is never destroyed twice.
static SET: Mutex<Option<[isize; 2]>> = Mutex::new(None);

/// Sets the window's big and small icons to the exe's icon resource at the window's DPI.
/// Called on the main thread (the window's).
pub(crate) fn apply(window: &WebviewWindow) -> anyhow::Result<()> {
    // tauri's HWND comes from another `windows` version: pass the raw handle across.
    let hwnd = HWND(window.hwnd().context("reading the window handle")?.0);
    // SAFETY: `hwnd` is the live main window, used on its own thread; the icons are loaded
    // from this process's own module, and each handle set on the window is kept alive (in
    // `SET`) until another replaces it.
    #[allow(unsafe_code)] // reason: Win32 calls; tauri 2.11 loads only the 16 px icon.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let small = u32::try_from(GetSystemMetricsForDpi(SM_CXSMICON, dpi))
            .ok()
            .filter(|&n| n > 0)
            .unwrap_or_else(|| scaled(16, dpi));
        let big = scaled(TASKBAR_ICON_AT_BASE, dpi);
        let module = GetModuleHandleW(PCWSTR::null()).context("reading the exe's module")?;
        let load = |size: u32| -> anyhow::Result<HICON> {
            let side = i32::try_from(size)?;
            let image = LoadImageW(
                Some(module.into()),
                // MAKEINTRESOURCE: a resource id passed in place of a name.
                PCWSTR(usize::from(APP_ICON_RESOURCE) as *const u16),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            )
            .with_context(|| format!("loading the app icon at {size} px"))?;
            Ok(HICON(image.0))
        };
        let big_icon = load(big)?;
        let small_icon = match load(small) {
            Ok(icon) => icon,
            Err(e) => {
                let _ = DestroyIcon(big_icon);
                return Err(e);
            }
        };
        // WM_SETICON answers with the icon it replaced; `SET` tracks ours instead, as the
        // first ones replaced are tao's.
        for (kind, icon) in [(ICON_BIG, big_icon), (ICON_SMALL, small_icon)] {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }

        let mut last = SET.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(old) = last.replace([big_icon.0 as isize, small_icon.0 as isize]) {
            for handle in old {
                let _ = DestroyIcon(HICON(handle as *mut _));
            }
        }
    }
    Ok(())
}

/// `size` at 100 %, scaled to `dpi` and rounded as Windows rounds metrics.
fn scaled(size: u32, dpi: u32) -> u32 {
    (size * dpi + BASE_DPI / 2) / BASE_DPI
}

#[cfg(test)]
mod tests {
    use super::scaled;

    #[test]
    fn sizes_follow_the_dpi_as_windows_rounds_them() {
        assert_eq!(scaled(24, 96), 24);
        assert_eq!(scaled(24, 120), 30);
        assert_eq!(scaled(24, 144), 36);
        assert_eq!(scaled(24, 168), 42);
        assert_eq!(scaled(24, 192), 48);
        assert_eq!(scaled(16, 120), 20);
    }
}
