//! The Arabic lab app. Run it on a Mac and a PC and go through `docs/rtl-spike.md`'s checklist.
use gpui_kit::{AppContext, Bounds, WindowBounds, WindowOptions, base::Root, px, size};
use ob_app::lab::RtlLab;

fn main() {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx| {
        gpui_kit::init(cx);
        ob_app::text::init(cx);
        let bounds = Bounds::centered(None, size(px(1100.), px(760.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| {
                let lab = cx.new(|cx| RtlLab::new(window, cx));
                cx.new(|cx| Root::new(lab, window, cx))
            },
        )
        .expect("open the lab window");
        cx.activate(true);
    });
}
