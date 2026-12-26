//! Direct2D drawing into small transparent windows. It runs on the processor: widgets and the dock
//! redraw so little that waking the GPU, with its memory, would cost more.
use crate::logic::rgb;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const FONT: &str = "Segoe UI Variable Display";
const PIXELS: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

pub struct Style<'a> {
    /// Empty: the default one.
    pub font: &'a str,
    pub size: f32,
    pub weight: i32,
    pub align: DWRITE_TEXT_ALIGNMENT,
    pub color: D2D1_COLOR_F,
    /// Size of the shadow; 0 = none.
    pub shadow: f32,
    /// Text that does not fit gets smaller instead of ending in an ellipsis.
    pub shrink: bool,
    /// Every digit takes the same room, so the text does not dance when it changes.
    pub tabular: bool,
}

pub struct Canvas {
    target: ID2D1DCRenderTarget,
    fonts: IDWriteFactory,
}

pub fn color(hex: &str, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b] = rgb(hex);
    D2D1_COLOR_F { r, g, b, a: alpha }
}

pub fn area(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

/// A hidden window without borders, ready for `Canvas::show`. It never takes the focus.
pub fn window(class: PCWSTR, proc: WNDPROC, ex: WINDOW_EX_STYLE, owner: HWND) -> Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let c = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: inst,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        // Registering it again does nothing.
        RegisterClassW(&c);
        let ex = ex | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        CreateWindowExW(ex, class, w!("Animated Wallpapers"), WS_POPUP, 0, 0, 0, 0, owner, None, inst, None)
    }
}

/// Every font family installed, by name.
pub fn installed_fonts() -> Result<Vec<String>> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut all = None;
        factory.GetSystemFontCollection(&mut all, false)?;
        let Some(all) = all else { return Ok(vec![]) };
        let name = |i: u32| -> Result<String> {
            let names = all.GetFontFamily(i)?.GetFamilyNames()?;
            let (mut at, mut exists) = (0, BOOL::default());
            names.FindLocaleName(w!("en-us"), &mut at, &mut exists)?;
            let at = if exists.as_bool() { at } else { 0 };
            let mut b = vec![0; names.GetStringLength(at)? as usize + 1];
            names.GetString(at, &mut b)?;
            Ok(crate::system::from_wide(&b))
        };
        let mut list: Vec<_> = (0..all.GetFontFamilyCount()).filter_map(|i| name(i).ok()).collect();
        list.sort_by_key(|n| n.to_lowercase());
        Ok(list)
    }
}

