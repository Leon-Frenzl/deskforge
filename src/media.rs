use serde::Serialize;
use std::sync::{Arc, Mutex, mpsc};

#[derive(Debug, Clone, Serialize, Default)]
pub struct MediaSnapshot {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: String,
    pub app_id: String,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub thumbnail_data_url: Option<String>,
}

#[derive(Debug)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    Seek(f64),
}

pub struct MediaService {
    latest: Arc<Mutex<MediaSnapshot>>,
    cmd_tx: mpsc::Sender<MediaCommand>,
}

pub type SharedMediaService = Arc<MediaService>;

impl MediaService {
    pub fn start_with_notify<F>(on_change: F) -> SharedMediaService
    where
        F: Fn(MediaSnapshot) + Send + Sync + 'static,
    {
        let latest = Arc::new(Mutex::new(MediaSnapshot::default()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<MediaCommand>();

        #[cfg(windows)]
        {
            let latest_bg = latest.clone();
            std::thread::spawn(move || {
                run_smtc_loop(latest_bg, cmd_rx, on_change);
            });
        }
        #[cfg(not(windows))]
        {
            let _ = (cmd_rx, on_change);
        }

        Arc::new(Self { latest, cmd_tx })
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        self.latest.lock().unwrap().clone()
    }

    pub fn send(&self, action: &str) -> Result<(), String> {
        let cmd = match action {
            "toggle" | "playPause" => MediaCommand::TogglePlayPause,
            "next" => MediaCommand::Next,
            "previous" | "prev" => MediaCommand::Previous,
            _ => return Err(format!("Unknown media action '{}'", action)),
        };
        self.cmd_tx
            .send(cmd)
            .map_err(|_| "Media service unavailable".to_string())
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        self.cmd_tx
            .send(MediaCommand::Seek(seconds.max(0.0)))
            .map_err(|_| "Media service unavailable".to_string())
    }
}

#[cfg(windows)]
fn send_virtual_media_key(vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        SendInput, VIRTUAL_KEY,
    };

    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: KEYEVENTF_EXTENDEDKEY,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        let _ = SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(windows)]
fn execute_media_command(
    manager: &Option<windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager>,
    cmd: MediaCommand,
) {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    };

    let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());

    match cmd {
        MediaCommand::TogglePlayPause => {
            let mut handled = false;
            if let Some(ref s) = session {
                let is_playing = s
                    .GetPlaybackInfo()
                    .and_then(|i| i.PlaybackStatus())
                    .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                    .unwrap_or(false);

                let res = if is_playing {
                    s.TryPauseAsync().and_then(|op| op.get()).unwrap_or(false)
                } else {
                    s.TryPlayAsync().and_then(|op| op.get()).unwrap_or(false)
                };
                if res {
                    handled = true;
                } else if s
                    .TryTogglePlayPauseAsync()
                    .and_then(|op| op.get())
                    .unwrap_or(false)
                {
                    handled = true;
                }
            }
            if !handled {
                send_virtual_media_key(VK_MEDIA_PLAY_PAUSE.0);
            }
        }
        MediaCommand::Next => {
            let handled = session
                .as_ref()
                .and_then(|s| s.TrySkipNextAsync().and_then(|op| op.get()).ok())
                .unwrap_or(false);
            if !handled {
                send_virtual_media_key(VK_MEDIA_NEXT_TRACK.0);
            }
        }
        MediaCommand::Previous => {
            let handled = session
                .as_ref()
                .and_then(|s| s.TrySkipPreviousAsync().and_then(|op| op.get()).ok())
                .unwrap_or(false);
            if !handled {
                send_virtual_media_key(VK_MEDIA_PREV_TRACK.0);
            }
        }
        MediaCommand::Seek(secs) => {
            if let Some(ref s) = session {
                let ticks = (secs.max(0.0) * 10_000_000.0) as i64;
                let _ = s.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.get());
            }
        }
    }
}

