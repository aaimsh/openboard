use gpui_kit::{AppContext, Bounds, WindowBounds, WindowOptions, px, size};
use ob_app::app::OpenBoard;
use ob_app::views::actions::{self, Quit};
use ob_app::{net, text};

fn main() {
    gpui_kit::application().with_assets(ob_app::icons::AppAssets).run(|cx| {
        gpui_kit::init(cx);
        text::init(cx);
        net::runtime::init(cx);
        actions::bind_keys(cx);
        actions::set_menus(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            app_id: Some("online.openboard".into()),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| OpenBoard::new(window, cx)))
            .expect("open the window");
        cx.activate(true);
    });
}
