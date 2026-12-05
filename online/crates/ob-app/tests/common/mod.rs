//! A GPUI test context on the platform's real text system with the bundled font, so shaping,
//! caret and hit-testing are the ones users get. GPUI's default test context uses a dummy text
//! system that cannot show any of this.
#![allow(dead_code)]
pub mod screen;

use std::borrow::Cow;
use std::sync::Arc;

use gpui_kit::{
    App, Bounds, Entity, Pixels, PlatformTextSystem, Point, Render, Size, TestAppContext, TestDispatcher, Window,
    WindowBounds, WindowHandle, WindowOptions, base::Root,
};

pub const FONT: &str = "IBM Plex Sans Arabic";

/// The text system users get, without the rest of the platform where that is possible.
/// - macOS: the platform itself may only be built on the main thread, which test threads are
///   not, so build its text system (Core Text) directly.
/// - Windows: the headless platform has no text system at all (glyphs come out as zeros), so
///   build the windowed one; it is cached per test thread.
/// - Linux: the headless platform carries the real text system.
pub fn platform_text_system() -> Arc<dyn PlatformTextSystem> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(gpui_apple::AppleTextSystem::new())
    }
    #[cfg(target_os = "windows")]
    {
        thread_local! {
            static TEXT_SYSTEM: Arc<dyn PlatformTextSystem> =
                gpui_kit::platform::current_platform(false).text_system();
        }
        TEXT_SYSTEM.with(Arc::clone)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        gpui_kit::platform::current_platform(true).text_system()
    }
}

pub fn real_text_cx() -> TestAppContext {
    let text_system = platform_text_system();
    let cx = TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text_system);
    cx.text_system().add_fonts(ob_app::text::fonts::bundled().into_iter().map(Cow::Borrowed).collect()).unwrap();
    cx
}

pub fn open_window<V: Render>(
    cx: &mut TestAppContext,
    size: Size<Pixels>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> (WindowHandle<Root>, Entity<V>) {
    cx.update(|cx| {
        let bounds = Bounds { origin: Point::default(), size };
        let (window, content) = gpui_kit::open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            cx,
            build,
        )
        .expect("open test window");
        (window.downcast::<Root>().expect("Base Root"), content)
    })
}
