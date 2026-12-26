//! Pure rules with no Windows calls, so they can be tested anywhere.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.x2 - self.x
    }
    pub fn height(&self) -> i32 {
        self.y2 - self.y
    }
    pub fn portrait(&self) -> bool {
        self.height() > self.width()
    }
    /// `self` completely covers `other`.
    pub fn covers(&self, other: &Rect) -> bool {
        self.x <= other.x && self.y <= other.y && self.x2 >= other.x2 && self.y2 >= other.y2
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Fill,
    Contain,
    Stretch,
}

/// (left, top, right, bottom)
pub type Bounds<T> = (T, T, T, T);

/// Which part of the video (0..1) is drawn, and where on the screen (pixels).
pub fn place(fit: Fit, position: u32, video: (u32, u32), screen: (i32, i32)) -> (Bounds<f32>, Bounds<i32>) {
    let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let (pw, ph) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    let (rv, rp) = (vw / vh, pw / ph);
    let whole = (0.0, 0.0, 1.0, 1.0);
    let full = (0, 0, screen.0, screen.1);
    match fit {
        Fit::Stretch => (whole, full),
        Fit::Fill => {
            let e = position.min(100) as f32 / 100.0;
            if rv > rp {
                let a = rp / rv;
                let x = (1.0 - a) * e;
                ((x, 0.0, x + a, 1.0), full)
            } else {
                let a = rv / rp;
                let y = (1.0 - a) * e;
                ((0.0, y, 1.0, y + a), full)
            }
        }
        Fit::Contain => {
            let k = (pw / vw).min(ph / vh);
            let (w, h) = ((vw * k).round() as i32, (vh * k).round() as i32);
            let (x, y) = ((screen.0 - w) / 2, (screen.1 - h) / 2);
            (whole, (x, y, x + w, y + h))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetKind {
    #[default]
    Clock,
    System,
    Music,
}

/// `x` and `y` go from 0 (left, top) to 100 (right, bottom). `size` is a %.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub kind: WidgetKind,
    pub x: u32,
    pub y: u32,
    pub size: u32,
}

impl Default for Widget {
    fn default() -> Self {
        Self { kind: WidgetKind::Clock, x: 100, y: 0, size: 100 }
    }
}

impl Widget {
    /// Position and size on a screen, and scale: 1 on a 1080p screen. The panel repeats this in `placeWidget`.
    pub fn place(&self, width: i32, height: i32) -> (i32, i32, i32, i32, f32) {
        let unit = width.min(height) as f32 / 1080.0;
        let k = unit * self.size.clamp(50, 200) as f32 / 100.0;
        let (w, h) = match self.kind {
            WidgetKind::Clock => (460.0, 176.0),
            WidgetKind::System => (300.0, 92.0),
            WidgetKind::Music => (420.0, 70.0),
        };
        let (w, h, margin) = ((w * k).round(), (h * k).round(), 64.0 * unit);
        let at = |free: f32, p: u32| (margin + (free - 2.0 * margin).max(0.0) * p.min(100) as f32 / 100.0).round() as i32;
        (at(width as f32 - w, self.x), at(height as f32 - h, self.y), w as i32, h as i32, k)
    }
}

/// The mouse as the scenes see it: `data[0]` is its position and recent speed; the rest, the places
/// it has been and how many seconds ago. The panel repeats this in panel/scenes.js.
pub struct Pointer {
    pub data: [[f32; 4]; 16],
    drop: f32,
}

impl Default for Pointer {
    fn default() -> Self {
        let mut data = [[0.0, 0.0, 100.0, 0.0]; 16];
        data[0][2] = 0.0;
        Self { data, drop: 0.0 }
    }
}

impl Pointer {
    /// Moves smoothly towards the mouse.
    pub fn step(&mut self, x: f32, y: f32, dt: f32) {
        let [px, py, speed, _] = self.data[0];
        let k = 1.0 - (-dt * 14.0).exp();
        let (nx, ny) = (px + (x - px) * k, py + (y - py) * k);
        let target = ((nx - px).hypot(ny - py) / dt.max(0.001)).min(1.0);
        self.data[0] = [nx, ny, speed + (target - speed) * (1.0 - (-dt * 5.0).exp()), 0.0];
        for m in &mut self.data[1..] {
            m[2] += dt;
        }
        self.drop += dt;
        if self.drop >= 0.11 && (nx - self.data[1][0]).hypot(ny - self.data[1][1]) > 0.012 {
            self.data.copy_within(1..15, 2);
            self.data[1] = [nx, ny, 0.0, 0.0];
            self.drop = 0.0;
        }
    }
}

/// Settings of one screen. `video` is a file name inside the library, or a scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSettings {
    pub id: String,
    pub video: Option<String>,
    pub fit: Fit,
    pub position: u32,
    pub speed: u32,
    pub enabled: bool,
    pub widgets: Vec<Widget>,
}

impl Default for ScreenSettings {
    fn default() -> Self {
        Self { id: String::new(), video: None, fit: Fit::Fill, position: 50, speed: 100, enabled: true, widgets: vec![] }
    }
}

/// Settings shared by every screen: when to pause and how to rotate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub game: bool,
    pub covered: bool,
    pub battery: bool,
    /// Minutes between wallpaper changes; 0 = never.
    pub rotate: u32,
    pub favorites: Vec<String>,
}

