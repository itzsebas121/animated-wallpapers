# Animated Wallpapers

Lightweight animated wallpapers for Windows 11, one per screen.

- 240 built-in wallpapers: 20 scenes drawn in real time by the GPU, in 12 palettes. Six of them react to the mouse.
- Widgets for each screen: clock, CPU and RAM, and the music playing. Drag them on the panel to place them, and
  choose their font, color, size, opacity and format.
- A dock with your apps, on any edge of any screen: size, color, zoom under the mouse, names, automatic hiding.
- See-through Windows taskbar.
- Your own videos, decoded by the GPU with Media Foundation.
- A panel with a map of your screens, a library, favorites and per-screen settings.
- Automatic rotation between favorites.
- Pauses while you play in full screen, on battery, or when a window covers the screen. After 8 seconds
  paused, the video decoder and its memory are released.
- English and Spanish interface, following the language of Windows.

## Install

GitHub builds every change. Download `AnimatedWallpapers` from the latest **Actions** run and open
`AnimatedWallpapers-Setup.exe`. It needs no administrator rights. It is not signed, so Windows may warn about
an unknown publisher. Uninstall it from Settings → Apps.

## Your videos

Add them from the panel or copy them to `Videos\Animated Wallpapers`. Use H.264 MP4, 4:2:0 color and 30 fps.
Files with "vertical" in their name go to portrait screens by default.

## Dock and taskbar

Both are off until you turn them on in **Dock and taskbar**. A click opens an app or brings its window forward,
and minimizes it if it was already in front; a middle click opens another window; a right click opens the panel.
The dock slides away while a window covers its screen (touch the edge with the mouse to bring it back) and
disappears while something is in full screen there.

Windows 11 has no setting for a transparent taskbar. The app lowers the opacity of the whole bar, so its icons
fade too, and puts it back when it closes. Nothing is injected into the Explorer.

To mark the apps that are open, the dock asks Windows which program each visible window belongs to. It does not
do it while a game is in full screen, nor at all if **Mark open apps** is off.

## Adding a scene

1. Write a `vec3 name(vec2 p, float t)` function in `assets/scenes.txt`, using the colors `C0` to `C3`.
2. Add it to `assets/scenes.json` with its name, its title, its drawing resolution in % (lower it for heavy
   scenes) and whether it reacts to the mouse (array `M`). New palettes go in the same file.
3. Add the Spanish title to `panel/i18n.js`.

The code must be valid as both GLSL (panel) and HLSL (desktop): for example, no single-value `vec3(1.0)`.
`cargo test` compiles every scene.

## Code

| File | What it does |
|---|---|
| `src/logic.rs` | Pure rules and their tests |
| `src/system.rs` | Screens, windows covering the desktop, taskbar, power |
| `src/wallpaper.rs` | Draws videos and scenes behind the icons |
| `src/scenes.rs` | Real-time scenes |
| `src/widgets.rs` | Clock, system and music widgets |
| `src/dock.rs`, `src/apps.rs` | Dock, and the installed apps with their icons and windows |
| `src/canvas.rs` | Text and shapes on transparent windows |
| `src/library.rs` | Video folder and saved configuration |
| `src/tray.rs` | Notification area icon |
| `src/panel.rs`, `panel/` | Settings window (WebView2, separate process) |
| `src/installer.rs` | Install, uninstall and start with Windows |
| `src/i18n.rs`, `panel/i18n.js` | English and Spanish text |
| `tests/visual.ps1` | Screenshots of the app running on GitHub |
