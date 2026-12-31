//! Draws the battery percentage (or a plug symbol) into a tray icon, with GDI+ (the same library
//! that System.Drawing uses in the C# version, so the pixels are the same).
use crate::{
    alerts::BatteryState,
    color::{Color, color_for, parse_color},
    settings::AppSettings,
    win::{from_wide, wide},
};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Graphics::{
        Gdi::{HBITMAP, HDC},
        GdiPlus::*,
    },
    UI::WindowsAndMessaging::HICON,
};

const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x26200A;
const BOLD: i32 = 1;

/// Must be called once before anything else here.
pub fn start() {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

pub struct Bitmap {
    raw: *mut GpBitmap,
    pub width: i32,
    pub height: i32,
}

impl Bitmap {
    /// Fully transparent.
    pub fn new(width: i32, height: i32) -> Self {
        let mut raw = null_mut();
        unsafe {
            GdipCreateBitmapFromScan0(width, height, 0, PIXEL_FORMAT_32BPP_ARGB, null(), &mut raw)
        };
        Bitmap { raw, width, height }
    }

    pub fn graphics(&self) -> Graphics {
        let mut raw = null_mut();
        unsafe { GdipGetImageGraphicsContext(self.raw.cast(), &mut raw) };
        Graphics::smooth(raw)
    }

    /// The caller must destroy the icon.
    pub fn to_icon(&self) -> HICON {
        let mut icon = null_mut();
        unsafe { GdipCreateHICONFromBitmap(self.raw, &mut icon) };
        icon
    }

    /// The caller must delete the bitmap. Keeps the transparency.
    pub fn to_hbitmap(&self) -> HBITMAP {
        let mut bitmap = null_mut();
        unsafe { GdipCreateHBITMAPFromBitmap(self.raw, &mut bitmap, 0) };
        bitmap
    }

    /// 0xAARRGGBB, row by row.
    pub fn pixels(&self) -> Vec<u32> {
        let mut pixels = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let mut color = 0;
                unsafe { GdipBitmapGetPixel(self.raw, x, y, &mut color) };
                pixels.push(color);
            }
        }
        pixels
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { GdipDisposeImage(self.raw.cast()) };
    }
}

pub struct Graphics(*mut GpGraphics);

impl Graphics {
    fn smooth(raw: *mut GpGraphics) -> Self {
        unsafe {
            GdipSetSmoothingMode(raw, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(raw, TextRenderingHintAntiAlias);
        }
        Graphics(raw)
    }

    /// For drawing on a window.
    pub(crate) fn from_dc(dc: HDC) -> Self {
        let mut raw = null_mut();
        unsafe { GdipCreateFromHDC(dc, &mut raw) };
        Graphics(raw)
    }

    pub fn fill_path(&self, color: Color, path: &Path) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color.0, &mut brush);
            GdipFillPath(self.0, brush.cast(), path.0);
            GdipDeleteBrush(brush.cast());
        }
    }

    /// Draws the outline of a path with round corners.
    pub fn draw_path(&self, color: Color, width: f32, path: &Path) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(color.0, width, UnitWorld, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipDrawPath(self.0, pen, path.0);
            GdipDeletePen(pen);
        }
    }

    pub fn draw_image(&self, bitmap: &Bitmap, x: i32, y: i32) {
        unsafe { GdipDrawImageRectI(self.0, bitmap.raw.cast(), x, y, bitmap.width, bitmap.height) };
    }

    /// A filled square with a thin border.
    pub fn draw_swatch(&self, fill: Color, border: Color, x: i32, y: i32, side: i32) {
        unsafe {
            let (mut brush, mut pen) = (null_mut(), null_mut());
            GdipCreateSolidFill(fill.0, &mut brush);
            GdipFillRectangleI(self.0, brush.cast(), x, y, side, side);
            GdipDeleteBrush(brush.cast());
            GdipCreatePen1(border.0, 1.0, UnitWorld, &mut pen);
            GdipDrawRectangleI(self.0, pen, x, y, side, side);
            GdipDeletePen(pen);
        }
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

pub struct Path(*mut GpPath);

impl Path {
    pub fn new() -> Self {
        Self::with_mode(FillModeAlternate)
    }

    fn with_mode(mode: FillMode) -> Self {
        let mut raw = null_mut();
        unsafe { GdipCreatePath(mode, &mut raw) };
        Path(raw)
    }

    pub fn add_text(&self, text: &str, family: &FontFamily, bold: bool, em_size: f32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let style = if bold { BOLD } else { 0 };
        let origin = RectF::default();
        unsafe {
            let mut format = null_mut();
            GdipStringFormatGetGenericTypographic(&mut format);
            GdipAddPathString(
                self.0,
                text.as_ptr(),
                text.len() as i32,
                family.0,
                style,
                em_size,
                &origin,
                format,
            );
        }
    }

    pub fn bounds(&self) -> RectF {
        let mut bounds = RectF::default();
        unsafe { GdipGetPathWorldBounds(self.0, &mut bounds, null(), null()) };
        bounds
    }

    pub fn translate(&self, x: f32, y: f32) {
        self.transform(&[Step::Move(x, y)]);
    }

    fn transform(&self, steps: &[Step]) {
        unsafe {
            let mut matrix = null_mut();
            GdipCreateMatrix(&mut matrix);
            for step in steps {
                match *step {
                    Step::Move(x, y) => GdipTranslateMatrix(matrix, x, y, MatrixOrderPrepend),
                    Step::Scale(x, y) => GdipScaleMatrix(matrix, x, y, MatrixOrderPrepend),
                };
            }
            GdipTransformPath(self.0, matrix);
            GdipDeleteMatrix(matrix);
        }
    }

    fn add_path(&self, other: &Path) {
        unsafe { GdipAddPathPath(self.0, other.0, 0) };
    }

    fn add_rectangle(&self, x: f32, y: f32, width: f32, height: f32) {
        unsafe { GdipAddPathRectangle(self.0, x, y, width, height) };
    }

    fn add_polygon(&self, points: &[(f32, f32)]) {
        let points: Vec<PointF> = points.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        unsafe { GdipAddPathPolygon(self.0, points.as_ptr(), points.len() as i32) };
    }
}

impl Default for Path {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        unsafe { GdipDeletePath(self.0) };
    }
}