impl Default for General {
    fn default() -> Self {
        Self { game: true, covered: true, battery: true, rotate: 0, favorites: vec![] }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub screens: Vec<ScreenSettings>,
    pub general: General,
}

impl Config {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// Effective settings of each `(id, portrait)` screen, with a default wallpaper if it has none.
    pub fn resolve(&self, screens: &[(String, bool)], videos: &[String]) -> Vec<ScreenSettings> {
        let mut n = [0usize; 2];
        screens
            .iter()
            .map(|(id, portrait)| {
                let i = n[*portrait as usize];
                n[*portrait as usize] += 1;
                let mut a = self.screens.iter().find(|a| a.id == *id).cloned().unwrap_or_default();
                a.id = id.clone();
                a.speed = a.speed.clamp(25, 200);
                if !a.video.as_ref().is_some_and(|v| videos.contains(v) || scene(v).is_some()) {
                    a.video = default_video(videos, *portrait, i);
                }
                a
            })
            .collect()
    }

    /// Takes the new values without forgetting screens that are currently unplugged.
    pub fn merge(&mut self, new: Config) {
        self.general = new.general;
        self.screens.retain(|a| !new.screens.iter().any(|b| b.id == a.id));
        self.screens.extend(new.screens);
    }
}

/// A plain file name: never a path that escapes the library.
pub fn is_valid_name(n: &str) -> bool {
    !n.is_empty() && !n.starts_with('.') && !n.contains(['/', '\\', ':'])
}

/// `bytes=a-b` from a request, limited to `limit` bytes.
pub fn byte_range(header: &str, total: u64, limit: u64) -> Option<(u64, u64)> {
    let (a, b) = header.strip_prefix("bytes=")?.split_once('-')?;
    let a: u64 = a.trim().parse().ok()?;
    let b = b.trim().parse().unwrap_or(u64::MAX);
    if a >= total || b < a {
        return None;
    }
    Some((a, b.min(total - 1).min(a + limit - 1)))
}

/// `scene:name/palette` → (name, palette)
pub fn scene(v: &str) -> Option<(&str, &str)> {
    v.strip_prefix("scene:")?.split_once('/')
}

/// The favorite after `current`, skipping the ones that no longer exist.
pub fn next_favorite(favorites: &[String], videos: &[String], current: Option<&str>) -> Option<String> {
    let f: Vec<_> = favorites.iter().filter(|v| scene(v).is_some() || videos.contains(v)).collect();
    let i = f.iter().position(|v| Some(v.as_str()) == current).map_or(0, |i| i + 1);
    f.get(i % f.len().max(1)).filter(|v| Some(v.as_str()) != current).map(|v| v.to_string())
}

/// Default wallpaper: videos with "vertical" in their name go to portrait screens.
pub fn default_video(videos: &[String], portrait: bool, n: usize) -> Option<String> {
    if videos.is_empty() {
        let e = if portrait { "scene:city/sunset" } else { ["scene:grid/neon", "scene:aurora/abyss"][n % 2] };
        return Some(e.into());
    }
    let c: Vec<_> = videos.iter().filter(|v| v.to_lowercase().contains("vertical") == portrait).collect();
    if c.is_empty() {
        videos.first().cloned()
    } else {
        Some(c[n % c.len()].clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covering_a_screen() {
        let p = Rect { x: 0, y: 0, x2: 1920, y2: 1080 };
        assert!(Rect { x: -8, y: -8, x2: 1928, y2: 1088 }.covers(&p));
        assert!(!Rect { x: 363, y: 80, x2: 1557, y2: 999 }.covers(&p));
        assert!(Rect { x: 1920, y: 0, x2: 2820, y2: 1440 }.portrait());
    }

    #[test]
    fn fill_keeps_proportions_and_position() {
        let (o, d) = place(Fit::Fill, 50, (1920, 1080), (900, 1440));
        assert_eq!(d, (0, 0, 900, 1440));
        assert!(((o.2 - o.0) * 1920.0 / 1080.0 - 900.0 / 1440.0).abs() < 0.001);
        assert!((o.0 - (1.0 - o.2)).abs() < 0.001);
        assert_eq!(place(Fit::Fill, 0, (1920, 1080), (900, 1440)).0 .0, 0.0);
        assert!((place(Fit::Fill, 100, (1920, 1080), (900, 1440)).0 .2 - 1.0).abs() < 0.001);
    }

    #[test]
    fn contain_leaves_bars() {
        let (o, d) = place(Fit::Contain, 50, (1920, 1080), (900, 1440));
        assert_eq!(o, (0.0, 0.0, 1.0, 1.0));
        assert_eq!(d, (0, 467, 900, 973));
    }

    #[test]
    fn configuration() {
        let videos = ["a.mp4", "b.mp4", "c-vertical.mp4"].map(String::from);
        let p = [("D1".to_string(), false), ("D2".to_string(), false), ("D3".to_string(), true)];
        let mut c = Config::parse("this is not json");
        let r = c.resolve(&p, &videos);
        let v: Vec<_> = r.iter().map(|a| a.video.as_deref().unwrap()).collect();
        assert_eq!(v, ["a.mp4", "b.mp4", "c-vertical.mp4"]);
        c.merge(Config { screens: r, ..Default::default() });
        // The panel sends extra fields, which are ignored. D1 and D2 are kept.
        let json = r#"{"screens":[{"id":"D3","video":"a.mp4","fit":"contain","x":5}],"general":{"game":false,"autostart":true}}"#;
        c.merge(Config::parse(json));
        assert_eq!(c.screens.len(), 3);
        assert!(!c.general.game && c.general.battery);
        assert_eq!(c.resolve(&p, &videos)[2].fit, Fit::Contain);
        assert_eq!(Config::parse(&serde_json::to_string(&c).unwrap()), c);
    }

    #[test]
    fn rotation_and_scenes() {
        let f = ["scene:lava/gold", "deleted.mp4", "a.mp4"].map(String::from);
        let v = ["a.mp4".to_string()];
        assert_eq!(next_favorite(&f, &v, Some("scene:lava/gold")).as_deref(), Some("a.mp4"));
        assert_eq!(next_favorite(&f, &v, Some("a.mp4")).as_deref(), Some("scene:lava/gold"));
        assert_eq!(next_favorite(&f, &v, None).as_deref(), Some("scene:lava/gold"));
        assert_eq!(next_favorite(&f[..1], &v, Some("scene:lava/gold")), None);
        assert_eq!(next_favorite(&[], &v, None), None);
        assert_eq!(scene("scene:lava/gold"), Some(("lava", "gold")));
        assert_eq!(default_video(&[], true, 0).as_deref(), Some("scene:city/sunset"));
    }

    #[test]
    fn widgets_stay_inside_the_screen() {
        for (w, h) in [(1920, 1080), (900, 1440)] {
            for kind in [WidgetKind::Clock, WidgetKind::System, WidgetKind::Music] {
                for (x, y, size) in [(0, 0, 100), (100, 100, 100), (50, 50, 200), (999, 999, 999)] {
                    let (px, py, pw, ph, k) = Widget { kind, x, y, size }.place(w, h);
                    assert!(px >= 0 && py >= 0 && px + pw <= w + 60 && py + ph <= h && k > 0.0);
                }
            }
        }
        assert_eq!(Widget::default().place(1920, 1080), (1396, 64, 460, 176, 1.0));
        let c = Config::parse(r#"{"screens":[{"id":"D1","widgets":[{"kind":"music","x":10}]}]}"#);
        assert_eq!(c.screens[0].widgets, [Widget { kind: WidgetKind::Music, x: 10, y: 0, size: 100 }]);
    }

    #[test]
    fn pointer_follows_and_leaves_a_trail() {
        let mut p = Pointer::default();
        for i in 0..60 {
            p.step(i as f32 / 60.0, 0.2, 1.0 / 30.0);
        }
        assert!((p.data[0][0] - 1.0).abs() < 0.1 && p.data[0][2] > 0.1);
        assert!(p.data[1][2] < p.data[2][2] && p.data[1][0] > p.data[2][0]);
        for _ in 0..120 {
            p.step(1.0, 0.2, 1.0 / 30.0);
        }
        assert!(p.data[0][2] < 0.01 && p.data[1][2] > 1.6);
    }

    #[test]
    fn requests() {
        assert_eq!(byte_range("bytes=0-", 100, 40), Some((0, 39)));
        assert_eq!(byte_range("bytes=90-500", 100, 40), Some((90, 99)));
        assert_eq!(byte_range("bytes=100-", 100, 40), None);
        assert!(is_valid_name("a b.mp4") && !is_valid_name("..") && !is_valid_name("x\\y.mp4"));
    }
}
