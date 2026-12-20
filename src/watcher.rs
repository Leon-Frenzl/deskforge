use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Starts a background file watcher on `widgets_root` and invokes `on_change`
/// debounced whenever `widget.toml` or `index.html` files are created, modified, or removed.
pub fn start_widgets_watcher<F>(widgets_root: PathBuf, on_change: F) -> Result<RecommendedWatcher, String>
where
    F: Fn() + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<notify::Result<Event>>();

    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })
    .map_err(|e| e.to_string())?;

    watcher
        .watch(&widgets_root, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;

    std::thread::spawn(move || {
        let mut last_trigger = Instant::now() - Duration::from_secs(10);
        let debounce = Duration::from_millis(250);

        while let Ok(res) = rx.recv() {
            if let Ok(event) = res {
                let relevant = event.paths.iter().any(|p| {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    // Ignore data.json writes from widget storage to avoid reload loops
                    name != "data.json"
                });
                if !relevant {
                    continue;
                }

                // Drain burst events briefly
                while rx.recv_timeout(Duration::from_millis(80)).is_ok() {}

                if last_trigger.elapsed() >= debounce {
                    last_trigger = Instant::now();
                    on_change();
                }
            }
        }
    });

    Ok(watcher)
}