impl Canvas {
    pub fn new() -> Result<Self> {
        let p = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: PIXELS,
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            Ok(Self { target: factory.CreateDCRenderTarget(&p)?, fonts: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? })
        }
    }

    /// Replaces the contents of a layered window, and moves it if `at` is given.
    pub fn show(
        &self,
        window: HWND,
        at: Option<POINT>,
        (w, h): (i32, i32),
        paint: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let info = BITMAPINFO { bmiHeader: header(w, h), ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let result = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bitmap| {
                let old = SelectObject(dc, bitmap);
                let result = self.paint(dc, (w, h), paint).and_then(|_| {
                    let blend =
                        BLENDFUNCTION { SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                    let (size, start) = (SIZE { cx: w, cy: h }, POINT::default());
                    let at = at.as_ref().map(|p| p as *const POINT);
                    UpdateLayeredWindow(window, None, at, Some(&size), dc, Some(&start), COLORREF(0), Some(&blend), ULW_ALPHA)
                });
                SelectObject(dc, old);
                let _ = DeleteObject(bitmap);
                result
            });
            let _ = DeleteDC(dc);
            result
        }
    }

    unsafe fn paint(&self, dc: HDC, (w, h): (i32, i32), paint: impl FnOnce() -> Result<()>) -> Result<()> {
        self.target.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
        self.target.BeginDraw();
        self.target.Clear(None);
        self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let drawn = paint();
        self.target.EndDraw(None, None).and(drawn)
    }

    pub fn fill(&self, r: D2D_RECT_F, radius: f32, color: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let brush = self.target.CreateSolidColorBrush(&color, None)?;
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &brush);
        }
        Ok(())
    }

    /// A line of `width` pixels just inside the shape.
    pub fn outline(&self, r: D2D_RECT_F, radius: f32, width: f32, color: D2D1_COLOR_F) -> Result<()> {
        let d = width / 2.0;
        let rect = area(r.left + d, r.top + d, r.right - d, r.bottom - d);
        let radius = (radius - d).max(0.0);
        unsafe {
            let brush = self.target.CreateSolidColorBrush(&color, None)?;
            let shape = D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius };
            self.target.DrawRoundedRectangle(&shape, &brush, width, None);
        }
        Ok(())
    }

    /// From premultiplied BGRA pixels.
    pub fn bitmap(&self, pixels: &[u8], w: u32, h: u32) -> Result<ID2D1Bitmap> {
        if pixels.len() < (w * h * 4) as usize {
            return Err(E_INVALIDARG.into());
        }
        let p = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.target.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as _), w * 4, &p) }
    }

    pub fn image(&self, b: &ID2D1Bitmap, r: D2D_RECT_F) {
        unsafe { self.target.DrawBitmap(b, Some(&r), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
    }

    unsafe fn layout(&self, text: &[u16], r: &D2D_RECT_F, size: f32, s: &Style) -> Result<IDWriteTextLayout> {
        let font = HSTRING::from(if s.font.is_empty() { FONT } else { s.font });
        let format = self.fonts.CreateTextFormat(
            &font,
            None,
            DWRITE_FONT_WEIGHT(s.weight),
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )?;
        format.SetTextAlignment(s.align)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        if s.shrink {
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        } else {
            let ellipsis = self.fonts.CreateEllipsisTrimmingSign(&format)?;
            let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            format.SetTrimming(&trimming, &ellipsis)?;
        }
        let layout = self.fonts.CreateTextLayout(text, &format, r.right - r.left, r.bottom - r.top)?;
        if s.tabular {
            let digits = self.fonts.CreateTypography()?;
            digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            layout.SetTypography(&digits, DWRITE_TEXT_RANGE { startPosition: 0, length: text.len() as u32 })?;
        }
        Ok(layout)
    }

    /// Width of a line of text.
    pub fn measure(&self, text: &str, s: &Style) -> Result<f32> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { self.layout(&text, &area(0.0, 0.0, 4000.0, 100.0), s.size, s)?.GetMetrics(&mut m)? };
        Ok(m.width)
    }

    /// One line of text, with a soft shadow that keeps it readable over any wallpaper.
    pub fn text(&self, text: &str, r: D2D_RECT_F, s: &Style) -> Result<()> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let mut layout = self.layout(&text, &r, s.size, s)?;
            if s.shrink {
                let (mut m, room) = (DWRITE_TEXT_METRICS::default(), r.right - r.left);
                layout.GetMetrics(&mut m)?;
                if m.width > room {
                    layout = self.layout(&text, &r, s.size * room / m.width * 0.99, s)?;
                }
            }
            let draw = |x: f32, y: f32, c: D2D1_COLOR_F| -> Result<()> {
                let brush = self.target.CreateSolidColorBrush(&c, None)?;
                let at = D2D_POINT_2F { x: r.left + x, y: r.top + y };
                self.target.DrawTextLayout(at, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                Ok(())
            };
            if s.shadow > 0.0 {
                for (x, y, a) in [(0.0, 2.5, 0.12), (1.0, 1.5, 0.12), (-1.0, 1.5, 0.12), (0.0, 1.0, 0.22)] {
                    draw(x * s.shadow, y * s.shadow, D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: a * s.color.a })?;
                }
            }
            draw(0.0, 0.0, s.color)
        }
    }
}

/// Header of a 32-bit image whose first row is the top one.
pub fn header(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    }
}
