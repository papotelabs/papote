//! A picture of the screen the mouse is on, for the Screenshot plugin (wiki: Screenshot plugin,
//! "4. Host capabilities in the app").
//!
//! Windows only: the monitor under the cursor is copied with GDI (`BitBlt`, with
//! `CAPTUREBLT` so layered windows are in it) at its physical pixels and encoded as a PNG. On
//! another system the capture is [`CaptureFailure::Unsupported`], and the shell falls back to
//! rebuilding Papote's window from the page (decision 3): macOS would need the Screen Recording
//! permission and Wayland a portal, neither built.
//!
//! Synchronous and slow (a 4K screen is a few hundred milliseconds): callers run it off the
//! async runtime and off the main thread.

/// One captured screen: a PNG and what the shell needs to draw it before decoding it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shot {
    /// The PNG, opaque RGB at the monitor's own pixels.
    pub png: Vec<u8>,
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// The monitor's scale factor (its DPI over 96): physical pixels per CSS pixel there.
    pub scale: f64,
}

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CaptureFailure {
    /// This system's screen cannot be captured yet; the shell captures the window instead.
    #[cfg_attr(windows, allow(dead_code))] // reason: made only where the screen cannot be read.
    #[error("Papote cannot capture the screen on this system yet.")]
    Unsupported,
    /// The system refused or failed; a sentence for the person.
    #[error("{0}")]
    Failed(String),
}

/// The monitor under the mouse cursor, now. Blocking: run it off the async runtime.
pub(crate) fn capture_cursor_monitor() -> Result<Shot, CaptureFailure> {
    platform::capture_cursor_monitor()
}

/// A PNG of `bgra` pixels (GDI's byte order, rows from the top), `width` by `height`. Opaque:
/// GDI's fourth byte is not an alpha channel and is dropped.
#[cfg(any(windows, test))]
pub(crate) fn encode_png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, CaptureFailure> {
    let rgb: Vec<u8> = bgra
        .chunks_exact(4)
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // A capture lives for a moment on its way to the clipboard: speed over size.
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|e| CaptureFailure::Failed(format!("The capture could not be encoded ({e}).")))?;
    Ok(out)
}

#[cfg(windows)]
#[allow(unsafe_code)] // reason: GDI calls; no safe crate copies the screen without a large tree.
mod platform {
    use super::{CaptureFailure, Shot, encode_png};
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
        GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
        ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
        MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    fn failed(text: impl Into<String>) -> CaptureFailure {
        CaptureFailure::Failed(text.into())
    }