enum Step {
    Move(f32, f32),
    Scale(f32, f32),
}

pub struct FontFamily(*mut GpFontFamily);

impl FontFamily {
    /// The font, or the standard sans-serif font when it is not installed.
    pub fn new(name: &str) -> Self {
        let mut raw = null_mut();
        unsafe {
            if GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut raw) != Ok {
                GdipGetGenericFontFamilySansSerif(&mut raw);
            }
        }
        FontFamily(raw)
    }

    fn has_bold(&self) -> bool {
        let mut available = 0;
        unsafe { GdipIsStyleAvailable(self.0, BOLD, &mut available) };
        available != 0
    }
}

impl Drop for FontFamily {
    fn drop(&mut self) {
        unsafe { GdipDeleteFontFamily(self.0) };
    }
}

pub fn installed_fonts() -> Vec<String> {
    unsafe {
        let (mut fonts, mut count, mut found) = (null_mut(), 0, 0);
        GdipNewInstalledFontCollection(&mut fonts);
        GdipGetFontCollectionFamilyCount(fonts, &mut count);
        let mut families = vec![null_mut(); count as usize];
        GdipGetFontCollectionFamilyList(fonts, count, families.as_mut_ptr(), &mut found);
        families.truncate(found as usize);
        let name = |family: &*mut GpFontFamily| {
            let mut name = [0u16; 32];
            GdipGetFamilyName(*family, name.as_mut_ptr(), 0);
            from_wide(&name)
        };
        families.iter().map(name).collect()
    }
}

