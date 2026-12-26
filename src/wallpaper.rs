//! One screen's wallpaper, a looping video or a scene, drawn by the GPU behind the icons.
use crate::scenes::Scene;
use crate::logic::{place, scene, Pointer, Rect, ScreenSettings};
use crate::system::{cursor, progman, window_rect, Screen};
use std::path::PathBuf;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{implement, w, Interface, Result, BSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// After this long paused, the decoder and its memory are released.
const RELEASE_AFTER: Duration = Duration::from_secs(8);

const BLACK: MFARGB = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };

#[implement(IMFMediaEngineNotify)]
struct Events;
impl IMFMediaEngineNotify_Impl for Events_Impl {
    fn EventNotify(&self, _: u32, _: usize, _: u32) -> Result<()> {
        Ok(())
    }
}

/// GPU resources shared by every screen.
pub struct Gpu {
    d3d: ID3D11Device,
    factory: IDXGIFactory2,
    manager: IMFDXGIDeviceManager,
    engines: IMFMediaEngineClassFactory,
}

impl Gpu {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut d = None;
            // The default adapter is the one driving the screens (the integrated one on a hybrid laptop).
            // WARP renders on the CPU: it is only used when there is no GPU at all.
            let mut create = |kind, extra| {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | extra,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d),
                    None,
                    None,
                )
            };
            create(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
                .or_else(|_| create(D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0)))?;
            let d3d: ID3D11Device = d.ok_or(E_FAIL)?;
            let _ = d3d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(TRUE);
            let factory = d3d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let (mut token, mut g) = (0u32, None);
            MFCreateDXGIDeviceManager(&mut token, &mut g)?;
            let manager: IMFDXGIDeviceManager = g.ok_or(E_FAIL)?;
            manager.ResetDevice(&d3d, token)?;
            let engines =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            Ok(Self { d3d, factory, manager, engines })
        }
    }

    pub fn lost(&self) -> bool {
        unsafe { self.d3d.GetDeviceRemovedReason().is_err() }
    }

    fn engine(&self, video: &Path) -> Result<IMFMediaEngine> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 3)?;
            let a: IMFAttributes = a.ok_or(E_FAIL)?;
            let notices: IMFMediaEngineNotify = Events.into();
            a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notices)?;
            a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &self.manager)?;
            a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let m = self.engines.CreateInstance(0, &a)?;
            m.SetMuted(TRUE)?;
            m.SetLoop(TRUE)?;
            m.SetSource(&BSTR::from(video.to_string_lossy().as_ref()))?;
            Ok(m)
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, wp, lp)
}

/// Prepares the desktop and returns (parent window, icons window).
unsafe fn desktop_layer() -> (HWND, HWND) {
    let p = progman();
    SendMessageTimeoutW(p, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
    let icons = FindWindowExW(p, None, w!("SHELLDLL_DefView"), PCWSTR::null()).unwrap_or_default();
    if !icons.is_invalid() {
        return (p, icons);
    }
    // Before Windows 24H2 the icons live in one WorkerW and the wallpaper in the next.
    let mut w = HWND::default();
    while let Ok(s) = FindWindowExW(None, w, w!("WorkerW"), PCWSTR::null()) {
        if s.is_invalid() {
            break;
        }
        if FindWindowExW(s, None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok_and(|h| !h.is_invalid()) {
            if let Ok(f) = FindWindowExW(None, s, w!("WorkerW"), PCWSTR::null()) {
                return (f, HWND::default());
            }
        }
        w = s;
    }
    (p, HWND::default())
}

/// Creates a hidden window that covers `area` right below the desktop icons.
pub unsafe fn layer(area: Rect) -> Result<HWND> {
    let (parent, _) = desktop_layer();
    let origin = window_rect(parent);
    let z = area;
    // Black until the first frame arrives. Registering it again does nothing.
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: GetModuleHandleW(None)?.into(),
        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
        lpszClassName: w!("AnimatedWallpapersWindow"),
        ..Default::default()
    };
    RegisterClassW(&class);
    let window = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        class.lpszClassName,
        w!("Animated wallpaper"),
        WS_CHILD | WS_DISABLED,
        z.x - origin.x,
        z.y - origin.y,
        z.width(),
        z.height(),
        parent,
        None,
        GetModuleHandleW(None)?,
        None,
    )?;
    raise(window);
    Ok(window)
}

