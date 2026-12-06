// A windowed program on Windows: no console window behind it (debug builds keep one for logs).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui_kit::{AppContext, Bounds, QuitMode, WindowBounds, WindowOptions, px, size};
use ob_app::app::OpenBoard;
use ob_app::views::actions::{self, Quit};
use ob_app::{net, text};

fn main() {
    // Closing the window quits, as in the Mac app (applicationShouldTerminateAfterLastWindowClosed).
    gpui_kit::application().with_assets(ob_app::icons::AppAssets).with_quit_mode(QuitMode::LastWindowClosed).run(
        |cx| {
            gpui_kit::init(cx);
            text::init(cx);
            net::runtime::init(cx);
            actions::bind_keys(cx);
            actions::set_menus(cx);
            // The signed-in window saves first (its shell takes Quit when it is the active window,
            // and this when none is); on the sign-in screen it quits at once.
            cx.on_action(|_: &Quit, cx| ob_app::app::quit(cx));
            let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some("online.openboard".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| OpenBoard::new(window, cx)))
                .expect("open the window");
            cx.activate(true);
        },
    );
}