#[cfg(windows)]
fn run_smtc_loop<F>(
    latest: Arc<Mutex<MediaSnapshot>>,
    cmd_rx: mpsc::Receiver<MediaCommand>,
    on_change: F,
) where
    F: Fn(MediaSnapshot) + Send + Sync + 'static,
{
    use base64::Engine;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::DataReader;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut manager: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
    let mut cached_thumb_key = String::new();
    let mut cached_thumb_url: Option<String> = None;
    // Fallback local clock when SMTC reports valid duration but stale position
    let mut last_track_key = String::new();
    let mut last_raw_pos = 0.0f64;
    let mut last_pos_instant = Instant::now();
    let mut last_pushed_sig = String::new();
    let mut last_pushed_pos = 0.0f64;
    let mut last_pushed_at = Instant::now();

    loop {
        if manager.is_none() {
            manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.get().ok());
        }

        while let Ok(cmd) = cmd_rx.try_recv() {
            execute_media_command(&manager, cmd);
        }

        let snap = if let Some(ref mgr) = manager {
            match mgr.GetCurrentSession() {
                Ok(session) => {
                    let app_id = session
                        .SourceAppUserModelId()
                        .map(|s| s.to_string_lossy())
                        .unwrap_or_default();

                    let status = session
                        .GetPlaybackInfo()
                        .and_then(|info| info.PlaybackStatus())
                        .map(|st| match st {
                            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                                "Playing"
                            }
                            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                                "Paused"
                            }
                            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => {
                                "Stopped"
                            }
                            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => {
                                "Changing"
                            }
                            _ => "Idle",
                        })
                        .unwrap_or("Idle")
                        .to_string();

                    let (title, artist, album, thumb_ref) = session
                        .TryGetMediaPropertiesAsync()
                        .ok()
                        .and_then(|op| op.get().ok())
                        .map(|props| {
                            let t = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                            let a = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                            let al = props
                                .AlbumTitle()
                                .map(|s| s.to_string_lossy())
                                .unwrap_or_default();
                            let th = props.Thumbnail().ok();
                            (t, a, al, th)
                        })
                        .unwrap_or_default();

                    let track_key = format!("{}||{}||{}", title, artist, album);
                    if track_key != last_track_key {
                        last_track_key = track_key.clone();
                        last_raw_pos = 0.0;
                        last_pos_instant = Instant::now();
                    }

                    let (position_secs, duration_secs) = session
                        .GetTimelineProperties()
                        .ok()
                        .map(|tl| {
                            let start = tl
                                .StartTime()
                                .map(|t| t.Duration as f64 / 10_000_000.0)
                                .unwrap_or(0.0);
                            let raw_pos = tl
                                .Position()
                                .map(|t| t.Duration as f64 / 10_000_000.0)
                                .unwrap_or(0.0);
                            let end = tl
                                .EndTime()
                                .map(|t| t.Duration as f64 / 10_000_000.0)
                                .unwrap_or(0.0);
                            let dur = (end - start).max(0.0);
                            let mut pos = (raw_pos - start).max(0.0);

                            // Extrapolate live playback position using SMTC LastUpdatedTime (Windows FILETIME)
                            if status == "Playing" {
                                let updated_ft = tl
                                    .LastUpdatedTime()
                                    .map(|dt| dt.UniversalTime)
                                    .unwrap_or(0);
                                if updated_ft > 0 {
                                    // Convert Unix epoch to Windows FILETIME (100ns ticks since 1601-01-01)
                                    let now_unix_100ns = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .map(|d| d.as_nanos() as i64 / 100)
                                        .unwrap_or(0);
                                    let now_ft = now_unix_100ns + 116_444_736_000_000_000i64;
                                    let elapsed = ((now_ft - updated_ft) as f64 / 10_000_000.0)
                                        .clamp(0.0, 3600.0);
                                    pos += elapsed;
                                } else {
                                    if (pos - last_raw_pos).abs() > 0.25 {
                                        last_raw_pos = pos;
                                        last_pos_instant = Instant::now();
                                    } else {
                                        pos = last_raw_pos + last_pos_instant.elapsed().as_secs_f64();
                                    }
                                }
                            } else {
                                last_raw_pos = pos;
                                last_pos_instant = Instant::now();
                            }

                            if dur > 0.0 {
                                pos = pos.min(dur);
                            }
                            (pos, dur)
                        })
                        .unwrap_or((0.0, 0.0));

                    if track_key != cached_thumb_key {
                        cached_thumb_key = track_key;
                        cached_thumb_url = thumb_ref.and_then(|tr| {
                            let stream = tr.OpenReadAsync().ok()?.get().ok()?;
                            let size = stream.Size().ok()? as u32;
                            if size == 0 || size > 2 * 1024 * 1024 {
                                return None;
                            }
                            let content_type = stream
                                .ContentType()
                                .map(|s| s.to_string_lossy())
                                .unwrap_or_else(|_| "image/png".to_string());
                            let mime = if content_type.starts_with("image/") {
                                content_type
                            } else {
                                "image/png".to_string()
                            };
                            let reader = DataReader::CreateDataReader(&stream).ok()?;
                            let loaded = reader.LoadAsync(size).ok()?.get().ok()?;
                            if loaded == 0 {
                                return None;
                            }
                            let mut bytes = vec![0u8; loaded as usize];
                            reader.ReadBytes(&mut bytes).ok()?;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            Some(format!("data:{};base64,{}", mime, b64))
                        });
                    }

                    MediaSnapshot {
                        has_session: !title.is_empty() || !artist.is_empty(),
                        title,
                        artist,
                        album,
                        status,
                        app_id,
                        position_secs,
                        duration_secs,
                        thumbnail_data_url: cached_thumb_url.clone(),
                    }
                }
                Err(_) => {
                    cached_thumb_key.clear();
                    cached_thumb_url = None;
                    MediaSnapshot::default()
                }
            }
        } else {
            MediaSnapshot::default()
        };

        let is_playing = snap.status == "Playing";
        let sig = format!(
            "{}|{}|{}|{}|{}|{}",
            snap.has_session,
            snap.status,
            snap.title,
            snap.artist,
            snap.album,
            snap.thumbnail_data_url.as_ref().map(|s| s.len()).unwrap_or(0)
        );
        let expected_pos = if is_playing {
            last_pushed_pos + last_pushed_at.elapsed().as_secs_f64()
        } else {
            last_pushed_pos
        };
        let pos_jumped = (snap.position_secs - expected_pos).abs() > 2.5;
        let changed = sig != last_pushed_sig || pos_jumped;

        if let Ok(mut guard) = latest.lock() {
            *guard = snap.clone();
        }

        if changed {
            last_pushed_sig = sig;
            last_pushed_pos = snap.position_secs;
            last_pushed_at = Instant::now();
            on_change(snap);
        }

        let wait_ms = if is_playing { 600 } else { 1500 };
        if let Ok(cmd) = cmd_rx.recv_timeout(Duration::from_millis(wait_ms)) {
            execute_media_command(&manager, cmd);
        }
    }
}