/// `text`: the text to draw, or None to draw the plug symbol.
pub fn render_bitmap(
    text: Option<&str>,
    state: BatteryState,
    s: &AppSettings,
    size: i32,
) -> Bitmap {
    let bitmap = Bitmap::new(size, size);
    let g = bitmap.graphics();
    let size = size as f32;
    let state_color = color_for(state, s);
    let mut foreground = state_color;

    // With a background box, the font size setting is ignored: the content is scaled up or down to
    // fill the box inside a 3px left/right margin (at 16px). To make the text as big as possible
    // without visible distortion, digits are set closer together and may grow at most 15% taller
    // than wide. Without a background, the user's font size is used as it is.
    let mut fit = Fit {
        size,
        inset_x: 0.0,
        inset_y: 0.0,
        always: text.is_none(),
        shrink: s.shrink_to_fit,
        stretch_y: 1.0,
    };
    if s.use_background {
        g.fill_path(state_color, &rounded_rect(0.0, 0.0, size, size, size / 5.0));
        foreground = parse_color(&s.background_text_color, Color::WHITE);
        fit.inset_x = size * 3.0 / 16.0;
        fit.inset_y = size / 16.0;
        fit.always = true;
        if text.is_some() {
            fit.stretch_y = 1.15;
        }
    }

    let path = match text {
        None => plug_path(),
        Some(text) if s.use_background => tight_text_path(text, s),
        Some(text) => text_path(text, s, size),
    };
    fit.apply(&path);
    g.fill_path(foreground, &path);
    drop(g);
    bitmap
}

fn text_path(text: &str, s: &AppSettings, size: f32) -> Path {
    // Scale the pixel font size with DPI (tray icons are 16px at 100%).
    let em_size = s.font_size_px * size / 16.0;
    let family = FontFamily::new(&s.font_family);
    let path = Path::new();
    path.add_text(text, &family, s.bold && family.has_bold(), em_size);
    path
}

/// Like text_path, but places each character right after the previous glyph's ink with a small
/// fixed gap, removing the font's built-in side spacing so the text is narrower.
fn tight_text_path(text: &str, s: &AppSettings) -> Path {
    const EM_SIZE: f32 = 100.0; // Any size works; the result is scaled to fit afterwards.
    let gap = EM_SIZE * 0.06;
    let family = FontFamily::new(&s.font_family);
    let bold = s.bold && family.has_bold();
    let path = Path::new();
    let mut x = 0.0;
    for c in text.chars() {
        let glyph = Path::new();
        glyph.add_text(c.encode_utf8(&mut [0; 4]), &family, bold, EM_SIZE);
        let b = glyph.bounds();
        if b.Width <= 0.0 {
            x += EM_SIZE * 0.3; // Space or other empty glyph.
            continue;
        }
        glyph.translate(x - b.X, 0.0);
        path.add_path(&glyph);
        x += b.Width + gap;
    }
    path
}

/// A simple plug drawn on a 16x16 grid: two prongs, a body, a neck and a cord.
fn plug_path() -> Path {
    let path = Path::with_mode(FillModeWinding);
    path.add_rectangle(5.0, 0.5, 1.6, 4.5);
    path.add_rectangle(9.4, 0.5, 1.6, 4.5);
    path.add_path(&rounded_rect(3.0, 4.5, 10.0, 5.5, 1.2));
    path.add_polygon(&[(4.5, 9.5), (11.5, 9.5), (9.5, 12.0), (6.5, 12.0)]);
    path.add_rectangle(7.2, 11.5, 1.6, 4.0);
    path
}

fn rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Path {
    let d = (radius * 2.0).min(width.min(height));
    let (right, bottom) = (x + width, y + height);
    let path = Path::new();
    unsafe {
        GdipAddPathArc(path.0, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path.0, right - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path.0, right - d, bottom - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path.0, x, bottom - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path.0);
    }
    path
}

/// Centers a path's tight bounds in the icon and scales it down, or up to fill.
struct Fit {
    size: f32,
    inset_x: f32,
    inset_y: f32,
    always: bool,
    shrink: bool,
    /// Above 1 lets the height grow further than the width, up to this factor, if there is room.
    stretch_y: f32,
}

impl Fit {
    fn apply(&self, path: &Path) {
        let b = path.bounds();
        if b.Width <= 0.0 || b.Height <= 0.0 {
            return;
        }
        let room = self.size - 2.0 * self.inset_y;
        let fit = ((self.size - 2.0 * self.inset_x) / b.Width).min(room / b.Height);
        let scale = match (self.always, self.shrink) {
            (true, _) => fit,
            (false, true) => fit.min(1.0),
            (false, false) => 1.0,
        };
        let scale_y = scale.max((scale * self.stretch_y).min(room / b.Height));
        path.transform(&[
            Step::Move(self.size / 2.0, self.size / 2.0),
            Step::Scale(scale, scale_y),
            Step::Move(-(b.X + b.Width / 2.0), -(b.Y + b.Height / 2.0)),
        ]);
    }
}
