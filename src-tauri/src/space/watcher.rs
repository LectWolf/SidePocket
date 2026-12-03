use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub struct DirWatcherManager {
    inner: Mutex<WatcherState>,
    app_handle: Arc<OnceLock<AppHandle>>,
}

struct WatcherState {
    watcher: Option<RecommendedWatcher>,
    watched: HashSet<PathBuf>,
}

impl DirWatcherManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<()>();
        let app_handle = Arc::new(OnceLock::<AppHandle>::new());
        let app_ref = Arc::clone(&app_handle);

        let watcher = RecommendedWatcher::new(
            move |res: Result<notify::Event, notify::Error>| {
                if let Ok(ev) = res {
                    if matches!(
                        ev.kind,
                        EventKind::Create(_)
                            | EventKind::Modify(_)
                            | EventKind::Remove(_)
                            | EventKind::Any
                    ) {
                        let _ = tx.send(());
                    }
                }
            },
            Config::default(),
        )
        .ok();

        thread::spawn(move || {
            let debounce = Duration::from_millis(180);
            while rx.recv().is_ok() {
                let mut deadline = Instant::now() + debounce;
                while let Ok(()) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    deadline = Instant::now() + debounce;
                }
                if let Some(app) = app_ref.get() {
                    let _ = app.emit("space:dir-changed", ());
                }
            }
        });

        Self {
            inner: Mutex::new(WatcherState {
                watcher,
                watched: HashSet::new(),
            }),
            app_handle,
        }
    }

    pub fn attach_app(&self, app: AppHandle) {
        let _ = self.app_handle.set(app);
    }

    pub fn sync_dirs(&self, dirs: Vec<PathBuf>) {
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        let target: HashSet<PathBuf> = dirs
            .into_iter()
            .filter(|d| d.exists() && d.is_dir())
            .collect();

        let to_unwatch: Vec<PathBuf> = state.watched.difference(&target).cloned().collect();
        let to_watch: Vec<PathBuf> = target.difference(&state.watched).cloned().collect();

        let WatcherState { watcher, watched } = &mut *state;
        if let Some(watcher) = watcher.as_mut() {
            for p in to_unwatch {
                let _ = watcher.unwatch(&p);
                watched.remove(&p);
            }
            for p in to_watch {
                if watcher.watch(&p, RecursiveMode::NonRecursive).is_ok() {
                    watched.insert(p);
                }
            }
        }
    }
}
