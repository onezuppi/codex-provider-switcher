use super::{Action, px, rgb};
use crate::language::tr;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
        DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
        DT_VCENTER, DeleteObject, DrawTextW, FillRect, HDC, OUT_DEFAULT_PRECIS, SelectObject,
        SetTextColor,
    },
};
pub(super) const BG: u32 = rgb(44, 44, 44);
pub(super) const BORDER: u32 = rgb(72, 74, 81);
pub(super) const TEXT: u32 = rgb(244, 246, 248);
pub(super) const MUTED: u32 = rgb(179, 188, 199);
pub(super) const ACCENT: u32 = rgb(96, 205, 255);
pub(super) const SURFACE: u32 = rgb(55, 55, 55);
pub(super) const WARN: u32 = rgb(255, 191, 131);
pub(super) struct Canvas {
    pub(super) dc: HDC,
    pub(super) dpi: u32,
}
impl Canvas {
    pub(super) fn round(&self, area: [i32; 4], color: u32, diameter: i32) {
        self.round_pixels(area.map(|v| px(v, self.dpi)), color, px(diameter, self.dpi));
    }
    fn rect(&self, area: [i32; 4]) -> RECT {
        let [left, top, right, bottom] = area.map(|value| px(value, self.dpi));
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    pub(super) fn fill(&self, area: [i32; 4], color: u32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(self.dc, &self.rect(area), brush);
            DeleteObject(brush);
        }
    }
    pub(super) fn text(
        &self,
        text: &str,
        area: [i32; 4],
        size: i32,
        weight: i32,
        color: u32,
        align: u32,
    ) -> i32 {
        self.draw_text(text, area, ("Segoe UI", size, weight), color, align)
    }
    fn draw_text(
        &self,
        text: &str,
        area: [i32; 4],
        font: (&str, i32, i32),
        color: u32,
        align: u32,
    ) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let text: Vec<_> = text.encode_utf16().chain(Some(0)).collect();
        let family: Vec<_> = font.0.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let font = CreateFontW(
                -px(font.1, self.dpi),
                0,
                0,
                0,
                font.2,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                5,
                DEFAULT_PITCH as u32,
                family.as_ptr(),
            );
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, color);
            let mut rect = self.rect(area);
            DrawTextW(
                self.dc,
                text.as_ptr(),
                (text.len() - 1) as i32,
                &mut rect,
                align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(self.dc, old);
            DeleteObject(font);
            rect.right - rect.left
        }
    }
    pub(super) fn icon(&self, glyph: char, area: [i32; 4], color: u32) {
        self.draw_text(
            glyph.encode_utf8(&mut [0; 4]),
            area,
            ("Segoe MDL2 Assets", 16, 400),
            color,
            DT_LEFT,
        );
    }
    pub(super) fn button(
        &self,
        action: Action,
        text: &str,
        state: (bool, Option<std::time::Duration>),
        enabled: bool,
        focused: bool,
    ) {
        let (active, pending) = state;
        let area @ [x1, y1, x2, y2] = action.rect();
        let provider = matches!(action, Action::OpenAi | Action::LiteLlm);
        if focused || provider || action == Action::Cancel {
            self.round(
                area,
                if focused {
                    TEXT
                } else if active || pending.is_some() {
                    ACCENT
                } else {
                    BORDER
                },
                8,
            );
            self.round(
                [x1 + 1, y1 + 1, x2 - 1, y2 - 1],
                if active { rgb(62, 62, 62) } else { SURFACE },
                7,
            );
        }
        if let Some(elapsed) = pending.filter(|_| provider) {
            self.shimmer([x1 + 1, y1 + 1, x2 - 1, y2 - 1], elapsed);
        }
        if action == Action::Cancel {
            self.text(text, [x1 + 8, y1, x2 - 8, y2], 13, 400, TEXT, DT_CENTER);
            return;
        }
        let glyph = match action {
            Action::OpenAi => '\u{e753}',
            Action::LiteLlm => '\u{e977}',
            Action::Refresh => '\u{e72c}',
            Action::Cancel => unreachable!(),
            Action::Error => '\u{e7ba}',
            Action::Menu => '\u{e712}',
        };
        let shade = if enabled || active || pending.is_some() {
            TEXT
        } else {
            MUTED
        };
        if provider {
            self.icon(glyph, [x1 + 11, y1 + 7, x1 + 28, y1 + 25], shade);
            self.text(
                text,
                [x1 + 33, y1 + 6, x2 - 27, y1 + 27],
                14,
                600,
                shade,
                DT_LEFT,
            );
            let caption = [tr!("chatgpt.sign.in"), tr!("api.gateway")]
                [usize::from(action == Action::LiteLlm)];
            self.text(
                caption,
                [x1 + 33, y1 + 26, x2 - 10, y2 - 4],
                12,
                400,
                MUTED,
                DT_LEFT,
            );
            self.text(
                if active { "◉" } else { "○" },
                [x2 - 26, y1 + 6, x2 - 10, y1 + 25],
                16,
                400,
                if active { ACCENT } else { MUTED },
                DT_RIGHT,
            );
        } else if action == Action::Error {
            let width = self.text(text, [0; 4], 13, 400, shade, DT_CALCRECT);
            let label =
                (x2 - 9 - (width * 96 + self.dpi as i32 - 1) / self.dpi as i32).max(x1 + 31);
            self.icon(glyph, [label - 22, y1, label - 3, y2], shade);
            self.text(text, [label, y1, x2 - 9, y2], 13, 400, shade, DT_RIGHT);
        } else {
            if let Some(elapsed) = pending.filter(|_| action == Action::Refresh) {
                self.refresh_ring(x1 + 17, (y1 + y2) / 2, elapsed);
            } else {
                self.icon(glyph, [x1 + 9, y1, x1 + 28, y2], shade);
            }
            self.text(text, [x1 + 31, y1, x2 - 3, y2], 13, 400, shade, DT_LEFT);
        }
    }
}
