//! Native control of Windows dictation. The hook only matches configured
//! shortcuts and admits a transition. All audio and IPC work runs elsewhere.
mod session;
mod shortcuts;

use crate::{AppServices, AppState};
use session::{Job, Phase, Session};
use shortcuts::{Matcher, Press};
use std::sync::{atomic::Ordering, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct Controller(Mutex<Control>);

#[derive(Default)]
struct Control {
    keys: Matcher,
    session: Session,
    armed: bool,
    client: String,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    id: u64,
    scene_id: String,
    phase: &'static str,
    cue_at: Option<i64>,
    elapsed_ms: u64,
    error: Option<String>,
}

impl Notice {
    fn new(id: u64, scene_id: String, phase: &'static str) -> Self {
        Self {
            id,
            scene_id,
            phase,
            cue_at: None,
            elapsed_ms: 0,
            error: None,
        }
    }

    fn send(self, app: &AppHandle) {
        if let Err(e) = app.emit("voice-session", self) {
            log::warn!("[Voice] Could not notify UI: {e}");
        }
    }
}

#[tauri::command]
pub fn native_voice_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        cfg!(windows)
            && !cfg!(feature = "local-asr")
            && std::env::var("VOCONLY_LEGACY_SHORTCUTS").as_deref() != Ok("1")
    })
}

pub fn require_legacy() -> Result<(), String> {
    if native_voice_enabled() {
        Err("Recording is controlled by native shortcuts".into())
    } else {
        Ok(())
    }
}

#[tauri::command]
pub fn configure_voice_shortcuts(
    app: AppHandle,
    bindings: Vec<(String, String)>,
) -> Result<(), String> {
    if !native_voice_enabled() {
        return Err("Native shortcuts are disabled".into());
    }
    let armed = !bindings.is_empty();
    let next = Matcher::new(bindings);
    let voice = app.state::<Controller>();
    let mut control = voice.0.lock().map_err(|e| e.to_string())?;
    control.keys = next;
    control.armed = armed;
    #[cfg(windows)]
    tauri_plugin_keyhook::install_shortcut_filter(on_key);
    Ok(())
}

// The frontend can reattach after a reload without starting a second
// recording. A completed session is claimed exactly once before insertion.
#[tauri::command]
pub fn voice_snapshot(app: AppHandle, client: String) -> Option<Notice> {
    let voice = app.state::<Controller>();
    let mut control = voice.0.lock().ok()?;
    if control.client != client {
        if control.session.phase == Phase::Delivering {
            control.session.reset();
        }
        control.client = client;
    }
    let s = &control.session;
    let phase = match s.phase {
        Phase::Starting | Phase::Recording => "starting",
        Phase::Stopping => "stopping",
        Phase::Ready => "ready",
        _ => return None,
    };
    let mut n = Notice::new(s.id, s.scene.clone(), phase);
    n.elapsed_ms = s.stopped.map(elapsed).unwrap_or_default();
    Some(n)
}

#[tauri::command]
pub fn claim_voice_session(app: AppHandle, id: u64, client: String) -> bool {
    app.state::<Controller>()
        .0
        .lock()
        .is_ok_and(|mut c| c.client == client && c.session.claim(id))
}

#[tauri::command]
pub fn finish_voice_session(app: AppHandle, id: u64, client: String) -> bool {
    app.state::<Controller>()
        .0
        .lock()
        .is_ok_and(|mut c| c.client == client && c.session.finish(id))
}

fn elapsed(at: Instant) -> u64 {
    at.elapsed().as_millis() as u64
}

fn on_key(app: &AppHandle, key: &str, down: bool) -> bool {
    let now = Instant::now();
    let voice = app.state::<Controller>();
    let Ok(mut control) = voice.0.lock() else {
        return false;
    };
    let decision = control.keys.key(key, down, now);
    let (block, job) = if key == "Escape" && down {
        control.session.cancel()
    } else {
        (
            decision.block,
            decision
                .press
                .and_then(|press| control.session.toggle(press)),
        )
    };
    let id = control.session.id;
    drop(control);
    if let Some(deadline) = decision.wake {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep_until(deadline.into()).await;
            let voice = app.state::<Controller>();
            let Ok(mut c) = voice.0.lock() else {
                return;
            };
            let Some(press) = c.keys.expire(Instant::now()) else {
                return;
            };
            let job = c.session.toggle(press);
            let id = c.session.id;
            drop(c);
            if let Some(job) = job {
                dispatch(&app, id, job);
            }
        });
    }
    if let Some(job) = job {
        dispatch(app, id, job);
    }
    block
}

pub fn tray_toggle(app: &AppHandle, scene: &str) {
    let voice = app.state::<Controller>();
    let Ok(mut c) = voice.0.lock() else {
        return;
    };
    if !c.armed {
        return;
    }
    let job = c.session.toggle(Press {
        scene: scene.into(),
        down: Instant::now(),
    });
    let id = c.session.id;
    drop(c);
    if let Some(job) = job {
        dispatch(app, id, job);
    }
}

