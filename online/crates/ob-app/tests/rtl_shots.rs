//! Screenshots of the Arabic corpus through the wrappers and the patched fields, rendered by the
//! platform's headless renderer (wgpu on Linux, Metal on macOS; Windows has none in this GPUI).
//! Run with `cargo test -p ob-app --test rtl_shots -- --ignored`. Images go to `OB_RTL_SHOTS`
//! (default `target/rtl-shots`). D5 is checked on the pixels.
mod common;

use std::sync::Arc;

use gpui_kit::{AppContext, HeadlessAppContext, base::Root, px, size};
use ob_app::lab::RtlLab;

fn shots_dir() -> std::path::PathBuf {
    std::env::var_os("OB_RTL_SHOTS")
        .map(Into::into)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/rtl-shots"))
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn corpus_screenshot_and_d5_styles_in_rtl_rows() {
    if cfg!(target_os = "windows") {
        // This GPUI has no headless renderer on Windows; D5 there is the manual check.
        eprintln!("skipped: no headless renderer on Windows");
        return;
    }
    let text_system = common::platform_text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(ob_app::icons::AppAssets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        ob_app::text::init(cx);
    });
    let window = cx
        .open_window(size(px(1100.), px(760.)), move |window, cx| {
            let lab = cx.new(|cx| RtlLab::new(window, cx));
            cx.new(|cx| Root::new(lab, window, cx))
        })
        .expect("window");
    cx.run_until_parked();

    let image = cx.capture_screenshot(window.into()).expect("screenshot (is a renderer available?)");
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("corpus-{}.png", std::env::consts::OS));
    image.save(&path).unwrap();
    eprintln!("saved {}", path.display());

    // D5: the only link in the lab sits inside an Arabic paragraph of the Markdown view. Its
    // letters must come out in the link color; before the paint fix a multi-style RTL row painted
    // in one color.
    let mut blue = 0;
    for p in image.pixels() {
        let (r, g, b) = (p.0[0] as i32, p.0[1] as i32, p.0[2] as i32);
        if b > r + 60 && b > g + 20 {
            blue += 1;
        }
    }
    assert!(blue > 40, "the link inside the Arabic paragraph is drawn in the link color ({blue} blue pixels)");
}
