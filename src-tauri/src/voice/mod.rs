//! Native control of desktop dictation. The hook only matches configured
//! shortcuts and admits a transition. All audio and IPC work runs elsewhere.
mod choice;
mod metrics;
mod queue;
mod session;
mod smart;
use std::collections::VecDeque;
mod shortcuts;
mod workflow;
use workflow::{Receipt, Work};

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
    defaults: crate::llm::UserPromptPresets,
    ready_at: Option<Instant>,
    jobs: queue::Fifo<Work>,
    choice: choice::Choice,
    latest: Option<Notice>,
    completed: VecDeque<(Notice, Receipt)>,
}

impl Control {
    fn toggle(&mut self, press: Press) -> Option<Job> {
        if self.session.phase == Phase::Idle && (self.jobs.full() || self.completed.len() >= 32) {
            return Some(Job::Busy);
        }
        self.session.toggle(press)
    }
}

pub(crate) fn latest_session(app: &AppHandle, id: u64) -> bool {
    app.state::<Controller>()
        .0
        .lock()
        .is_ok_and(|c| c.session.id == id)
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
    text_len: usize,
    can_use_original: bool,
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
            text_len: 0,
            can_use_original: false,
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
        cfg!(any(windows, target_os = "macos"))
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
    defaults: crate::llm::UserPromptPresets,
) -> Result<(), String> {
    if !native_voice_enabled() {
        return Err("Native shortcuts are disabled".into());
    }
    let armed = !bindings.is_empty();
    log::info!("[Voice] Configuring {} shortcut bindings", bindings.len());
    let next = Matcher::new(bindings);
    let voice = app.state::<Controller>();
    let mut control = voice.0.lock().map_err(|e| e.to_string())?;
    control.defaults = defaults;
    control.keys = next;
    control.armed = armed;
    #[cfg(any(windows, target_os = "macos"))]
    tauri_plugin_keyhook::install_shortcut_filter(on_key);
    Ok(())
}

// Reloading the WebView can only observe native processing. No delivery
// permission, transcript, credential or audio is broadcast to other windows.
#[tauri::command]
pub fn voice_snapshot(app: AppHandle) -> Vec<Notice> {
    let voice = app.state::<Controller>();
    let Ok(control) = voice.0.lock() else {
        return vec![];
    };
    let s = &control.session;
    let mut result = Vec::new();
    let phase = match s.phase {
        Phase::Starting | Phase::Recording => Some("starting"),
        Phase::Stopping => Some("stopping"),
        Phase::Ready | Phase::Delivering => Some("processing"),
        _ => None,
    };
    if let Some(phase) = phase {
        let mut n = Notice::new(s.id, s.scene.clone(), phase);
        n.elapsed_ms = s.stopped.map(elapsed).unwrap_or_default();
        result.push(n);
    } else if let Some(n) = control.latest.as_ref().filter(|n| n.id == s.id) {
        result.push(n.clone());
    }
    result.extend(control.completed.iter().map(|(n, _)| n.clone()));
    result
}

#[tauri::command]
pub fn use_voice_original(app: AppHandle, id: u64) -> bool {
    let voice = app.state::<Controller>();
    let Ok(mut c) = voice.0.lock() else {
        return false;
    };
    if c.session.id != id || !c.choice.request(id) {
        return false;
    }
    if let Some(n) = c.latest.as_mut().filter(|n| n.id == id) {
        n.can_use_original = false;
    }
    true
}