fn dispatch(app: &AppHandle, id: u64, job: Job) {
    let accepted = Instant::now();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let worker = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || run(&worker, id, job, accepted))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
        if let Err(error) = result {
            log::warn!("[Voice] Session {id} failed: {error}");
            let voice = app.state::<Controller>();
            let notice = if let Ok(mut c) = voice.0.lock() {
                if c.session.id != id {
                    return;
                }
                let mut n = Notice::new(id, c.session.scene.clone(), "failed");
                n.error = Some(error);
                c.session.reset();
                n
            } else {
                return;
            };
            notice.send(&app);
        }
    });
}

fn start(app: &AppHandle, id: u64, press: &Press, accepted: Instant) -> Result<(), String> {
    let work = Instant::now();
    let settings = app.state::<AppServices>();
    let sounds = settings
        .config
        .lock()
        .map_err(|e| e.to_string())?
        .recording_sound_cues;
    let cue = sounds
        && !app
            .state::<AppState>()
            .rapid_recording
            .load(Ordering::Acquire);
    let target = Instant::now();
    crate::capture_recording_target(app.clone())?;
    let target_ms = elapsed(target);
    let mut start_notice = Notice::new(id, press.scene.clone(), "starting");
    let first = Instant::now();
    if cue {
        start_notice.cue_at = Some(chrono::Utc::now().timestamp_millis());
    }
    start_notice.send(app);
    let voice = app.state::<Controller>();
    for (attempt, delay) in [0, 150, 500].into_iter().enumerate() {
        if delay != 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        let (cancelled, retry) = {
            let control = voice.0.lock().map_err(|e| e.to_string())?;
            (
                control.session.phase == Phase::Cancelling,
                control.session.retry_allowed(),
            )
        };
        if cancelled {
            return Ok(());
        }
        if attempt > 0 && !retry {
            return Err("Recording stopped before the microphone was ready".into());
        }
        let started = if attempt == 0 { first } else { Instant::now() };
        match crate::start_capture(
            app.clone(),
            press.scene.clone(),
            started,
            cue && attempt == 0,
        ) {
            Ok(warm) => {
                let ready = Instant::now();
                let times = [
                    (
                        "key_match_ms",
                        accepted.saturating_duration_since(press.down),
                    ),
                    ("worker_queue_ms", work.saturating_duration_since(accepted)),
                    ("prepare_target_ms", Duration::from_millis(target_ms)),
                    (
                        "shortcut_to_recording_ready_ms",
                        ready.saturating_duration_since(accepted),
                    ),
                    (
                        "keydown_to_recording_ready_ms",
                        ready.saturating_duration_since(press.down),
                    ),
                ];
                for (name, duration) in times {
                    let _ = crate::record_workflow_timing(
                        app.clone(),
                        name.into(),
                        duration.as_millis() as u64,
                    );
                }
                log::info!(target:"voconly::mic_metrics","[Mic] controller=rust session={} attempts={} target_ms={} key_to_ready_ms={}",id,attempt+1,target_ms,elapsed(press.down));
                if warm && voice.0.lock().is_ok_and(|c| c.session.retry_allowed()) {
                    tauri::async_runtime::spawn(async {
                        crate::llm::CodexProvider::prepare_for_dictation("recording");
                    });
                }
                return Ok(());
            }
            Err(error) => {
                let control = voice.0.lock().map_err(|e| e.to_string())?;
                if control.session.phase == Phase::Cancelling {
                    return Ok(());
                }
                if attempt == 2 || !control.session.retry_allowed() {
                    return Err(error);
                }
            }
        }
    }
    unreachable!()
}

fn run(app: &AppHandle, id: u64, mut job: Job, accepted: Instant) -> Result<(), String> {
    let voice = app.state::<Controller>();
    loop {
        // Never hold the shortcut mutex during device I/O, network flush or UI events.
        let next = match job {
            Job::Start(press) => {
                start(app, id, &press, accepted)?;
                voice.0.lock().map_err(|e| e.to_string())?.session.started()
            }
            Job::Stop(press) => {
                let mut n = Notice::new(id, press.scene.clone(), "stopping");
                n.elapsed_ms = elapsed(press.down);
                n.send(app);
                let result = crate::stop_capture(app.clone());
                let follow_up = {
                    let mut control = voice.0.lock().map_err(|e| e.to_string())?;
                    if control.session.phase != Phase::Cancelling {
                        result?;
                    }
                    control.session.stopped()
                };
                if follow_up.is_none() {
                    let mut ready = Notice::new(id, press.scene, "ready");
                    ready.elapsed_ms = elapsed(press.down);
                    ready.send(app);
                }
                follow_up
            }
            Job::Cancel => {
                crate::discard_capture(app.clone())?;
                let scene = {
                    let mut control = voice.0.lock().map_err(|e| e.to_string())?;
                    let scene = control.session.scene.clone();
                    control.session.reset();
                    scene
                };
                Notice::new(id, scene, "cancelled").send(app);
                None
            }
        };
        if let Some(work) = next {
            job = work;
        } else {
            return Ok(());
        }
    }
}
