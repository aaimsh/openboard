//! A Tokio runtime kept in a GPUI global. Network work runs there; its results come back to the
//! UI thread through one channel per call and are applied inside a GPUI update.
use std::future::Future;

use gpui_kit::{App, Global};

pub struct Tokio(pub tokio::runtime::Runtime);

impl Global for Tokio {}

pub fn init(cx: &mut App) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("ob-net")
        .enable_all()
        .build()
        .expect("start the network runtime");
    cx.set_global(Tokio(rt));
}

pub fn handle(cx: &App) -> tokio::runtime::Handle {
    cx.global::<Tokio>().0.handle().clone()
}

/// Runs `work` on the network runtime, then `then` with its result on the UI thread.
pub fn spawn<T, F>(cx: &mut App, work: F, then: impl FnOnce(T, &mut App) + 'static)
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    let (tx, rx) = futures_channel::oneshot::channel();
    handle(cx).spawn(async move {
        let _ = tx.send(work.await);
    });
    cx.spawn(async move |cx| {
        if let Ok(value) = rx.await {
            cx.update(|cx| then(value, cx));
        }
    })
    .detach();
}
