//! Clock, system and music widgets: small transparent windows just above the desktop icons.
//! They are only redrawn when their text changes, so they cost next to nothing.
use crate::canvas::{self, area, color, Canvas, Style};
use crate::logic::{Align, ScreenSettings, Widget, WidgetKind};
use crate::system::{self, Screen};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, Result};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectWrite::*;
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
    fn new(screen: &Screen, widget: &Widget) -> Result<Self> {
        unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, wp, lp)
        }
        // A child of the desktop, like the wallpapers, would not be drawn with transparency. Owned by it,
        // the window stays right above and "Show desktop" does not hide it. Clicks go through.
        let window = canvas::window(w!("AnimatedWallpapersWidget"), Some(proc), WS_EX_TRANSPARENT, system::progman())?;
        unsafe {
            let _ = SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Ok(Self { screen: screen.clone(), widget: widget.clone(), window, shown: None })
    }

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
    canvas: Rc<Canvas>,
    items: Vec<Item>,
    cpu: system::Cpu,
    music: Option<Music>,
}

impl Widgets {
    pub fn new(canvas: Rc<Canvas>) -> Self {
        Self { canvas, items: vec![], cpu: Default::default(), music: None }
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
                let item = match previous.iter().position(same) {
                    Some(i) => {
                        let mut item = previous.swap_remove(i);
                        if item.screen != *screen || item.widget != *widget {
                            (item.screen, item.widget, item.shown) = (screen.clone(), widget.clone(), None);
                        }
                        item
                    }
                    None => Item::new(screen, widget)?,
                };
                self.items.push(item);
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
        let visible = |i: &Item| !screens.iter().zip(covered).any(|(s, c)| *c && s.name == i.screen.name);
        let system = if self.items.iter().any(|i| i.widget.kind == WidgetKind::System && visible(i)) {
            Content::System { cpu: self.cpu.usage(), memory: system::memory() }
        } else {
            Content::Nothing
        };
        let mut result = Ok(());
        for i in self.items.iter_mut().filter(|i| visible(i)) {
            let content = match i.widget.kind {
                WidgetKind::Clock => {
                    Content::Clock { time: system::time(i.widget.hours, i.widget.seconds), date: system::date() }
                }
                WidgetKind::System => system.clone(),
                WidgetKind::Music => self.music.as_ref().map_or(Content::Nothing, Music::playing),
            };
            if i.shown.as_ref() != Some(&content) {
                result = result.and(draw(&self.canvas, i, &content));
                i.shown = Some(content);
            }
        }
        result
    }
}

fn draw(canvas: &Canvas, i: &Item, content: &Content) -> Result<()> {
    if *content == Content::Nothing {
        let _ = unsafe { ShowWindow(i.window, SW_HIDE) };
        return Ok(());
    }
    let (x, y, w, h, k) = i.widget.place(i.screen.area.width(), i.screen.area.height());
    let at = POINT { x: i.screen.area.x + x, y: i.screen.area.y + y };
    canvas.show(i.window, Some(at), (w, h), || paint(canvas, &i.widget, content, w as f32 / k - 4.0, k))?;
    let _ = unsafe { ShowWindow(i.window, SW_SHOWNA) };
    Ok(())
}

/// Same measures as the preview in panel/style.css. `right` is where the text ends; `k`, the scale.
fn paint(canvas: &Canvas, w: &Widget, content: &Content, right: f32, k: f32) -> Result<()> {
    let align = match (w.align, w.x) {
        (Align::Left, _) | (Align::Auto, 0..=33) => DWRITE_TEXT_ALIGNMENT_LEADING,
        (Align::Center, _) | (Align::Auto, 34..=66) => DWRITE_TEXT_ALIGNMENT_CENTER,
        _ => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    let alpha = w.opacity.clamp(10, 100) as f32 / 100.0;
    let row = |top: f32, bottom: f32| area(4.0 * k, top * k, right * k, bottom * k);
    let style = |size: f32, weight: i32| Style {
        font: &w.font,
        size: size * k,
        weight: if w.weight == 0 { weight } else { w.weight as i32 },
        align,
        color: color(&w.color, alpha),
        shadow: if w.shadow { k } else { 0.0 },
        shrink: false,
        tabular: w.seconds,
    };
    match content {
        Content::Clock { time, date } => {
            canvas.text(time, row(0.0, 136.0), &Style { shrink: true, ..style(108.0, 350) })?;
            if w.detail {
                canvas.text(date, row(132.0, 172.0), &Style { shrink: true, ..style(26.0, 400) })?;
            }
        }
        Content::System { cpu, memory } => {
            for (name, value, y) in [("CPU", cpu, 0.0), ("RAM", memory, 46.0)] {
                let line = row(y, y + 32.0);
                canvas.text(name, line, &Style { align: DWRITE_TEXT_ALIGNMENT_LEADING, ..style(20.0, 400) })?;
                let value = (*value).min(100);
                let text = format!("{value}%");
                canvas.text(&text, line, &Style { align: DWRITE_TEXT_ALIGNMENT_TRAILING, ..style(20.0, 600) })?;
                if w.detail {
                    let bar = |part: f32| area(4.0 * k, (y + 35.0) * k, (4.0 + (right - 4.0) * part) * k, (y + 38.0) * k);
                    if w.shadow {
                        let r = bar(1.0);
                        canvas.fill(area(r.left, r.top, r.right, r.bottom + k), 0.0, color("#000000", 0.3 * alpha))?;
                    }
                    canvas.fill(bar(1.0), 0.0, color(&w.color, 0.3 * alpha))?;
                    canvas.fill(bar(value as f32 / 100.0), 0.0, color(&w.color, alpha))?;
                }
            }
        }
        Content::Music { title, artist } => {
            canvas.text(title, row(0.0, 36.0), &style(25.0, 600))?;
            if w.detail {
                canvas.text(artist, row(35.0, 66.0), &style(19.0, 400))?;
            }
        }
        Content::Nothing => {}
    }
    Ok(())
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
