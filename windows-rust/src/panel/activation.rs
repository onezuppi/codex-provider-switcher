use super::{canvas::Canvas, px, rgb};
use crate::App;
use std::{ptr, time::Duration};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{
        CreateRoundRectRgn, CreateSolidBrush, DeleteObject, GetStockObject, NULL_PEN, Polygon,
        RestoreDC, RoundRect, SaveDC, SelectClipRgn, SelectObject,
    },
    UI::WindowsAndMessaging::{
        KillTimer, SPI_GETCLIENTAREAANIMATION, SetTimer, SystemParametersInfoW,
    },
};

pub(super) const TIMER: usize = 47;

impl App {
    pub fn animate_activation(&self, running: bool) -> bool {
        let hwnd = self.window.handle.hwnd().unwrap().cast();
        unsafe {
            if running {
                let mut enabled = 0i32;
                if SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    ptr::from_mut(&mut enabled).cast(),
                    0,
                ) != 0
                    && enabled != 0
                {
                    return SetTimer(hwnd, TIMER, 33, None) != 0;
                }
            }
            KillTimer(hwnd, TIMER);
        }
        false
    }
}

impl Canvas {
    pub(super) fn round_pixels(&self, [left, top, right, bottom]: [i32; 4], color: u32, d: i32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old_brush = SelectObject(self.dc, brush);
            let old_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(self.dc, left, top, right, bottom, d, d);
            SelectObject(self.dc, old_pen);
            SelectObject(self.dc, old_brush);
            DeleteObject(brush);
        }
    }
    pub(super) fn refresh_ring(&self, x: i32, y: i32, elapsed: Duration) {
        let angle = (elapsed.as_secs_f32() % 0.95 / 0.95 - 0.25) * std::f32::consts::TAU;
        // Closely spaced round strokes give the arc a fading tail and a soft cap.
        for step in 0..18 {
            let t = step as f32 / 17.0;
            let (sin, cos) = (angle - (1.0 - t) * 4.2).sin_cos();
            let scale = self.dpi as f32 / 96.0;
            let cx = (x as f32 + cos * 5.7) * scale;
            let cy = (y as f32 + sin * 5.7) * scale;
            let r = (0.8 + t * 0.55) * scale;
            let area = [cx - r, cy - r, cx + r, cy + r].map(|v| v.round() as i32);
            let color = |accent: f32| (38.0 + (accent - 38.0) * (0.24 + 0.76 * t * t)) as u32;
            self.round_pixels(
                area,
                rgb(color(96.0), color(205.0), color(255.0)),
                (2.0 * r).round() as i32,
            );
        }
    }

    pub(super) fn shimmer(&self, [left, top, right, bottom]: [i32; 4], elapsed: Duration) {
        let pixel = |v| px(v, self.dpi);
        let center = left - 30
            + ((right - left + bottom - top + 60) as f32 * ((elapsed.as_secs_f32() / 1.55) % 1.0))
                as i32;
        unsafe {
            let saved = SaveDC(self.dc);
            if saved == 0 {
                return;
            }
            let clip = CreateRoundRectRgn(
                pixel(left),
                pixel(top),
                pixel(right),
                pixel(bottom),
                pixel(7),
                pixel(7),
            );
            if !clip.is_null() {
                SelectClipRgn(self.dc, clip);
                SelectObject(self.dc, GetStockObject(NULL_PEN));
                for band in -7i32..8 {
                    let x = center + band * 4;
                    let strength = (8 - band.abs()) as u32;
                    let brush =
                        CreateSolidBrush(rgb(57 + strength, 60 + 4 * strength, 65 + 6 * strength));
                    if brush.is_null() {
                        continue;
                    }
                    let old = SelectObject(self.dc, brush);
                    let skew = bottom - top;
                    let points = [
                        (x, top),
                        (x + 5, top),
                        (x + 5 - skew, bottom),
                        (x - skew, bottom),
                    ]
                    .map(|(x, y)| POINT {
                        x: pixel(x),
                        y: pixel(y),
                    });
                    Polygon(self.dc, points.as_ptr(), points.len() as i32);
                    SelectObject(self.dc, old);
                    DeleteObject(brush);
                }
            }
            RestoreDC(self.dc, saved);
            if !clip.is_null() {
                DeleteObject(clip);
            }
        }
    }
}