/// Puts a window right below the icons, above every other layer.
pub unsafe fn raise(window: HWND) {
    let (_, icons) = desktop_layer();
    let _ = SetWindowPos(window, icons, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

pub struct Wallpaper {
    pub screen: Screen,
    pub settings: ScreenSettings,
    pub video: PathBuf,
    window: HWND,
    swapchain: IDXGISwapChain1,
    engine: Option<IMFMediaEngine>,
    scene: Option<Scene>,
    clock: f64,
    pointer: Pointer,
    last_frame: Instant,
    last: i64,
    resume_at: f64,
    paused_at: Option<Instant>,
}

impl Wallpaper {
    pub fn new(g: &Gpu, screen: Screen, settings: ScreenSettings, video: PathBuf) -> Result<Self> {
        let e = match video.to_str().and_then(scene) {
            Some((id, palette)) => Some(Scene::new(&g.d3d, id, palette)?),
            None => None,
        };
        unsafe {
            let z = screen.area;
            let window = layer(z)?;
            let (w, h) = e.as_ref().map_or((z.width(), z.height()), |e| e.size(z.width(), z.height()));
            let create = || -> Result<IDXGISwapChain1> {
                SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
                let d = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w as u32,
                    Height: h as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 1,
                    // The copy model keeps the last frame on screen after the decoder is released.
                    SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                    ..Default::default()
                };
                g.factory.CreateSwapChainForHwnd(&g.d3d, window, &d, None, None)
            };
            let swapchain = match create() {
                Ok(c) => c,
                Err(e) => {
                    let _ = DestroyWindow(window);
                    return Err(e);
                }
            };
            Ok(Self {
                screen,
                settings,
                video,
                window,
                swapchain,
                engine: None,
                scene: e,
                clock: 14.0,
                pointer: Pointer::default(),
                last_frame: Instant::now(),
                last: -1,
                resume_at: 0.0,
                paused_at: None,
            })
        }
    }

    pub fn alive(&self) -> bool {
        unsafe { IsWindow(self.window).as_bool() }
    }

    pub fn animated(&self) -> bool {
        self.paused_at.is_none() && (self.engine.is_some() || self.scene.is_some())
    }

    pub fn set_paused(&mut self, g: &Gpu, pause: bool) -> Result<()> {
        unsafe {
            if pause {
                match (self.paused_at, &self.engine) {
                    (None, m) => {
                        if let Some(m) = m {
                            m.Pause()?;
                        }
                        self.paused_at = Some(Instant::now());
                    }
                    (Some(t), Some(_)) if t.elapsed() > RELEASE_AFTER => self.release(),
                    _ => {}
                }
            } else if self.scene.is_some() {
                self.paused_at = None;
            } else if self.engine.is_none() {
                let m = g.engine(&self.video)?;
                self.apply_speed(&m);
                m.Play()?;
                self.engine = Some(m);
                self.last = -1;
                self.paused_at = None;
            } else if self.paused_at.take().is_some() {
                if let Some(m) = &self.engine {
                    m.Play()?;
                }
            }
        }
        Ok(())
    }

    unsafe fn apply_speed(&self, m: &IMFMediaEngine) {
        let v = self.settings.speed as f64 / 100.0;
        let _ = m.SetDefaultPlaybackRate(v);
        let _ = m.SetPlaybackRate(v);
    }

    /// Changes fit, position and speed without restarting the video.
    pub fn update(&mut self, a: ScreenSettings) {
        self.settings = a;
        if let Some(m) = &self.engine {
            unsafe { self.apply_speed(m) };
        }
    }

    fn release(&mut self) {
        if let Some(m) = self.engine.take() {
            unsafe {
                self.resume_at = m.GetCurrentTime();
                let _ = m.Shutdown();
            }
        }
    }

    /// Media Foundation error code if the video cannot be opened.
    pub fn error(&self) -> Option<u16> {
        unsafe { self.engine.as_ref()?.GetError().ok().map(|e| e.GetErrorCode()).filter(|c| *c != 0) }
    }

    /// Draws the current frame, only if it is new.
    pub fn draw(&mut self, g: &Gpu) -> Result<()> {
        if let Some(e) = &self.scene {
            let dt = self.last_frame.elapsed().as_secs_f64();
            if dt < 0.030 {
                return Ok(());
            }
            self.last_frame = Instant::now();
            // Resumes where it was after a pause. Restarts every two hours to keep float precision.
            self.clock = (self.clock + dt.min(0.1) * self.settings.speed as f64 / 100.0) % 7200.0;
            let z = self.screen.area;
            if e.reactive {
                let ((x, y), side) = (cursor(), z.width().min(z.height()) as f32);
                let (x, y) = ((x - z.x) as f32 - z.width() as f32 / 2.0, z.height() as f32 / 2.0 - (y - z.y) as f32);
                self.pointer.step(x / side, y / side, dt.min(0.1) as f32);
            }
            unsafe {
                e.draw(&g.d3d, &self.swapchain.GetBuffer(0)?, e.size(z.width(), z.height()), self.clock, &self.pointer)?;
                self.swapchain.Present(0, DXGI_PRESENT(0)).ok()?;
                if self.last < 0 {
                    self.last = 0;
                    let _ = ShowWindow(self.window, SW_SHOWNA);
                }
            }
            return Ok(());
        }
        let Some(m) = &self.engine else { return Ok(()) };
        unsafe {
            if m.GetReadyState() < MF_MEDIA_ENGINE_READY_HAVE_CURRENT_DATA.0 as u16 {
                return Ok(());
            }
            if self.resume_at > 0.0 {
                // Continues where it was before its memory was released.
                let _ = m.SetCurrentTime(std::mem::take(&mut self.resume_at));
                return Ok(());
            }
            let Ok(t) = m.OnVideoStreamTick() else { return Ok(()) };
            if t == self.last {
                return Ok(());
            }
            let (mut w, mut h) = (0u32, 0u32);
            m.GetNativeVideoSize(Some(&mut w), Some(&mut h))?;
            let (pw, ph) = (self.screen.area.width(), self.screen.area.height());
            let ((l, a, r, b), z) = place(self.settings.fit, self.settings.position, (w, h), (pw, ph));
            let source = MFVideoNormalizedRect { left: l, top: a, right: r, bottom: b };
            let target = RECT { left: z.0, top: z.1, right: z.2, bottom: z.3 };
            let canvas: ID3D11Texture2D = self.swapchain.GetBuffer(0)?;
            m.TransferVideoFrame(&canvas, Some(&source), &target, Some(&BLACK))?;
            self.swapchain.Present(0, DXGI_PRESENT(0)).ok()?;
            if self.last < 0 {
                let _ = ShowWindow(self.window, SW_SHOWNA);
            }
            self.last = t;
        }
        Ok(())
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.release();
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}
