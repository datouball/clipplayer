//! The EVR compatibility output is a layered child, kept separate from the
//! WebView2 composition surface. Direct3D 9 presents can otherwise be occluded
//! by the WebView even when the native video HWND is first in the z-order.
use crate::{err, Result};
use std::{
    ptr,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::BITMAPINFOHEADER,
    Media::{
        DirectShow::IBaseFilter,
        MediaFoundation::{
            IMFGetService, IMFVideoDisplayControl, MFVideoARMode_PreservePicture,
            MR_VIDEO_RENDER_SERVICE,
        },
    },
    System::Com::CoTaskMemFree,
};
use windows_core::Interface;
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
const SS_OWNERDRAW: u32 = 13;

pub struct Evr {
    display: IMFVideoDisplayControl,
    target: HWND,
    size: (i32, i32),
    next: Instant,
    redraw_until: Instant,
    last_frame: i64,
    failed: Option<Instant>,
}
impl Evr {
    pub fn new(filter: &IBaseFilter, host: isize) -> Result<Self> {
        let service = filter.cast::<IMFGetService>().map_err(err)?;
        unsafe {
            let display: IMFVideoDisplayControl =
                service.GetService(&MR_VIDEO_RENDER_SERVICE).map_err(err)?;
            let target = HWND(CreateWindowExW(
                WS_EX_LAYERED,
                windows_sys::core::w!("STATIC"),
                ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED | SS_OWNERDRAW,
                0,
                0,
                640,
                360,
                host as _,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            ));
            if target.is_invalid() || SetLayeredWindowAttributes(target.0, 0, 255, LWA_ALPHA) == 0 {
                return Err("无法创建 EVR 画面窗口".into());
            }
            display
                .SetVideoWindow(target)
                .map_err(|e| format!("EVR 无法嵌入播放窗口：{e}"))?;
            display
                .SetAspectRatioMode(MFVideoARMode_PreservePicture.0 as u32)
                .map_err(err)?;
            let now = Instant::now();
            Ok(Self {
                display,
                target,
                size: (0, 0),
                next: now,
                redraw_until: now,
                last_frame: -1,
                failed: None,
            })
        }
    }
    pub fn invalidate(&mut self) {
        self.next = Instant::now();
        self.redraw_until = self.next + Duration::from_millis(240);
        self.last_frame = -1;
        self.failed = None;
    }
    pub fn resize(&mut self, w: i32, h: i32) -> Result<()> {
        let dest = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        unsafe {
            SetWindowPos(
                self.target.0,
                HWND_TOP,
                0,
                0,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.display
                .SetVideoPosition(ptr::null(), &dest)
                .map_err(err)?;
            let _ = self.display.RepaintVideo();
        }
        self.size = (w, h);
        self.invalidate();
        Ok(())
    }
    pub fn present(&mut self, clock: f64, fps: f64) -> Result<()> {
        let now = Instant::now();
        let frame = (clock * if fps > 0. { fps } else { 60. }).floor() as i64;
        if now < self.next || (frame == self.last_frame && now >= self.redraw_until) {
            return Ok(());
        }
        self.next = now + Duration::from_millis(12);
        if self.paint() {
            self.last_frame = frame;
            self.failed = None;
        } else if self.failed.get_or_insert(now).elapsed() > Duration::from_secs(4) {
            return Err("EVR 暂时无法显示视频帧".into());
        }
        Ok(())
    }
    fn paint(&self) -> bool {
        let mut header = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            ..Default::default()
        };
        let mut pixels = ptr::null_mut();
        let (mut bytes, mut timestamp) = (0, 0);
        // GetCurrentImage returns a CoTaskMem-allocated, bottom-up RGB DIB.
        // After seeking the first sample may not yet be available. Leave the
        // previous frame intact and retry on a later tick.
        unsafe {
            let result =
                self.display
                    .GetCurrentImage(&mut header, &mut pixels, &mut bytes, &mut timestamp);
            let ok = result.is_ok()
                && !pixels.is_null()
                && header.biWidth > 0
                && header.biHeight != 0
                && header.biBitCount == 32
                && header.biWidth as u64 * header.biHeight.unsigned_abs() as u64 * 4
                    <= bytes as u64;
            let shown = if ok {
                let dc = GetDC(self.target.0);
                if dc.is_null() {
                    false
                } else {
                    let info = BITMAPINFO {
                        bmiHeader: windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER {
                            biSize: header.biSize,
                            biWidth: header.biWidth,
                            biHeight: header.biHeight,
                            biPlanes: 1,
                            biBitCount: 32,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let lines = StretchDIBits(
                        dc,
                        0,
                        0,
                        self.size.0,
                        self.size.1,
                        0,
                        0,
                        header.biWidth,
                        header.biHeight.abs(),
                        pixels.cast(),
                        &info,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                    ReleaseDC(self.target.0, dc);
                    lines > 0
                }
            } else {
                false
            };
            CoTaskMemFree(Some(pixels.cast()));
            shown
        }
    }
}
