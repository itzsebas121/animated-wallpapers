//! Clock, system and music widgets: small transparent windows above the wallpaper and below the icons.
//! They are only redrawn when their text changes, so they cost next to nothing.
use crate::logic::{ScreenSettings, Widget, WidgetKind};
use crate::system::{self, window_rect, Screen};
use crate::wallpaper::{layer, raise};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, Result, HSTRING};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
enum Content {
    Clock { time: String, date: String },
    System { cpu: u32, memory: u32 },
    Music { title: String, artist: String },
    Nothing,
}

struct Item {
    screen: Screen,
    widget: Widget,
    window: HWND,
    shown: Option<Content>,
}

impl Item {
    fn alive(&self) -> bool {
        unsafe { IsWindow(self.window).as_bool() }
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

pub struct Widgets {
    target: ID2D1DCRenderTarget,
    fonts: IDWriteFactory,
    items: Vec<Item>,
    cpu: system::Cpu,
    music: Option<Music>,
}

impl Widgets {
    pub fn new() -> Result<Self> {
        let p = D2D1_RENDER_TARGET_PROPERTIES {
            // A few small redraws a minute: not worth waking the GPU or its memory.
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            Ok(Self {
                target: factory.CreateDCRenderTarget(&p)?,
                fonts: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                items: vec![],
                cpu: Default::default(),
                music: None,
            })
        }
    }

    pub fn alive(&self) -> bool {
        self.items.iter().all(Item::alive)
    }

    /// Applies the settings of every screen, reusing the windows that already exist.
    pub fn set(&mut self, screens: &[Screen], settings: &[ScreenSettings]) -> Result<()> {
        let mut previous = std::mem::take(&mut self.items);
        for (screen, s) in screens.iter().zip(settings) {
            for widget in &s.widgets {
                let same = |i: &Item| i.alive() && i.screen.name == screen.name && i.widget.kind == widget.kind;
                let window = match previous.iter().position(same) {
                    Some(i) => {
                        let mut item = previous.swap_remove(i);
                        // New wallpapers are created right below the icons, on top of this window.
                        unsafe { raise(item.window) };
                        std::mem::take(&mut item.window)
                    }
                    None => unsafe { layer(screen.area)? },
                };
                self.items.push(Item { screen: screen.clone(), widget: widget.clone(), window, shown: None });
            }
        }
        if !self.items.iter().any(|i| i.widget.kind == WidgetKind::Music) {
            self.music = None;
        } else if self.music.is_none() {
            self.music = Some(Music::listen());
        }
        Ok(())
    }

    /// Once a second: redraws the widgets whose content changed, except on covered screens.
    pub fn tick(&mut self, screens: &[Screen], covered: &[bool]) -> Result<()> {
        let mut items = std::mem::take(&mut self.items);
        let visible = |i: &Item| !screens.iter().zip(covered).any(|(s, c)| *c && s.name == i.screen.name);
        let system = if items.iter().any(|i| i.widget.kind == WidgetKind::System && visible(i)) {
            Content::System { cpu: self.cpu.usage(), memory: system::memory() }
        } else {
            Content::Nothing
        };
        let mut result = Ok(());
        for i in items.iter_mut().filter(|i| visible(i)) {
            let content = match i.widget.kind {
                WidgetKind::Clock => Content::Clock { time: system::time(), date: system::date() },
                WidgetKind::System => system.clone(),
                WidgetKind::Music => self.music.as_ref().map_or(Content::Nothing, Music::playing),
            };
            if i.shown.as_ref() != Some(&content) {
                result = result.and(unsafe { self.draw(i, &content) });
                i.shown = Some(content);
            }
        }
        self.items = items;
        result
    }

    unsafe fn draw(&self, i: &Item, content: &Content) -> Result<()> {
        if *content == Content::Nothing {
            let _ = ShowWindow(i.window, SW_HIDE);
            return Ok(());
        }
        let area = i.screen.area;
        let (x, y, w, h, k) = i.widget.place(area.width(), area.height());
        let origin = window_rect(GetParent(i.window)?);
        SetWindowPos(i.window, None, area.x + x - origin.x, area.y + y - origin.y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let result = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bitmap| {
            let old = SelectObject(dc, bitmap);
            let result = self.paint(dc, (w, h), k, i.widget.x, content).and_then(|_| {
                let blend = BLENDFUNCTION { SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let (size, start) = (SIZE { cx: w, cy: h }, POINT::default());
                UpdateLayeredWindow(i.window, None, None, Some(&size), dc, Some(&start), COLORREF(0), Some(&blend), ULW_ALPHA)
            });
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap);
            result
        });
        let _ = DeleteDC(dc);
        let _ = ShowWindow(i.window, SW_SHOWNA);
        result
    }

    unsafe fn paint(&self, dc: HDC, (w, h): (i32, i32), k: f32, x: u32, content: &Content) -> Result<()> {
        self.target.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
        self.target.BeginDraw();
        self.target.Clear(None);
        self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        // Text leans towards the edge of the screen it is closest to.
        let side = match x {
            0..=33 => DWRITE_TEXT_ALIGNMENT_LEADING,
            34..=66 => DWRITE_TEXT_ALIGNMENT_CENTER,
            _ => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let right = w as f32 / k - 4.0;
        // Same measures as the preview in panel/style.css.
        let drawn = match content {
            Content::Clock { time, date } => self
                .text(k, time, 108.0, DWRITE_FONT_WEIGHT_SEMI_LIGHT, side, (4.0, 0.0, right, 136.0))
                .and_then(|_| self.text(k, date, 26.0, DWRITE_FONT_WEIGHT_NORMAL, side, (4.0, 132.0, right, 172.0))),
            Content::System { cpu, memory } => {
                self.meter(k, "CPU", *cpu, 0.0, right).and_then(|_| self.meter(k, "RAM", *memory, 46.0, right))
            }
            Content::Music { title, artist } => self
                .text(k, title, 25.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, side, (4.0, 0.0, right, 36.0))
                .and_then(|_| self.text(k, artist, 19.0, DWRITE_FONT_WEIGHT_NORMAL, side, (4.0, 35.0, right, 66.0))),
            Content::Nothing => Ok(()),
        };
        self.target.EndDraw(None, None).and(drawn)
    }

    unsafe fn meter(&self, k: f32, name: &str, value: u32, y: f32, right: f32) -> Result<()> {
        let row = (4.0, y, right, y + 32.0);
        self.text(k, name, 20.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, row)?;
        self.text(k, &format!("{value}%"), 20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING, row)?;
        let end = 4.0 + (right - 4.0) * value.min(100) as f32 / 100.0;
        self.bar(k, (4.0, y + 35.0, right, y + 39.0), 0.0, 0.35)?;
        self.bar(k, (4.0, y + 35.0, right, y + 38.0), 1.0, 0.3)?;
        self.bar(k, (4.0, y + 35.0, end, y + 38.0), 1.0, 1.0)
    }

    unsafe fn bar(&self, k: f32, r: (f32, f32, f32, f32), light: f32, alpha: f32) -> Result<()> {
        let brush = self.target.CreateSolidColorBrush(&D2D1_COLOR_F { r: light, g: light, b: light, a: alpha }, None)?;
        self.target.FillRectangle(&scaled(r, k), &brush);
        Ok(())
    }

    /// One line of white text with a soft shadow, readable over any wallpaper.
    unsafe fn text(
        &self,
        k: f32,
        text: &str,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        side: DWRITE_TEXT_ALIGNMENT,
        area: (f32, f32, f32, f32),
    ) -> Result<()> {
        let format = self.fonts.CreateTextFormat(
            w!("Segoe UI Variable Display"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size * k,
            w!(""),
        )?;
        format.SetTextAlignment(side)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let ellipsis = self.fonts.CreateEllipsisTrimmingSign(&format)?;
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        format.SetTrimming(&trimming, &ellipsis)?;
        let text = HSTRING::from(text);
        for (dx, dy, light, alpha) in
            [(0.0, 2.5, 0.0, 0.12), (1.0, 1.5, 0.0, 0.12), (-1.0, 1.5, 0.0, 0.12), (0.0, 1.0, 0.0, 0.22), (0.0, 0.0, 1.0, 1.0)]
        {
            let brush = self.target.CreateSolidColorBrush(&D2D1_COLOR_F { r: light, g: light, b: light, a: alpha }, None)?;
            let r = scaled((area.0 + dx, area.1 + dy, area.2 + dx, area.3 + dy), k);
            self.target.DrawText(text.as_wide(), &format, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }
}

fn scaled(r: (f32, f32, f32, f32), k: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: r.0 * k, top: r.1 * k, right: r.2 * k, bottom: r.3 * k }
}

/// What Windows says is playing, whatever the app. It is asked on another thread because it can be slow.
struct Music {
    now: Arc<Mutex<Option<(String, String)>>>,
    stop: Arc<AtomicBool>,
}

impl Music {
    fn listen() -> Self {
        let m = Self { now: Default::default(), stop: Default::default() };
        let (now, stop) = (m.now.clone(), m.stop.clone());
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Ok(manager) = SessionManager::RequestAsync().and_then(|r| r.get()) else { return };
            while !stop.load(Ordering::Relaxed) {
                let playing = current_song(&manager).ok();
                if let Ok(mut n) = now.lock() {
                    *n = playing;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
        m
    }

    fn playing(&self) -> Content {
        match self.now.lock().ok().and_then(|n| n.clone()) {
            Some((title, artist)) if !title.is_empty() => Content::Music { title, artist },
            _ => Content::Nothing,
        }
    }
}

impl Drop for Music {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn current_song(manager: &SessionManager) -> Result<(String, String)> {
    let s = manager.GetCurrentSession()?;
    if s.GetPlaybackInfo()?.PlaybackStatus()? != PlaybackStatus::Playing {
        return Err(E_FAIL.into());
    }
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    Ok((p.Title()?.to_string_lossy(), p.Artist()?.to_string_lossy()))
}
