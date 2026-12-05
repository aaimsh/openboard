//! A GPUI test context on the platform's real text system with the bundled font, so shaping,
//! caret and hit-testing are the ones users get. GPUI's default test context uses a dummy text
//! system that cannot show any of this.
#![allow(dead_code)]
use std::borrow::Cow;

use gpui_kit::{
    App, Bounds, Entity, Pixels, Point, Render, Size, TestAppContext, TestDispatcher, Window, WindowBounds,
    WindowHandle, WindowOptions, base::Root,
};

pub const FONT: &str = "IBM Plex Sans Arabic";

pub fn real_text_cx() -> TestAppContext {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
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