#[tauri::command]
pub fn take_voice_result(app: AppHandle, id: u64) -> Option<Receipt> {
    let voice = app.state::<Controller>();
    let mut c = voice.0.lock().ok()?;
    let index = c.completed.iter().position(|(n, _)| n.id == id)?;
    c.completed.remove(index).map(|(_, result)| result)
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
    #[cfg(target_os = "macos")]
    control.keys.sync_hook_epoch(tauri_plugin_keyhook::shortcut_epoch());
    let decision = control.keys.key(key, down, now);
    let (block, job) = if key == "Escape" && down {
        control.session.cancel()
    } else {
        (
            decision.block,
            decision.press.and_then(|press| control.toggle(press)),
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
            #[cfg(target_os = "macos")]
            c.keys.sync_hook_epoch(tauri_plugin_keyhook::shortcut_epoch());
            let Some(press) = c.keys.expire(Instant::now()) else {
                return;
            };
            let job = c.toggle(press);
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
    let job = c.toggle(Press {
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
    log::info!("[Voice] Accepted shortcut transition for session {id}");
    let accepted = Instant::now();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let worker = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || run(&worker, id, job, accepted))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
        let result = match result {
            Ok(Some(work)) => {
                let mut status = Notice::new(id, work.scene.clone(), "processing");
                status.cue_at = Some(chrono::Utc::now().timestamp_millis());
                let first = {
                    let voice = app.state::<Controller>();
                    let Ok(mut c) = voice.0.lock() else { return };
                    if !c.session.finish(id) {
                        return;
                    }
                    c.latest = Some(Notice::new(id, work.scene.clone(), "processing"));
                    c.jobs.push(id, work)
                };
                status.send(&app);
                if let Some(first) = first {
                    drain(&app, first).await;
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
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

async fn drain(app: &AppHandle, first: (u64, Work)) {
    let mut next = Some(first);
    while let Some((id, work)) = next {
        let scene = work.scene.clone();
        let task = tauri::async_runtime::spawn(workflow::execute(app.clone(), id, work));
        let result = task.await.map_err(|e| e.to_string()).and_then(|r| r);
        let notice = {
            let voice = app.state::<Controller>();
            let Ok(mut c) = voice.0.lock() else { return };
            c.choice.close(id); // also disarm if the worker panicked
            next = c.jobs.finish(id);
            if c.latest.as_ref().is_some_and(|n| n.id == id) {
                c.latest = None;
            }
            match result {
                Ok(receipt) => {
                    let n = Notice::new(id, scene, "completed");
                    c.completed.push_back((n.clone(), receipt));
                    n
                }
                Err(error) => {
                    log::warn!("[Voice] Delivery {id} failed: {error}");
                    let mut n = Notice::new(id, scene, "failed");
                    n.error = Some(error);
                    n
                }
            }
        };
        notice.send(app);
    }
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
            Ok((warm_codex, reused)) => {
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
                metrics::observe(
                    id,
                    if reused {
                        "warm_key_to_ready_ms"
                    } else {
                        "cold_key_to_ready_ms"
                    },
                    elapsed(press.down),
                );
                log::info!(target:"voconly::mic_metrics","[Mic] controller=rust session={} attempts={} target_ms={} key_to_ready_ms={}",id,attempt+1,target_ms,elapsed(press.down));
                if warm_codex && voice.0.lock().is_ok_and(|c| c.session.retry_allowed()) {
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

fn run(app: &AppHandle, id: u64, mut job: Job, accepted: Instant) -> Result<Option<Work>, String> {
    let voice = app.state::<Controller>();
    loop {
        // Never hold the shortcut mutex during device I/O, network flush or UI events.
        let next = match job {
            Job::Busy => {
                Notice::new(id, String::new(), "busy").send(app);
                return Ok(None);
            }
            Job::Start(press) => {
                start(app, id, &press, accepted)?;
                let mut c = voice.0.lock().map_err(|e| e.to_string())?;
                c.ready_at = Some(Instant::now());
                c.session.started()
            }
            Job::Stop(press) => {
                let mut n = Notice::new(id, press.scene.clone(), "stopping");
                n.elapsed_ms = elapsed(press.down);
                n.send(app);
                let result = crate::stop_capture(app.clone());
                let mut c = voice.0.lock().map_err(|e| e.to_string())?;
                if c.session.phase != Phase::Cancelling {
                    result?;
                }
                let next = c.session.stopped();
                if next.is_none() {
                    if !c.session.claim(id) {
                        return Err("Session no longer available".into());
                    }
                    let duration = c
                        .ready_at
                        .take()
                        .map(|at| {
                            press
                                .down
                                .saturating_duration_since(at)
                                .as_secs_f64()
                                .round() as u32
                        })
                        .unwrap_or_default();
                    let defaults = c.defaults.clone();
                    drop(c);
                    return workflow::freeze(app, id, press.scene, press.down, duration, &defaults)
                        .map(Some);
                }
                next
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
            return Ok(None);
        }
    }
}