    /// The monitor the mouse cursor is on, as a PNG at the monitor's own pixels.
    pub(super) fn capture_cursor_monitor() -> Result<Shot, CaptureFailure> {
        let _physical = PhysicalPixels::begin();
        let mut cursor = POINT::default();
        // SAFETY: `cursor` is a local POINT for the call to fill.
        unsafe { GetCursorPos(&mut cursor) }
            .map_err(|e| failed(format!("The mouse cursor could not be found ({e}).")))?;
        // SAFETY: a plain query; the nearest monitor is taken if the cursor is on none.
        let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or_default(),
            ..Default::default()
        };
        // SAFETY: `info` is a local MONITORINFO with `cbSize` set, as the call requires.
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return Err(failed("The screen under the mouse could not be measured."));
        }
        let area = info.rcMonitor;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let (Ok(w), Ok(h)) = (u32::try_from(width), u32::try_from(height)) else {
            return Err(failed(format!(
                "The screen reports a size of {width}×{height}."
            )));
        };
        if w == 0 || h == 0 {
            return Err(failed(format!("The screen reports a size of {w}×{h}.")));
        }
        let bgra = copy_screen(area.left, area.top, width, height)?;
        Ok(Shot {
            png: encode_png(w, h, &bgra)?,
            width: w,
            height: h,
            scale: scale_of(monitor),
        })
    }

    /// The monitor's scale factor; 1 when the system will not say.
    fn scale_of(monitor: HMONITOR) -> f64 {
        let (mut x, mut y) = (0_u32, 0_u32);
        // SAFETY: `monitor` came from MonitorFromPoint; `x` and `y` are locals to fill.
        match unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } {
            Ok(()) if x > 0 => f64::from(x) / 96.0,
            _ => 1.0,
        }
    }

    /// The pixels of a rectangle of the screen, as BGRA rows from the top.
    fn copy_screen(
        left: i32,
        top: i32,
        width: i32,
        height: i32,
    ) -> Result<Vec<u8>, CaptureFailure> {
        // SAFETY: the screen's device context is released below on every path.
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(failed("The screen could not be opened for a capture."));
            }
            let result = copy_from(screen, left, top, width, height);
            ReleaseDC(None, screen);
            result
        }
    }

    /// # Safety
    /// `screen` must be a valid device context of the whole screen.
    unsafe fn copy_from(
        screen: HDC,
        left: i32,
        top: i32,
        width: i32,
        height: i32,
    ) -> Result<Vec<u8>, CaptureFailure> {
        // SAFETY: per this function's contract; the memory context and the bitmap made here are
        // deselected and deleted before returning, in the reverse order they were made.
        unsafe {
            let memory = CreateCompatibleDC(Some(screen));
            if memory.is_invalid() {
                return Err(failed(
                    "A device context for the capture could not be made.",
                ));
            }
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if bitmap.is_invalid() {
                let _ = DeleteDC(memory);
                return Err(failed("A bitmap for the capture could not be made."));
            }
            let previous = SelectObject(memory, bitmap.into());
            let copied = BitBlt(
                memory,
                0,
                0,
                width,
                height,
                Some(screen),
                left,
                top,
                SRCCOPY | CAPTUREBLT,
            )
            .map_err(|e| failed(format!("The screen could not be copied ({e}).")))
            .and_then(|()| read_pixels(memory, bitmap, width, height));
            SelectObject(memory, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            copied
        }
    }

    /// # Safety
    /// `memory` must be a memory device context and `bitmap` a `width`×`height` bitmap made
    /// compatible with it.
    unsafe fn read_pixels(
        memory: HDC,
        bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
        width: i32,
        height: i32,
    ) -> Result<Vec<u8>, CaptureFailure> {
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or_default(),
                biWidth: width,
                // Negative: rows from the top, as a PNG has them.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
            return Err(failed("The capture has a negative size."));
        };
        let mut pixels = vec![0_u8; w * h * 4];
        let rows = u32::try_from(height).unwrap_or_default();
        // SAFETY: `pixels` holds `width * height` 32-bit pixels, what `header` asks for.
        let read = unsafe {
            GetDIBits(
                memory,
                bitmap,
                0,
                rows,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            )
        };
        if read == 0 {
            Err(failed("The copied pixels could not be read."))
        } else {
            Ok(pixels)
        }
    }

    /// Makes this thread see physical pixels, whatever the process's own awareness: without it a
    /// scaled display's cursor and monitor sizes are the scaled ones, and the capture is cut short.
    struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

    impl PhysicalPixels {
        fn begin() -> Self {
            // SAFETY: changes only this thread's awareness, put back on drop.
            Self(unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            })
        }
    }

    impl Drop for PhysicalPixels {
        fn drop(&mut self) {
            // SAFETY: the context this thread had when it began.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{CaptureFailure, Shot};

    pub(super) fn capture_cursor_monitor() -> Result<Shot, CaptureFailure> {
        Err(CaptureFailure::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().expect("a PNG");
        let mut pixels = vec![0; reader.output_buffer_size().unwrap_or_default()];
        let frame = reader.next_frame(&mut pixels).expect("a frame");
        pixels.truncate(frame.buffer_size());
        (frame.width, frame.height, pixels)
    }

    #[test]
    fn bgra_pixels_become_an_opaque_rgb_png_of_the_same_size() {
        // Blue, green, red, white: GDI's order is B, G, R, unused.
        let bgra = [255, 0, 0, 9, 0, 255, 0, 9, 0, 0, 255, 9, 255, 255, 255, 9];
        let png = encode_png(2, 2, &bgra).expect("encodes");
        let (w, h, rgb) = decode(&png);
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgb, [0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255]);
    }

    #[cfg(not(windows))]
    #[test]
    fn another_system_answers_unsupported() {
        assert_eq!(capture_cursor_monitor(), Err(CaptureFailure::Unsupported));
    }

    /// The real screen: run by hand with `--ignored` on a Windows desktop.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads the real screen; run by hand on a desktop"]
    fn the_screen_under_the_mouse_is_a_png_of_its_size() {
        let shot = capture_cursor_monitor().expect("a capture");
        let (w, h, rgb) = decode(&shot.png);
        assert_eq!((w, h), (shot.width, shot.height));
        assert!(shot.scale >= 1.0);
        let first = &rgb[..3];
        assert!(
            rgb.chunks_exact(3).any(|p| p != first),
            "a uniform screen: likely a black capture"
        );
        eprintln!(
            "captured {}x{} at scale {}, {} bytes of PNG",
            shot.width,
            shot.height,
            shot.scale,
            shot.png.len()
        );
    }
}
