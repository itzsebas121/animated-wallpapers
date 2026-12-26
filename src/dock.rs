//! Dock with the user's apps, in one transparent window that stays above the rest.
//! It is only redrawn while something in it moves.
use crate::apps;
use crate::canvas::{self, area, color, Canvas, Style};
use crate::logic::{Dock as Settings, DockShape, Effect, Hide, Side};
use crate::system::{self, Covered, Screen};
use crate::tray::{notify, Notice};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Part of a tile its icon takes, and roundness of the corners.
const INSIDE_TILE: f32 = 0.74;
const TILE_RADIUS: f32 = 0.225;
/// Nothing can be seen, but the mouse still finds the window there.
const INVISIBLE: f32 = 0.006;
const HOP: f32 = 0.42;

struct Input {
    at: Option<(f32, f32)>,
    down: bool,
    /// Whether each click asks for a new window.
    clicks: Vec<bool>,
}
thread_local!(static INPUT: RefCell<Input> = const { RefCell::new(Input { at: None, down: false, clicks: Vec::new() }) });

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = ((lp.0 & 0xffff) as i16 as f32, (lp.0 >> 16 & 0xffff) as i16 as f32);
    INPUT.with(|i| {
        let i = &mut *i.borrow_mut();
        match m {
            WM_MOUSEMOVE | WM_LBUTTONDOWN => {
                i.at = Some(at);
                i.down |= m == WM_LBUTTONDOWN;
            }
            WM_MOUSELEAVE => (i.at, i.down) = (None, false),
            WM_LBUTTONUP if std::mem::take(&mut i.down) => i.clicks.push(false),
            WM_MBUTTONUP => i.clicks.push(true),
            _ => {}
        }
    });
    match m {
        WM_MOUSEMOVE => {
            let size = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
        }
        WM_RBUTTONUP => notify(Notice::Panel),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONUP => {}
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Moves a value towards its target. Returns whether it is still moving.
fn ease(v: &mut f32, target: f32, dt: f32, speed: f32) -> bool {
    if *v == target {
        return false;
    }
    *v += (target - *v) * (1.0 - (-dt * speed).exp());
    if (target - *v).abs() < 0.003 {
        *v = target;
    }
    true
}

struct Icon {
    id: String,
    name: String,
    program: String,
    /// Exact size at rest, and a larger one for the zoom.
    images: Option<(ID2D1Bitmap, ID2D1Bitmap)>,
    size: i32,
    large: i32,
    open: bool,
    hover: f32,
    press: f32,
    launched: Option<Instant>,
}

pub struct Dock {
    canvas: Rc<Canvas>,
    bar: Option<Bar>,
}

struct Bar {
    canvas: Rc<Canvas>,
    window: HWND,
    screen: Screen,
    settings: Settings,
    shape: DockShape,
    icons: Vec<Icon>,
    /// From 0 (hidden past the edge) to 1.
    shown: f32,
    /// Strength of the zoom.
    focus: f32,
    pointer: f32,
    /// Pixels it moves up to leave room for the Windows taskbar.
    lift: f32,
    left_at: Instant,
    last: Instant,
    /// Something is in full screen.
    hidden: bool,
    /// A window covers the screen.
    covered: bool,
    moving: bool,
    dirty: bool,
}

impl Dock {
    pub fn new(canvas: Rc<Canvas>) -> Self {
        Self { canvas, bar: None }
    }

    pub fn set(&mut self, screens: &[Screen], s: &Settings) -> Result<()> {
        let chosen = screens.iter().find(|p| p.name == s.screen);
        let screen = chosen.or_else(|| screens.iter().find(|p| p.primary)).or(screens.first());
        let Some(screen) = screen.filter(|_| s.enabled && !s.apps.is_empty()) else {
            self.bar = None;
            return Ok(());
        };
        let mut bar = match self.bar.take().filter(Bar::alive) {
            Some(b) => b,
            None => Bar::new(self.canvas.clone(), screen)?,
        };
        bar.set(screen, s);
        self.bar = Some(bar);
        Ok(())
    }

    /// Once a second: hides it in full screen and finds out which apps are open.
    pub fn check(&mut self, screens: &[Screen], now: &Covered) {
        let Some(b) = &mut self.bar else { return };
        let here = |list: &[bool]| screens.iter().zip(list).any(|(s, yes)| *yes && s.name == b.screen.name);
        let (hidden, covered) = (here(&now.full), here(&now.hidden));
        if covered != b.covered {
            b.covered = covered;
            b.dirty = true;
        }
        if hidden != b.hidden {
            b.hidden = hidden;
            b.dirty = true;
            let _ = unsafe { ShowWindow(b.window, if hidden { SW_HIDE } else { SW_SHOWNA }) };
        }
        if b.settings.dots && !hidden && !now.game {
            let open = apps::open();
            for i in &mut b.icons {
                let now = open.iter().any(|w| w.belongs_to(&i.id, &i.program));
                b.dirty |= now != i.open;
                i.open = now;
            }
        }
    }

    /// Milliseconds it can wait until the next `step`.
    pub fn wait(&self) -> u32 {
        match &self.bar {
            Some(b) if !b.hidden && (b.moving || b.dirty) => 8,
            // To notice the taskbar coming out.
            Some(b) if !b.hidden => 200,
            _ => 1000,
        }
    }

    pub fn step(&mut self) -> Result<()> {
        let Some(b) = self.bar.as_mut().filter(|b| !b.hidden) else { return Ok(()) };
        let dt = b.last.elapsed();
        if dt < Duration::from_millis(12) {
            return Ok(());
        }
        b.last = Instant::now();
        b.moving = b.advance(dt.as_secs_f32().min(0.04));
        if b.moving || std::mem::take(&mut b.dirty) {
            b.draw()?;
        }
        Ok(())
    }
}

impl Bar {
    fn new(canvas: Rc<Canvas>, screen: &Screen) -> Result<Self> {
        let window = canvas::window(w!("AnimatedWallpapersDock"), Some(proc), WS_EX_TOPMOST, HWND::default())?;
        INPUT.with(|i| *i.borrow_mut() = Input { at: None, down: false, clicks: vec![] });
        Ok(Self {
            canvas,
            window,
            screen: screen.clone(),
            settings: Settings::default(),
            shape: DockShape::default(),
            icons: vec![],
            shown: 0.0,
            focus: 0.0,
            pointer: 0.0,
            lift: 0.0,
            left_at: Instant::now(),
            last: Instant::now(),
            hidden: false,
            covered: false,
            moving: false,
            dirty: true,
        })
    }

    fn alive(&self) -> bool {
        unsafe { IsWindow(self.window).as_bool() }
    }

    fn set(&mut self, screen: &Screen, s: &Settings) {
        self.screen = screen.clone();
        self.settings = s.clone();
        self.shape = s.shape(screen.area.width(), screen.area.height());
        let size = self.shape.size * if s.tiles { INSIDE_TILE } else { 1.0 };
        let zoom = if s.effect == Effect::Zoom { self.shape.zoom } else { 1.1 };
        let (size, large) = (size.round() as i32, (size * zoom).ceil() as i32);
        let mut previous = std::mem::take(&mut self.icons);
        for a in &s.apps {
            let i = previous.iter().position(|i| i.id == a.id && (i.size, i.large) == (size, large));
            let mut icon = i.map(|i| previous.swap_remove(i)).unwrap_or_else(|| Icon {
                images: self.image(&a.id, size).ok().zip(self.image(&a.id, large).ok()),
                id: a.id.clone(),
                name: String::new(),
                program: apps::program(&a.id),
                size,
                large,
                open: false,
                hover: 0.0,
                press: 0.0,
                launched: None,
            });
            icon.name = a.name.clone();
            icon.open &= s.dots;
            self.icons.push(icon);
        }
        self.left_at = Instant::now();
        self.dirty = true;
    }

    fn image(&self, id: &str, size: i32) -> Result<ID2D1Bitmap> {
        let (pixels, w, h) = apps::icon(id, size)?;
        self.canvas.bitmap(&pixels, w, h)
    }

    /// Room for the names, and for the bar to grow, before its start.
    fn before(&self) -> f32 {
        (self.shape.growth() + 100.0 * self.shape.unit).round()
    }

    /// Size of the window: it is always the same, so nothing jumps while the icons grow.
    fn window_size(&self) -> (i32, i32) {
        let s = &self.shape;
        let along = s.length() + 2.0 * self.before();
        let name = if self.settings.side.vertical() { 240.0 } else { 44.0 } * s.unit;
        let across = s.margin + s.thickness() + s.size * (s.zoom - 1.0).max(0.3) + name;
        let (along, across) = (along.ceil() as i32, across.ceil() as i32);
        if self.settings.side.vertical() {
            (across, along)
        } else {
            (along, across)
        }
    }

    fn window_place(&self) -> POINT {
        let (a, s, (w, h)) = (self.screen.area, &self.shape, self.window_size());
        let along = |total: i32| {
            let free = (total as f32 - s.length() - 2.0 * s.margin).max(0.0);
            (s.margin + free * self.settings.position.min(100) as f32 / 100.0 - self.before()).round() as i32
        };
        let lift = self.lift.round() as i32;
        match self.settings.side {
            Side::Bottom => POINT { x: a.x + along(a.width()), y: a.y2 - h - lift },
            Side::Top => POINT { x: a.x + along(a.width()), y: a.y },
            Side::Left => POINT { x: a.x, y: a.y + along(a.height()) },
            Side::Right => POINT { x: a.x2 - w, y: a.y + along(a.height()) },
        }
    }

    /// From (along the bar, distance to the edge of the screen) to a rectangle of the window.
    fn rect(&self, (a0, a1): (f32, f32), (d0, d1): (f32, f32)) -> D2D_RECT_F {
        let ((w, h), b) = (self.window_size(), self.before());
        let (w, h, a0, a1) = (w as f32, h as f32, a0 + b, a1 + b);
        match self.settings.side {
            Side::Bottom => area(a0, h - d1, a1, h - d0),
            Side::Top => area(a0, d0, a1, d1),
            Side::Left => area(d0, a0, d1, a1),
            Side::Right => area(w - d1, a0, w - d0, a1),
        }
    }

    /// The opposite, for the mouse.
    fn locate(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let ((w, h), b) = (self.window_size(), self.before());
        match self.settings.side {
            Side::Bottom => (x - b, h as f32 - y),
            Side::Top => (x - b, y),
            Side::Left => (y - b, x),
            Side::Right => (y - b, w as f32 - x),
        }
    }

    fn zoom_focus(&self) -> f32 {
        if self.settings.effect == Effect::Zoom {
            self.focus
        } else {
            0.0
        }
    }

    /// Returns whether anything is still moving.
    fn advance(&mut self, dt: f32) -> bool {
        let (at, down, clicks) = INPUT.with(|i| {
            let mut i = i.borrow_mut();
            (i.at, i.down, std::mem::take(&mut i.clicks))
        });
        let mut moving = false;
        let taskbar = if self.settings.side == Side::Bottom { system::taskbar_height(&self.screen.area) } else { 0 };
        moving |= ease(&mut self.lift, taskbar as f32, dt, 18.0);
        let launching = self.icons.iter().any(|i| i.launched.is_some());
        if at.is_some() || launching {
            self.left_at = Instant::now();
        }
        let hides = match self.settings.hide {
            Hide::Never => false,
            Hide::Covered => self.covered,
            Hide::Always => true,
        };
        let stay = !hides || self.left_at.elapsed() < Duration::from_millis(450);
        // Waiting to hide also counts as moving.
        moving |= hides && stay && at.is_none();
        moving |= ease(&mut self.shown, stay as u32 as f32, dt, if stay { 16.0 } else { 12.0 });

        let s = self.shape;
        let inside = at.map(|p| self.locate(p)).filter(|p| self.shown > 0.5 && p.1 < s.margin + s.padding + s.size * s.zoom);
        if let Some((a, _)) = inside {
            moving |= a != self.pointer;
            self.pointer = a;
        }
        moving |= ease(&mut self.focus, inside.is_some() as u32 as f32, dt, if inside.is_some() { 20.0 } else { 14.0 });
        let (places, ..) = s.arrange(self.pointer, self.zoom_focus());
        let hovered = inside.and_then(|(a, _)| places.iter().position(|p| (p.0 - a).abs() <= (p.1 + s.gap) / 2.0));
        for (n, i) in self.icons.iter_mut().enumerate() {
            let on = hovered == Some(n);
            moving |= ease(&mut i.hover, on as u32 as f32, dt, 24.0);
            moving |= ease(&mut i.press, (on && down) as u32 as f32, dt, 34.0);
            if i.launched.is_some_and(|t| t.elapsed().as_secs_f32() >= 2.0 * HOP) {
                i.launched = None;
                moving = true;
            }
            moving |= i.launched.is_some();
        }
        if let (Some(n), Some(new)) = (hovered, clicks.first()) {
            let i = &mut self.icons[n];
            let window = apps::open().into_iter().find(|w| w.belongs_to(&i.id, &i.program));
            match window.filter(|_| !new) {
                Some(w) => apps::activate(w.window),
                None => {
                    apps::launch(&i.id);
                    i.launched = Some(Instant::now());
                    moving = true;
                }
            }
        }
        moving
    }

    fn draw(&self) -> Result<()> {
        self.canvas.show(self.window, Some(self.window_place()), self.window_size(), || self.paint())?;
        if !unsafe { IsWindowVisible(self.window) }.as_bool() {
            let _ = unsafe { ShowWindow(self.window, SW_SHOWNA) };
        }
        Ok(())
    }

    fn paint(&self) -> Result<()> {
        let (c, s, o) = (&self.canvas, &self.shape, &self.settings);
        let (places, start, end) = s.arrange(self.pointer, self.zoom_focus());
        // Down to the edge of the screen: it calls the dock back when hidden, and otherwise keeps a
        // hidden taskbar from coming out right under the mouse.
        let edge = if self.shown > 0.0 { s.margin + 1.0 } else { 2.0 };
        c.fill(self.rect((start, end), (0.0, edge)), 0.0, color("#000000", INVISIBLE))?;
        if self.shown == 0.0 {
            return Ok(());
        }
        // Past the edge while it hides.
        let base = s.margin - (1.0 - self.shown) * (s.margin + s.thickness());
        let bar = self.rect((start, end), (base, base + s.thickness()));
        let radius = s.thickness() * o.radius.min(50) as f32 / 100.0;
        c.fill(bar, radius, color(&o.color, (o.opacity.min(100) as f32 / 100.0).max(INVISIBLE)))?;
        if o.outline {
            c.outline(bar, radius, s.unit.max(1.0), color("#ffffff", 0.16))?;
        }
        for (i, (center, size)) in self.icons.iter().zip(&places) {
            let hop = i.launched.map_or(0.0, |t| {
                let t = t.elapsed().as_secs_f32() / HOP;
                (t * std::f32::consts::PI).sin().abs() * (1.0 - t / 2.0).max(0.0) * 0.34
            });
            let rise = if o.effect == Effect::Lift { i.hover * 0.16 } else { 0.0 };
            let shrink = size * 0.09 * i.press;
            let d0 = base + s.padding + (hop + rise) * s.size + shrink / 2.0;
            let size = size - shrink;
            let square = self.rect((center - size / 2.0, center + size / 2.0), (d0, d0 + size));
            if o.tiles {
                c.fill(square, size * TILE_RADIUS, color(&o.tile, 1.0))?;
            }
            if let Some((exact, large)) = &i.images {
                let part = size * if o.tiles { INSIDE_TILE } else { 1.0 };
                let d = (size - part) / 2.0;
                if (part - i.size as f32).abs() < 0.6 {
                    let (x, y, n) = ((square.left + d).round(), (square.top + d).round(), i.size as f32);
                    c.image(exact, area(x, y, x + n, y + n));
                } else {
                    c.image(large, area(square.left + d, square.top + d, square.right - d, square.bottom - d));
                }
            }
            if i.open && o.dots {
                let (r, d) = ((2.0 * s.unit).max(1.5), base + s.padding / 2.0);
                c.fill(self.rect((center - r, center + r), (d - r, d + r)), r, color("#ffffff", 0.85))?;
            }
        }
        if o.names {
            for (i, (center, size)) in self.icons.iter().zip(&places).filter(|(i, _)| i.hover > 0.02) {
                self.name(i, *center, base + s.padding + size)?;
            }
        }
        Ok(())
    }

    /// Name of an app, past its icon.
    fn name(&self, i: &Icon, center: f32, d: f32) -> Result<()> {
        let u = self.shape.unit;
        let mut style = Style {
            font: "Segoe UI Variable Text",
            size: 14.0 * u,
            weight: 500,
            align: DWRITE_TEXT_ALIGNMENT_CENTER,
            color: color("#f4f4f2", i.hover),
            shadow: 0.0,
            shrink: false,
            tabular: false,
        };
        let width = (self.canvas.measure(&i.name, &style)? + 22.0 * u).min(200.0 * u);
        let (d, height) = (d + 12.0 * u, 28.0 * u);
        let r = if self.settings.side.vertical() {
            self.rect((center - height / 2.0, center + height / 2.0), (d, d + width))
        } else {
            self.rect((center - width / 2.0, center + width / 2.0), (d, d + height))
        };
        self.canvas.fill(r, 7.0 * u, color("#1b1c1e", 0.94 * i.hover))?;
        style.shrink = width >= 200.0 * u;
        let margin = if style.shrink { 8.0 * u } else { 0.0 };
        self.canvas.text(&i.name, area(r.left + margin, r.top + 3.5 * u, r.right - margin, r.bottom), &style)
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}
