use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Sample, SizedSample};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(feature = "local-asr")]
use super::stream_router::{StreamCmd, StreamRouter};
#[cfg(feature = "local-asr")]
use super::streaming::run_stream_worker;
use super::{
    SensitivityLevel, SileroVad, SmoothedVad, VadFrame, VoiceActivityDetector, WHISPER_SAMPLE_RATE,
};
#[cfg(feature = "local-asr")]
use crate::backends::probe_gguf_capabilities;
use std::path::PathBuf;

// ============================================================================
// 常量定义
// ============================================================================

/// Maximum time to wait for audio chunks before considering the stream dead.
/// A healthy CPAL input stream delivers callbacks every few milliseconds, so a
/// multi-second gap means the Windows audio stream is no longer usable.
const MAX_RECV_TIMEOUT_MS: u64 = 2000;

// The worker starts disarmed. Normal Stop sends Shutdown immediately.
// Only explicit session standby keeps an idle worker alive for this long.
const STANDBY_SECONDS: u64 = 15 * 60;

/// Maximum time to wait for the worker to acknowledge a recording start.
/// Sending a command into the channel is not sufficient: the worker may have
/// died between open() and start(). Requiring an acknowledgement prevents a
/// false-positive "recording started" state in the frontend.
const START_ACK_TIMEOUT_MS: u64 = 2500;

/// A stream is not considered ready until Windows has delivered a real input callback.
/// cpal::Stream::play() can succeed even when WASAPI never starts delivering audio.
const FIRST_AUDIO_CALLBACK_TIMEOUT_MS: u64 = 800;

/// Maximum age of the most recent audio callback before a stream is considered stalled.
/// Healthy input streams normally callback every few milliseconds.
const STREAM_HEARTBEAT_MAX_AGE_MS: u64 = 1000;

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Default/local soft threshold: after this duration, VAD becomes more sensitive.
/// API transcription overrides this with a longer threshold to preserve context.
const SOFT_THRESHOLD_SECS: f64 = 10.0;

/// Default/local hard threshold. API transcription uses a longer hard limit.
const HARD_THRESHOLD_SECS: f64 = 15.0;
const API_SOFT_THRESHOLD_SECS: f64 = 20.0;
const API_HARD_THRESHOLD_SECS: f64 = 30.0;
const API_MIN_FINAL_SEGMENT_SECS: f64 = 4.0;
const API_ROLLING_CONTEXT_CHARS: usize = 300;

// ============================================================================
// Partial/Final 实时转录常量
// ============================================================================

/// Partial 识别触发间隔（样本数）
/// 4000 样本 @ 16kHz = 0.25 秒。
/// Batch 模型（例如 Qwen3-ASR）不应在录音过程中按这个频率反复跑完整识别；
/// 否则单 Worker 会被旧 Partial 占满，录音结束后 Final 还要排队等待。
const PARTIAL_INTERVAL_SAMPLES: usize = 4000;

/// Batch 模型的实时 Partial 预览。
/// 关闭后仍保留 VAD 停顿 Final 与录音结束 Final，但不再每 250ms 重跑整段 ASR。
const ENABLE_BATCH_PARTIAL_PREVIEW: bool = false;

/// 最大并行识别任务数
/// 单 Worker 模式：避免多线程竞争 Session 锁
const MAX_PARALLEL_RECOGNITIONS: usize = 1;

/// 待处理任务队列最大容量
const MAX_PENDING_QUEUE_SIZE: usize = 8;

// ============================================================================
// Partial/Final 事件结构定义
// ============================================================================

/// Partial 识别结果事件
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamingPartialEvent {
    /// 语音片段索引
    segment_index: u32,
    /// 版本号（递增，用于防止旧结果覆盖新结果）
    version: u32,
    /// 识别文本
    text: String,
    /// 开始时间（毫秒）
    start_ms: u64,
    /// 结束时间（毫秒）
    end_ms: u64,
}

/// Final 识别结果事件
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamingFinalEvent {
    /// 语音片段索引
    segment_index: u32,
    /// 版本号（递增，用于防止旧结果覆盖新结果）
    version: u32,
    /// 识别文本
    text: String,
    /// 开始时间（毫秒）
    start_ms: u64,
    /// 结束时间（毫秒）
    end_ms: u64,
}

/// 识别任务类型
#[derive(Clone, Copy, PartialEq, Debug)]
enum RecognitionKind {
    Partial,
    Final,
}

/// 识别任务
struct RecognitionTask {
    realtime: Option<super::realtime::Stream>,
    /// Recording session generation. Results from older generations are ignored.
    session_id: u64,
    /// 音频样本
    samples: Arc<[f32]>,
    /// 任务类型
    kind: RecognitionKind,
    /// 片段索引
    segment_index: u32,
    /// 版本号（递增，用于防止旧结果覆盖新结果）
    version: u32,
    /// 开始时间（毫秒）
    start_ms: u64,
    /// 结束时间（毫秒）
    end_ms: u64,
}

/// 识别结果
struct RecognitionResult {
    /// Recording session generation.
    session_id: u64,
    /// 任务类型
    kind: RecognitionKind,
    /// 片段索引
    segment_index: u32,
    /// 版本号
    version: u32,
    /// 识别文本
    text: String,
    error: Option<String>,
    /// 开始时间（毫秒）
    start_ms: u64,
    /// 结束时间（毫秒）
    end_ms: u64,
}

/// 待处理的识别任务队列
/// - 同 segment_index 的任务只保留最新的（替换旧任务）
/// - 队列满时替换尾部任务
struct PendingTaskQueue {
    /// 任务列表
    tasks: Vec<RecognitionTask>,
    /// 最大容量
    max_size: usize,
}

impl PendingTaskQueue {
    fn new(max_size: usize) -> Self {
        Self {
            tasks: Vec::with_capacity(max_size),
            max_size,
        }
    }

    /// 推入新任务
    /// - 如果队列中有同 index 的任务，替换它
    /// - 否则追加到队列
    /// - 队列满时替换尾部
    fn push(&mut self, task: RecognitionTask) {
        let segment_index = task.segment_index;

        // Final transcription is lossless. Queue pressure may discard partial
        // previews, but it must never discard a completed speech segment.
        if task.kind == RecognitionKind::Final {
            self.tasks.retain(|queued| queued.segment_index != segment_index);
            if self.tasks.len() >= self.max_size {
                if let Some(pos) = self
                    .tasks
                    .iter()
                    .rposition(|queued| queued.kind == RecognitionKind::Partial)
                {
                    self.tasks.remove(pos);
                }
            }
            self.tasks.push(task);
            return;
        }

        // Partials are best-effort: keep only the newest partial per segment and
        // never overwrite a queued final.
        if let Some(i) = self.tasks.iter().position(|queued| {
            queued.segment_index == segment_index && queued.kind == RecognitionKind::Partial
        }) {
            self.tasks[i] = task;
            return;
        }
        if self.tasks.iter().any(|queued| {
            queued.segment_index == segment_index && queued.kind == RecognitionKind::Final
        }) {
            return;
        }

        if self.tasks.len() >= self.max_size {
            if let Some(pos) = self
                .tasks
                .iter()
                .rposition(|queued| queued.kind == RecognitionKind::Partial)
            {
                self.tasks.remove(pos);
            } else {
                return;
            }
        }

        self.tasks.push(task);
    }

    /// Prioritize final segments over partial previews.
    fn pop(&mut self) -> Option<RecognitionTask> {
        if self.tasks.is_empty() {
            return None;
        }
        if let Some(pos) = self
            .tasks
            .iter()
            .position(|task| task.kind == RecognitionKind::Final)
        {
            Some(self.tasks.remove(pos))
        } else {
            Some(self.tasks.remove(0))
        }
    }

    /// 队列是否为空
    fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// 清空队列
    fn clear(&mut self) {
        self.tasks.clear();
    }
}

/// 样本数转毫秒
#[inline]
fn samples_to_ms(samples: usize) -> u64 {
    (samples as f64 / 16000.0 * 1000.0) as u64
}

/// Internal command for the audio worker thread
enum Cmd {
    Start(
        String,
        mpsc::SyncSender<std::result::Result<(), String>>,
    ), // scene_id + acknowledgement
    Stop(mpsc::Sender<Vec<f32>>),
    Cancel,
    Shutdown,
    SetStreamingMode(bool),
}

/// Audio chunk from the capture callback
enum AudioChunk {
    Samples(Vec<f32>),
    EndOfStream,
}

#[derive(PartialEq, Debug)]
enum FrameAction {
    Forward,
    End,
    Discard,
}

fn frame_action(stopped: bool, eos_sent: &mut bool) -> FrameAction {
    if !stopped {
        *eos_sent = false;
        FrameAction::Forward
    } else if std::mem::replace(eos_sent, true) {
        FrameAction::Discard
    } else {
        FrameAction::End
    }
}

#[test]
fn idle_callbacks_never_forward_audio_and_each_stop_signals_once() {
    use FrameAction::*;
    let mut sent = false;
    for _ in 0..3 {
        assert_eq!(frame_action(true, &mut sent), End);
        for _ in 0..100 {
            assert_eq!(frame_action(true, &mut sent), Discard);
        }
        assert_eq!(frame_action(false, &mut sent), Forward);
        assert_eq!(frame_action(false, &mut sent), Forward);
    }
}

/// Audio capture with VAD integration
pub struct AudioCapture {
    device: Option<Device>,
    cmd_tx: Option<mpsc::Sender<Cmd>>,
    worker_handle: Option<std::thread::JoinHandle<()>>,
    /// Tracks the underlying CPAL input stream health independently from the worker thread.
    /// Windows audio-device interruptions can kill the stream while leaving the consumer alive.
    stream_healthy: Arc<AtomicBool>,
    /// Unix-millisecond timestamp of the most recent real CPAL input callback.
    /// This catches silent WASAPI stalls that do not invoke CPAL's error callback.
    last_stream_callback_ms: Arc<AtomicU64>,
    vad: Option<Arc<Mutex<Box<dyn VoiceActivityDetector>>>>,
    app_handle: AppHandle,
}

impl AudioCapture {
    pub(crate) const IDLE_LIMIT_SECONDS: u64 = STANDBY_SECONDS;

    /// Create a new audio capture instance
    ///
    /// # Arguments
    /// * `app_handle` - Tauri app handle for emitting events
    /// * `vad_model_path` - Path to the Silero VAD model file
    pub fn new(app_handle: AppHandle, vad_model_path: &str) -> Result<Self> {
        let start_time = std::time::Instant::now();
        log::info!("[TIMING] [Capture] AudioCapture::new() 入口 - at: {}ms (from start: 0ms)", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());

        // Initialize Silero VAD with hysteresis mechanism
        // threshold=0.5: enter speech state when prob > 0.5
        // neg_threshold=0.35: exit speech state when prob < 0.35
        // Hysteresis band (0.35-0.5): state unchanged, prevents flickering
        let vad_start = std::time::Instant::now();
        let silero = SileroVad::new(vad_model_path, 0.5, 0.35)
            .map_err(|e| anyhow::anyhow!("Failed to create SileroVad: {}", e))?;
        log::info!("[TIMING] [Capture] SileroVad::new() 完成 - elapsed: {}ms (vad初始化耗时: {}ms)", start_time.elapsed().as_millis(), vad_start.elapsed().as_millis());

        // Wrap with SmoothedVad for temporal smoothing
        // Prefill: 8 frames (256ms) - capture speech onset, prevent word swallowing
        // Hangover: 10 frames (320ms) - tolerate natural pauses, but segment earlier to avoid hard threshold
        // Onset: 2 frames (64ms) - require consecutive voice frames
        let smoothed_vad = SmoothedVad::new(Box::new(silero), 8, 10, 2);

        log::info!("[TIMING] [Capture] AudioCapture::new() 完成 - elapsed: {}ms", start_time.elapsed().as_millis());

        Ok(AudioCapture {
            device: None,
            cmd_tx: None,
            worker_handle: None,
            stream_healthy: Arc::new(AtomicBool::new(false)),
            last_stream_callback_ms: Arc::new(AtomicU64::new(0)),
            vad: Some(Arc::new(Mutex::new(Box::new(smoothed_vad)))),
            app_handle,
        })
    }

    /// Return true only when reusing an existing healthy microphone stream.
    pub fn open(&mut self) -> Result<bool> {
        let start_time = std::time::Instant::now();
        log::info!("[TIMING] [Capture] AudioCapture::open() 入口 - at: {}ms (from start: 0ms)", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());

        // A JoinHandle can remain present after the worker thread has already
        // exited (for example after a Windows audio-device interruption). Treat
        // that as closed and rebuild the stream instead of reusing a zombie
        // capture.
        let worker_finished = self
            .worker_handle
            .as_ref()
            .map(|handle| handle.is_finished())
            .unwrap_or(false);
        let stream_healthy = self.stream_healthy.load(Ordering::Acquire);
        let last_callback_ms = self.last_stream_callback_ms.load(Ordering::Acquire);
        let callback_age_ms = if last_callback_ms == 0 {
            None
        } else {
            Some(now_millis().saturating_sub(last_callback_ms))
        };
        let stream_unhealthy = self.worker_handle.is_some() && !stream_healthy;
        let stream_stalled = self.worker_handle.is_some()
            && callback_age_ms
                .map(|age| age > STREAM_HEARTBEAT_MAX_AGE_MS)
                .unwrap_or(false);
        if worker_finished || stream_unhealthy || stream_stalled {
            log::warn!(
                "[Capture] Recycling stale capture before open(): worker_finished={}, stream_healthy={}, callback_age_ms={:?}",
                worker_finished,
                stream_healthy,
                callback_age_ms
            );
            self.close()?;
        }

        if self.worker_handle.is_some() {
            let current = cpal::default_host().default_input_device().and_then(|d| d.name().ok());
            let previous = self.device.as_ref().and_then(|d| d.name().ok());
            if current.is_some() && current == previous {
                return Ok(true);
            }
            self.close()?;
        }

        let (sample_tx, sample_rx) = mpsc::channel::<AudioChunk>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<Cmd>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| anyhow::anyhow!("No input device found"))?;
        log::info!("[TIMING] [Capture] 获取默认音频设备 - elapsed: {}ms", start_time.elapsed().as_millis());

        let thread_device = device.clone();
        let vad = self.vad.clone();
        let app_handle = self.app_handle.clone();
        let stream_healthy = self.stream_healthy.clone();
        let last_stream_callback_ms = self.last_stream_callback_ms.clone();
        stream_healthy.store(false, Ordering::Release);
        last_stream_callback_ms.store(0, Ordering::Release);

        let worker = std::thread::spawn(move || {
            // Do not copy microphone data until the worker accepts Start.
            let stop_flag = Arc::new(AtomicBool::new(true));
            let stop_flag_for_stream = stop_flag.clone();

            let init_result = (|| -> Result<(cpal::Stream, u32), String> {
                let setup = Instant::now();
                let config = AudioCapture::get_preferred_config(&thread_device)
                    .map_err(|e| format!("Failed to fetch preferred config: {e}"))?;

                let sample_rate = config.sample_rate().0;
                let channels = config.channels() as usize;

                log::info!(
                    "Using device: {:?}\nSample rate: {} (device native, no WASAPI clock change)\nChannels: {}\nFormat: {:?}",
                    thread_device.name(),
                    sample_rate,
                    channels,
                    config.sample_format()
                );

                let build = Instant::now();
                let (ready_tx, ready_rx) = mpsc::sync_channel(1);
                let stream = match config.sample_format() {
                    cpal::SampleFormat::I16 => AudioCapture::build_stream::<i16>(
                        &thread_device,
                        &config,
                        sample_tx.clone(),
                        channels,
                        stop_flag_for_stream.clone(),
                        stream_healthy.clone(),
                        last_stream_callback_ms.clone(),
                        ready_tx,
                    )
                    .map_err(|e| format!("Failed to build input stream: {e}"))?,
                    cpal::SampleFormat::I32 => AudioCapture::build_stream::<i32>(
                        &thread_device,
                        &config,
                        sample_tx.clone(),
                        channels,
                        stop_flag_for_stream.clone(),
                        stream_healthy.clone(),
                        last_stream_callback_ms.clone(),
                        ready_tx,
                    )
                    .map_err(|e| format!("Failed to build input stream: {e}"))?,
                    cpal::SampleFormat::F32 => AudioCapture::build_stream::<f32>(
                        &thread_device,
                        &config,
                        sample_tx.clone(),
                        channels,
                        stop_flag_for_stream.clone(),
                        stream_healthy.clone(),
                        last_stream_callback_ms.clone(),
                        ready_tx,
                    )
                    .map_err(|e| format!("Failed to build input stream: {e}"))?,
                    sample_format => {
                        return Err(format!("Unsupported sample format: {sample_format:?}"));
                    }
                };

                let play = Instant::now();
                stream
                    .play()
                    .map_err(|e| format!("Failed to start microphone stream: {e}"))?;

                // Do not trust play() alone. WASAPI can accept play() while the
                // input endpoint is stalled and never deliver a single callback.
                let first_callback_wait = Instant::now();
                let _ = ready_rx.recv_timeout(Duration::from_millis(FIRST_AUDIO_CALLBACK_TIMEOUT_MS));
                if last_stream_callback_ms.load(Ordering::Acquire) == 0 {
                    stream_healthy.store(false, Ordering::Release);
                    return Err(format!(
                        "Microphone stream started but produced no audio callbacks within {}ms",
                        FIRST_AUDIO_CALLBACK_TIMEOUT_MS
                    ));
                }

                log::info!(
                    "[Capture] First microphone callback received after {}ms",
                    first_callback_wait.elapsed().as_millis()
                );

                log::info!(target: "voconly::mic_metrics",
                    "[Mic] format_ms={} build_ms={} play_ms={} callback_ms={}",
                    build.duration_since(setup).as_millis(), play.duration_since(build).as_millis(),
                    first_callback_wait.duration_since(play).as_millis(), first_callback_wait.elapsed().as_millis());
                Ok((stream, sample_rate))
            })();

            match init_result {
                Ok((stream, sample_rate)) => {
                    let _ = init_tx.send(Ok(()));
                    run_consumer(sample_rate, vad, sample_rx, cmd_rx, app_handle, stop_flag);
                    stream_healthy.store(false, Ordering::Release);
                    drop(stream);
                }
                Err(error_message) => {
                    stream_healthy.store(false, Ordering::Release);
                    log::error!("{error_message}");
                    let _ = init_tx.send(Err(error_message));
                }
            }
        });

        match init_rx.recv() {
            Ok(Ok(())) => {
                self.device = Some(device);
                self.cmd_tx = Some(cmd_tx);
                self.worker_handle = Some(worker);
                log::info!("[TIMING] [Capture] AudioCapture::open() 完成 - elapsed: {}ms", start_time.elapsed().as_millis());
                Ok(false)
            }
            Ok(Err(error_message)) => {
                let _ = worker.join();
                Err(anyhow::anyhow!("{}", error_message))
            }
            Err(recv_error) => {
                let _ = worker.join();
                Err(anyhow::anyhow!(
                    "Failed to initialize microphone worker: {recv_error}"
                ))
            }
        }
    }

    /// Start recording with scene_id
    pub fn start(&self, scene_id: &str) -> Result<()> {
        let start_time = std::time::Instant::now();
        if !self.stream_healthy.load(Ordering::Acquire) {
            return Err(anyhow::anyhow!(
                "Microphone stream is unhealthy; capture must be reopened"
            ));
        }
        let last_callback_ms = self.last_stream_callback_ms.load(Ordering::Acquire);
        let callback_age_ms = now_millis().saturating_sub(last_callback_ms);
        if last_callback_ms == 0 || callback_age_ms > STREAM_HEARTBEAT_MAX_AGE_MS {
            return Err(anyhow::anyhow!(
                "Microphone stream is not delivering audio callbacks (last callback {}ms ago)",
                callback_age_ms
            ));
        }
        log::info!("[TIMING] [Capture] AudioCapture::start() 入口 - at: {}ms (from start: 0ms)", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());

        let tx = self
            .cmd_tx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Audio capture worker is not available"))?;

        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(Cmd::Start(scene_id.to_string(), reply_tx))?;

        match reply_rx.recv_timeout(Duration::from_millis(START_ACK_TIMEOUT_MS)) {
            Ok(Ok(())) => {
                log::info!(
                    "[TIMING] [Capture] AudioCapture::start() worker acknowledged - elapsed: {}ms",
                    start_time.elapsed().as_millis()
                );
                Ok(())
            }
            Ok(Err(message)) => Err(anyhow::anyhow!(message)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(anyhow::anyhow!(
                "Audio worker did not acknowledge recording start within {}ms",
                START_ACK_TIMEOUT_MS
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(anyhow::anyhow!(
                "Audio worker exited before acknowledging recording start"
            )),
        }
    }

    /// Stop recording and return the captured audio samples
    pub fn stop(&self) -> Result<Vec<f32>> {
        let (resp_tx, resp_rx) = mpsc::channel();
        let tx = self
            .cmd_tx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Audio capture worker is not available"))?;
        tx.send(Cmd::Stop(resp_tx))?;
        Ok(resp_rx.recv()?)
    }

    /// Cancel recording and discard all audio samples
    pub fn cancel(&self) -> Result<()> {
        if let Some(tx) = &self.cmd_tx {
            tx.send(Cmd::Cancel)?;
        }
        Ok(())
    }

    /// Close the microphone stream
    pub fn close(&mut self) -> Result<()> {
        if let Some(tx) = self.cmd_tx.take() {
            let _ = tx.send(Cmd::Shutdown);
        }
        if let Some(h) = self.worker_handle.take() {
            let _ = h.join();
        }
        self.stream_healthy.store(false, Ordering::Release);
        self.last_stream_callback_ms.store(0, Ordering::Release);
        self.device = None;
        Ok(())
    }

    /// Check if microphone is open and ready
    pub fn is_open(&self) -> bool {
        let worker_alive = self
            .worker_handle
            .as_ref()
            .map(|handle| !handle.is_finished())
            .unwrap_or(false);
        let last_callback_ms = self.last_stream_callback_ms.load(Ordering::Acquire);
        let callback_recent = last_callback_ms != 0
            && now_millis().saturating_sub(last_callback_ms) <= STREAM_HEARTBEAT_MAX_AGE_MS;

        worker_alive
            && self.stream_healthy.load(Ordering::Acquire)
            && callback_recent
    }

    /// Set streaming transcription mode
    pub fn set_streaming_mode(&self, enabled: bool) -> Result<()> {
        let tx = self
            .cmd_tx
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Audio capture worker is not available"))?;
        tx.send(Cmd::SetStreamingMode(enabled))?;
        Ok(())
    }

    fn build_stream<T>(
        device: &cpal::Device,
        config: &cpal::SupportedStreamConfig,
        sample_tx: mpsc::Sender<AudioChunk>,
        channels: usize,
        stop_flag: Arc<AtomicBool>,
        stream_healthy: Arc<AtomicBool>,
        last_stream_callback_ms: Arc<AtomicU64>,
        ready_tx: mpsc::SyncSender<()>,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: Sample + SizedSample + Send + 'static,
        f32: cpal::FromSample<T>,
    {
        let mut output_buffer = Vec::new();
        let mut eos_sent = false;
        let stream_healthy_for_data = stream_healthy.clone();
        let stream_healthy_for_error = stream_healthy;
        let last_callback_for_data = last_stream_callback_ms;
        let mut notify_ready = Some(ready_tx);

        let stream_cb = move |data: &[T], _: &cpal::InputCallbackInfo| {
            last_callback_for_data.store(now_millis(), Ordering::Release);
            stream_healthy_for_data.store(true, Ordering::Release);
            if let Some(tx) = notify_ready.take() {
                let _ = tx.try_send(());
            }

            match frame_action(stop_flag.load(Ordering::Acquire), &mut eos_sent) {
                FrameAction::Discard => return,
                FrameAction::End => {
                    let _ = sample_tx.send(AudioChunk::EndOfStream);
                    return;
                }
                FrameAction::Forward => {}
            }

            output_buffer.clear();

            // Convert to mono f32
            if channels == 1 {
                output_buffer.extend(data.iter().map(|&sample| sample.to_sample::<f32>()));
            } else {
                let frame_count = data.len() / channels;
                output_buffer.reserve(frame_count);

                for frame in data.chunks_exact(channels) {
                    let mono_sample = frame
                        .iter()
                        .map(|&sample| sample.to_sample::<f32>())
                        .sum::<f32>()
                        / channels as f32;
                    output_buffer.push(mono_sample);
                }
            }

            if sample_tx
                .send(AudioChunk::Samples(output_buffer.clone()))
                .is_err()
            {
                log::error!("Failed to send samples");
            }
        };

        device
            .build_input_stream(
                &config.clone().into(),
                stream_cb,
                move |err| {
                    stream_healthy_for_error.store(false, Ordering::Release);
                    log::error!("Stream error: {}; marking microphone stream unhealthy", err);
                },
                None,
            )
            .map_err(Into::into)
    }

    fn get_preferred_config(device: &cpal::Device) -> Result<cpal::SupportedStreamConfig> {
        // Use device default — do NOT force 16kHz, which changes WASAPI shared-mode
        // clock and causes audio drift in other apps (video playback desync).
        // Resampling to 16kHz is handled by FrameResampler in the consumer loop.
        Ok(device.default_input_config()?)
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Consumer loop that processes audio frames with VAD
fn run_consumer(
    in_sample_rate: u32,
    vad: Option<Arc<Mutex<Box<dyn VoiceActivityDetector>>>>,
    sample_rx: mpsc::Receiver<AudioChunk>,
    cmd_rx: mpsc::Receiver<Cmd>,
    app_handle: AppHandle,
    stop_flag: Arc<AtomicBool>,
) {
    let mut frame_resampler = FrameResampler::new(
        in_sample_rate as usize,
        WHISPER_SAMPLE_RATE,
        Duration::from_millis(32), // v6.x models use 512 samples = 32ms at 16kHz
    );

    let mut processed_samples = Vec::<f32>::new();
    let mut recording = false;
    let mut last_vad_status = false;

    // Legacy native-model streaming state. Personal/cloud builds do not compile it.
    #[cfg(feature = "local-asr")]
    let mut stream_router: Option<Arc<StreamRouter>> = None;
    #[cfg(feature = "local-asr")]
    let mut stream_active: Arc<AtomicBool>;
    #[cfg(feature = "local-asr")]
    let mut stream_worker_handle: Option<std::thread::JoinHandle<()>> = None;
    let mut streaming_mode = false;
    let mut use_streaming_channel = false; // 是否使用流式通道（基于模型能力）
    let mut realtime_settings: Option<super::realtime::Settings> = None;
    let mut realtime_stream: Option<super::realtime::Stream> = None;
    let mut first_input_since: Option<Instant> = None;
    let mut segment_buffer = Vec::<f32>::new(); // Current segment being collected
    let mut in_speech_segment = false; // Track if we're currently in a speech segment
    let mut soft_threshold_active = false;
    let mut current_soft_threshold_secs = SOFT_THRESHOLD_SECS;
    let mut current_hard_threshold_secs = HARD_THRESHOLD_SECS;
    let mut api_asr_mode = false;
    let mut rolling_asr_context = String::new();

    // 全量录音 buffer（共享 Arc，供 Worker 提取分段）
    let full_recording: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let mut current_scene_id: String = String::new(); // 当前场景 ID
    let mut recording_start_time: Option<std::time::Instant> = None; // 录音开始时间（用于计算总时长）

    // ===== Partial/Final 实时转录状态变量 =====
    /// 当前语音片段索引
    let mut partial_segment_index: u32 = 0;

    /// 版本号计数器（递增，用于防止旧结果覆盖新结果）
    let mut recognition_version: u32 = 0;

    /// Monotonic recording generation used to reject late results from an older
    /// recording after cancel/stop followed by a new start.
    let mut recognition_session_id: u64 = 0;
    let mut live = Arc::new(AtomicBool::new(false));
    let mut segments = super::recovery::Segments::default();

    /// 下一次 Partial 触发的样本位置
    let mut next_partial_sample: usize = 0;

    /// 语音开始的样本位置
    let mut speech_start_sample: usize = 0;

    /// 总共处理的样本数
    let mut total_samples_processed: usize = 0;

    /// 是否正在语音中
    let mut speech_started: bool = false;

    /// 识别结果接收通道
    let (recognition_tx, recognition_rx): (mpsc::Sender<RecognitionResult>, mpsc::Receiver<RecognitionResult>) = mpsc::channel();

    /// 当前活跃的识别线程数量
    let mut active_recognition_threads: usize = 0;
    // A previous HTTP call can outlive a stop deadline. Keep at most one
    // extra worker for that case, without making a new session wait for it.
    let mut current_threads: usize = 0;

    /// 待处理的识别任务队列
    let mut pending_queue = PendingTaskQueue::new(MAX_PENDING_QUEUE_SIZE);

    fn tail_chars(text: &str, max_chars: usize) -> String {
        let total = text.chars().count();
        if total <= max_chars {
            return text.to_string();
        }
        text.chars().skip(total - max_chars).collect()
    }

    /// Helper function to reset VAD sensitivity to Normal mode
    /// Returns true if sensitivity was reset, false if already normal
    fn reset_vad_sensitivity(
        soft_threshold_active: &mut bool,
        vad: &Option<Arc<Mutex<Box<dyn VoiceActivityDetector>>>>,
        context: &str,
    ) -> bool {
        if *soft_threshold_active {
            *soft_threshold_active = false;
            if let Some(vad_arc) = vad {
                let mut det = vad_arc.lock().unwrap();
                det.adjust_sensitivity(SensitivityLevel::Normal);
            }
            log::info!(
                "[Streaming] {}: VAD sensitivity restored to Normal",
                context
            );
            true
        } else {
            false
        }
    }

    #[derive(Clone, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct CloudStreamingErrorEvent {
        error: String,
        saved_text: String,
        recoverable: bool,
    }

    fn emit_cloud_streaming_error(app_handle: &AppHandle, error_message: &str, recoverable: bool) {
        log::error!("[CloudASR] streaming recognition error: {}", error_message);
        let event = CloudStreamingErrorEvent {
            error: error_message.to_string(),
            saved_text: String::new(),
            recoverable,
        };
        // Window targeting does not isolate global listeners. Both windows
        // must distinguish a retained segment from a terminal stream error.
        let result = app_handle.emit("streaming-error", event);
        if let Err(e) = result {
            log::error!("[CloudASR] Failed to emit streaming-error event: {}", e);
        }
    }

    fn apply_segment_result(
        segments: &mut super::recovery::Segments,
        recognition: &RecognitionResult,
        app: &AppHandle,
    ) {
        if recognition.kind != RecognitionKind::Final { return; }
        if let Some(error) = &recognition.error {
            log::warn!("[CloudASR] Unresolved segment index={} duration_ms={}",
                recognition.segment_index, recognition.end_ms.saturating_sub(recognition.start_ms));
            emit_cloud_streaming_error(app, error, segments.is_pending(recognition.segment_index));
        } else {
            segments.resolved(recognition.segment_index, &recognition.text);
        }
    }

    /// 生成并行识别任务（用于 Partial/Final 实时转录）
    fn spawn_recognition_task(
        tx: &mpsc::Sender<RecognitionResult>,
        task: RecognitionTask,
        app_handle: &AppHandle,
        scene_id: &str,
        previous_context: Option<String>,
        live: Arc<AtomicBool>,
    ) {
        let tx = tx.clone();
        let app_handle = app_handle.clone();
        let scene_id = scene_id.to_string();
        let session_id = task.session_id;
        let segment_index = task.segment_index;
        let version = task.version;
        let kind = task.kind;
        let start_ms = task.start_ms;
        let end_ms = task.end_ms;
        let samples = task.samples;
        let realtime = task.realtime;
        let audio_ms = (samples.len() / 16) as u64;

        std::thread::spawn(move || {
            let task_start = std::time::Instant::now();
            log::debug!(
                "[RecognitionTask] 🟠 任务启动: segment={}, kind={:?}, 音频 {}ms",
                segment_index, kind, audio_ms
            );

            // 获取 AppServices
            let services = app_handle.try_state::<crate::config::AppServices>();

            let mut error = None;
            let text = if let Some(services) = services {
                match crate::commands::transcribe::transcribe_recording_segment(
                    &services,
                    &samples,
                    &scene_id,
                    Some(&app_handle),
                    previous_context.as_deref(),
                    (kind == RecognitionKind::Final).then_some(live.as_ref()),
                    realtime,
                ) {
                    Ok(result) => {
                        // 记录性能数据
                        if let Some(perf_state) = app_handle.try_state::<crate::commands::performance::PerformanceState>() {
                            perf_state.0.record(
                                &result.model_id,
                                &result.device,
                                result.audio_duration_ms as f64 / 1000.0,
                                result.transcribe_time_ms as f64 / 1000.0,
                            );
                        }
                        result.text
                    }
                    Err(e) => {
                        // Only the consumer may notify after checking the session.
                        error = Some(e);
                        String::new()
                    }
                }
            } else {
                error = Some("Speech recognition service is unavailable".into());
                String::new()
            };

            let total_ms = task_start.elapsed().as_millis();
            log::debug!(
                "[RecognitionTask] 🟢 任务完成: segment={}, 总耗时 {}ms (音频 {}ms, 比值 {:.2}x)",
                segment_index, total_ms, audio_ms,
                total_ms as f64 / audio_ms.max(1) as f64
            );

            let result = RecognitionResult {
                session_id,
                kind,
                segment_index,
                version,
                text,
                error,
                start_ms,
                end_ms,
            };

            if tx.send(result).is_err() {
                log::error!("[Partial/Final] Failed to send recognition result");
            }
        });
    }

    fn handle_frame(
        samples: &[f32],
        recording: bool,
        vad: &Option<Arc<Mutex<Box<dyn VoiceActivityDetector>>>>,
        out_buf: &mut Vec<f32>,
    ) -> Option<(bool, usize)> {
        // 返回 (is_voice, 新增数据长度)
        if !recording {
            return None;
        }

        let prev_len = out_buf.len();

        if let Some(vad_arc) = vad {
            let mut det = vad_arc.lock().unwrap();
            let result = det.push_frame(samples);
            match result {
                Ok(VadFrame::Speech(buf)) => {
                    out_buf.extend_from_slice(buf);
                    Some((true, out_buf.len() - prev_len))
                }
                Ok(VadFrame::Noise) => Some((false, 0)),
                Err(e) => {
                    log::error!("[VAD] push_frame error: {:?}", e);
                    // Fallback: treat as speech to avoid losing audio
                    out_buf.extend_from_slice(samples);
                    Some((true, out_buf.len() - prev_len))
                }
            }
        } else {
            out_buf.extend_from_slice(samples);
            Some((true, out_buf.len() - prev_len))
        }
    }

    /// Get duration in seconds from sample count
    fn get_duration_secs(samples: &[f32]) -> f64 {
        samples.len() as f64 / WHISPER_SAMPLE_RATE as f64
    }

    let mut idle_since = Instant::now();
    loop {
        // While idle the audio callback only updates its heartbeat. Block on
        // commands, not audio, so Start and Shutdown can wake us immediately.
        let mut idle_cmd = None;
        let raw = if !recording {
            let remaining = Duration::from_secs(STANDBY_SECONDS).saturating_sub(idle_since.elapsed());
            if remaining.is_zero() {
                return;
            }
            match cmd_rx.recv_timeout(remaining) {
                Ok(cmd) => idle_cmd = Some(cmd),
                Err(_) => {
                    log::info!(target: "voconly::mic_metrics", "[Mic] standby_closed");
                    return;
                }
            }
            Vec::new()
        } else {
            match sample_rx.recv_timeout(Duration::from_millis(MAX_RECV_TIMEOUT_MS)) {
                Ok(AudioChunk::Samples(samples)) => samples,
                Ok(AudioChunk::EndOfStream) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    log::error!("Audio stream timeout after {}ms", MAX_RECV_TIMEOUT_MS);
                    break;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };

        if !raw.is_empty() {
            if let Some(armed) = first_input_since.take() {
                log::info!(target: "voconly::mic_metrics",
                    "[Mic] armed_to_first_input_ms={}", armed.elapsed().as_millis());
            }
        }

        // Process audio frames through VAD
        frame_resampler.push(&raw, &mut |frame: &[f32]| {
            log::debug!("[VAD] Frame generated: {} samples", frame.len());
            if let Some((is_voice, added_len)) = handle_frame(frame, recording, &vad, &mut processed_samples) {
                // 【分流逻辑】根据 use_streaming_channel 决定处理方式
                // use_streaming_channel = true: 流式模式，跳过分段逻辑，直接送入流式模型
                // streaming_mode = true: 分段模式，使用 VAD 分段后批量转录
                if use_streaming_channel && recording {
                    #[cfg(feature = "local-asr")]
                    {
                        // Native-model streaming is retained only for legacy opt-in builds.
                        log::debug!("[Streaming] Feeding frame: {} samples", frame.len());
                        full_recording.lock().unwrap().extend_from_slice(frame);
                        if let Some(ref router) = stream_router {
                            router.feed(frame);
                        }
                    }
                } else if streaming_mode && recording {
                    // 分段模式：现有逻辑（完全保持不变）
                    if is_voice && added_len > 0 {
                        // 从 processed_samples 中提取新增的数据（包含 prefill 缓冲）
                        // 这确保了 onset 触发时的 prefill 缓冲被包含在 segment 中
                        let start_idx = processed_samples.len() - added_len;
                        let new_samples = &processed_samples[start_idx..];
                        segment_buffer.extend_from_slice(new_samples);
                        if let Some(settings) = &realtime_settings {
                            realtime_stream.get_or_insert_with(|| settings.start()).append(&segment_buffer);
                        }

                        // 累积音频到全量录音 buffer（供 Worker 提取分段）
                        full_recording.lock().unwrap().extend_from_slice(new_samples);

                        in_speech_segment = true;

                        // ===== Partial/Final: 检测语音开始 =====
                        if !speech_started {
                            speech_started = true;
                            speech_start_sample = total_samples_processed;
                            next_partial_sample = total_samples_processed + PARTIAL_INTERVAL_SAMPLES;
                            log::debug!("[Partial/Final] Speech started at sample {}, next_partial={}", speech_start_sample, next_partial_sample);
                        }

                        // ===== Partial/Final: 更新样本计数 =====
                        total_samples_processed += added_len;

                        // ===== Partial/Final: Partial 识别触发 =====
                        if ENABLE_BATCH_PARTIAL_PREVIEW
                            && speech_started
                            && total_samples_processed >= next_partial_sample
                        {
                            log::debug!("[Partial/Final] Partial trigger condition met: total_samples={}, next_partial={}",
                                total_samples_processed, next_partial_sample);

                            // 递增版本号
                            recognition_version += 1;
                            let task = RecognitionTask {
                                realtime: None,
                                session_id: recognition_session_id,
                                samples: Arc::from(segment_buffer.as_slice()),
                                kind: RecognitionKind::Partial,
                                segment_index: partial_segment_index,
                                version: recognition_version,
                                start_ms: samples_to_ms(speech_start_sample),
                                end_ms: samples_to_ms(total_samples_processed),
                            };

                            // 放入队列（同 index 替换，队列满时替换尾部）
                            pending_queue.push(task);
                            log::debug!("[Partial/Final] Queued partial recognition, index={}, version={}, buffer_len={}",
                                partial_segment_index, recognition_version, segment_buffer.len());

                            next_partial_sample += PARTIAL_INTERVAL_SAMPLES;
                        }

                        let segment_duration = get_duration_secs(&segment_buffer);
                        log::debug!("[Streaming] Voice detected, added {} samples, segment_buffer now {} samples ({:.2}s)",
                            added_len, segment_buffer.len(), segment_duration);

                        // 【软阈值】超过30秒后，调整VAD更敏感（更容易触发分段）
                        if segment_duration >= current_soft_threshold_secs && !soft_threshold_active {
                            soft_threshold_active = true;
                            log::info!("[Streaming] Soft threshold activated ({:.2}s >= {:.2}s), adjusting VAD sensitivity",
                                segment_duration, current_soft_threshold_secs);

                            // 动态调整VAD敏感度
                            if let Some(vad_arc) = &vad {
                                let mut det = vad_arc.lock().unwrap();
                                det.adjust_sensitivity(SensitivityLevel::High);
                            }
                        }

                        // 【硬阈值】超过阈值后，强制分段（不停止录音）
                        // 这防止用户一直说话不停顿导致音频过长影响ASR识别
                        if segment_duration >= current_hard_threshold_secs {
                            log::info!("[Streaming] Hard threshold triggered ({:.2}s >= {:.2}s), forcing segment emit",
                                segment_duration, current_hard_threshold_secs);

                            // ===== Partial/Final: 触发 Final 识别 =====
                            // 硬阈值分段时，发送 Final 识别结果
                            if speech_started && !segment_buffer.is_empty() {
                                recognition_version += 1;
                                let task = RecognitionTask {
                                    realtime: realtime_stream.take(),
                                    session_id: recognition_session_id,
                                    samples: Arc::from(segment_buffer.as_slice()),
                                    kind: RecognitionKind::Final,
                                    segment_index: partial_segment_index,
                                    version: recognition_version,
                                    start_ms: samples_to_ms(speech_start_sample),
                                    end_ms: samples_to_ms(total_samples_processed),
                                };

                                // 放入队列
                                if api_asr_mode {
                                    segments.queued(task.segment_index, task.samples.clone());
                                }
                                pending_queue.push(task);
                                log::debug!("[Partial/Final] Hard threshold: queued final recognition, index={}, version={}, buffer_len={}",
                                    partial_segment_index, recognition_version, segment_buffer.len());
                            }

                            // 清理 buffer（已通过 Final 识别处理）
                            full_recording.lock().unwrap().clear();
                            segment_buffer.clear();
                            processed_samples.clear();

                            // 重置软阈值状态和VAD敏感度
                            reset_vad_sensitivity(&mut soft_threshold_active, &vad, "Hard threshold");

                            // 重置 Partial/Final 状态，准备下一个片段
                            if speech_started {
                                partial_segment_index += 1;
                                speech_started = false;
                                log::info!("[Partial/Final] Hard threshold: reset state, next segment will use index={}", partial_segment_index);
                            }

                            // 注意：不设置 in_speech_segment = false，因为用户还在说话
                            // VAD 状态保持 true，继续累积新的语音帧
                        }
                    } else if in_speech_segment {
                        // Transition from speech to silence - segment boundary detected.
                        in_speech_segment = false;
                        let segment_duration = get_duration_secs(&segment_buffer);
                        log::info!("[Streaming] Speech ended (is_voice=false, in_speech_segment -> false), segment_buffer has {} samples ({:.2}s)",
                            segment_buffer.len(), segment_duration);

                        // API-first mode keeps very short utterances buffered across
                        // natural pauses. This gives gpt-transcribe enough acoustic
                        // and semantic context without losing short commands: Stop
                        // still flushes any buffered audio immediately.
                        let defer_short_api_segment = api_asr_mode
                            && speech_started
                            && !segment_buffer.is_empty()
                            && segment_duration < API_MIN_FINAL_SEGMENT_SECS;

                        if defer_short_api_segment {
                            log::info!(
                                "[Streaming] Deferring short API segment ({:.2}s < {:.2}s) until more speech or Stop",
                                segment_duration,
                                API_MIN_FINAL_SEGMENT_SECS
                            );
                        } else {
                            // ===== Partial/Final: Final 识别触发 =====
                            if speech_started && !segment_buffer.is_empty() {
                                recognition_version += 1;
                                let task = RecognitionTask {
                                    realtime: realtime_stream.take(),
                                    session_id: recognition_session_id,
                                    samples: Arc::from(segment_buffer.as_slice()),
                                    kind: RecognitionKind::Final,
                                    segment_index: partial_segment_index,
                                    version: recognition_version,
                                    start_ms: samples_to_ms(speech_start_sample),
                                    end_ms: samples_to_ms(total_samples_processed),
                                };

                                if api_asr_mode {
                                    segments.queued(task.segment_index, task.samples.clone());
                                }
                                pending_queue.push(task);
                                log::info!("[Partial/Final] Queued final recognition, index={}, version={}, buffer_len={}",
                                    partial_segment_index, recognition_version, segment_buffer.len());

                                partial_segment_index += 1;
                                speech_started = false;
                            }

                            // Clear only after a segment has actually been sent.
                            if !segment_buffer.is_empty() {
                                full_recording.lock().unwrap().clear();
                                segment_buffer.clear();
                                processed_samples.clear();
                                reset_vad_sensitivity(&mut soft_threshold_active, &vad, "Segment sent");
                            }
                        }
                    }
                }  // end of else if streaming_mode && recording

                // 【分离】VAD 状态发送 - 始终运行（用于波形动画和状态指示器）
                // 这部分不受 streaming_mode 影响，只要 recording 就发送
                if recording {
                    // 处理 voice=false（用户停顿）
                    // 检测从 speech 到 silence 的转变
                    if !is_voice && last_vad_status {
                        last_vad_status = false;
                        log::info!("[TIMING] [Capture] 发送 vad-status=false 事件 - at: {}ms", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
                        log::info!("[VAD] Speech ended, sending vad-status=false to float-panel");
                        let _ = app_handle.emit_to("float-panel", "vad-status", VadStatus { is_voice: false });
                    }

                    // 处理 voice=true（用户说话）
                    if is_voice && !last_vad_status {
                        last_vad_status = true;
                        log::info!("[TIMING] [Capture] 发送 vad-status=true 事件 - at: {}ms", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
                        log::info!("[VAD] Voice detected, sending vad-status=true to float-panel");
                        let _ = app_handle.emit_to("float-panel", "vad-status", VadStatus { is_voice: true });
                    }
                }
            }
        });

        // ===== Partial/Final: 处理识别结果 =====
        while let Ok(recognition) = recognition_rx.try_recv() {
            // This counter tracks real in-flight work across recording sessions.
            active_recognition_threads = active_recognition_threads.saturating_sub(1);

            if recognition.session_id != recognition_session_id {
                log::debug!(
                    "[Queue] Ignoring stale recognition result: result_session={}, current_session={}, active_threads={}",
                    recognition.session_id,
                    recognition_session_id,
                    active_recognition_threads
                );
                continue;
            }

            current_threads = current_threads.saturating_sub(1);
            apply_segment_result(&mut segments, &recognition, &app_handle);
            match recognition.kind {
                RecognitionKind::Partial => {
                    // 发送 Partial 事件
                    let event = StreamingPartialEvent {
                        segment_index: recognition.segment_index,
                        version: recognition.version,
                        text: recognition.text.clone(),
                        start_ms: recognition.start_ms,
                        end_ms: recognition.end_ms,
                    };
                    let _ = app_handle.emit_to("float-panel", "streaming-partial-update", &event);
                    log::debug!("[Partial/Final] Partial result: index={}, version={}, chars={}",
                        recognition.segment_index, recognition.version, recognition.text.chars().count());
                }
                RecognitionKind::Final => {
                    // 发送 Final 事件
                    let event = StreamingFinalEvent {
                        segment_index: recognition.segment_index,
                        version: recognition.version,
                        text: recognition.text.clone(),
                        start_ms: recognition.start_ms,
                        end_ms: recognition.end_ms,
                    };
                    let _ = app_handle.emit_to("float-panel", "streaming-final-update", &event);
                    log::debug!("[Partial/Final] Final result: index={}, version={}, chars={}",
                        recognition.segment_index, recognition.version, recognition.text.chars().count());

                    // 【新增】追加到后端 preview_text
                    if !recognition.text.is_empty() {
                        if let Some(state) = app_handle.try_state::<crate::AppState>() {
                            if let Ok(mut preview) = state.preview_text.lock() {
                                if !preview.is_empty() {
                                    preview.push(' ');
                                }
                                preview.push_str(&recognition.text);
                                log::info!("[Partial/Final] Appended to preview_text, total {} chars", preview.chars().count());
                            }
                        }

                        if !rolling_asr_context.is_empty() {
                            rolling_asr_context.push(' ');
                        }
                        rolling_asr_context.push_str(&recognition.text);
                        rolling_asr_context =
                            tail_chars(&rolling_asr_context, API_ROLLING_CONTEXT_CHARS);
                    }

                    // 【新增】发送 transcription-result 事件（状态指示器需要）
                    let _ = app_handle.emit("transcription-result", TranscriptionText {
                        text: recognition.text.clone(),
                        duration: (recognition.end_ms - recognition.start_ms) as f64 / 1000.0,
                    });
                }
            }
            log::debug!("[Queue] 任务结束, active_threads={}", active_recognition_threads);
        }

        // ===== Partial/Final: 从队列取任务执行 =====
        // 如果有空闲 Worker 且队列不为空，启动新任务
        while current_threads < MAX_PARALLEL_RECOGNITIONS && active_recognition_threads < MAX_PARALLEL_RECOGNITIONS + 1 && !pending_queue.is_empty() {
            if let Some(task) = pending_queue.pop() {
                let previous_context = if rolling_asr_context.is_empty() {
                    None
                } else {
                    Some(tail_chars(&rolling_asr_context, API_ROLLING_CONTEXT_CHARS))
                };
                spawn_recognition_task(
                    &recognition_tx,
                    task,
                    &app_handle,
                    &current_scene_id,
                    previous_context,
                    live.clone(),
                );
                active_recognition_threads += 1;
                current_threads += 1;
                log::debug!("[Queue] Started task from queue, active_threads={}, queue_size={}",
                    active_recognition_threads, pending_queue.tasks.len());
            }
        }

        // Check for commands
        while let Some(cmd) = idle_cmd.take().or_else(|| cmd_rx.try_recv().ok()) {
            match cmd {
                Cmd::Start(scene_id, start_reply) => {
                    live.store(false, Ordering::Release);
                    realtime_stream = None;
                    realtime_settings = None;
                    live = Arc::new(AtomicBool::new(true));
                    segments = super::recovery::Segments::default();
                    current_threads = 0;
                    recognition_session_id = recognition_session_id.wrapping_add(1);
                    rolling_asr_context.clear();
                    current_soft_threshold_secs = SOFT_THRESHOLD_SECS;
                    current_hard_threshold_secs = HARD_THRESHOLD_SECS;
                    api_asr_mode = false;
                    // A previous session may have a late end marker or FFT tail.
                    while sample_rx.try_recv().is_ok() {}
                    frame_resampler.reset();
                    processed_samples.clear();
                    recording = true;
                    last_vad_status = false;
                    in_speech_segment = false;
                    segment_buffer.clear();
                    current_scene_id = scene_id.clone(); // 保存 scene_id
                    recording_start_time = Some(std::time::Instant::now()); // 记录音开始时间
                    full_recording.lock().unwrap().clear(); // 清空全量录音

                    // 【修复】清空预览文本缓存，防止历史文本残留
                    if let Some(state) = app_handle.try_state::<crate::AppState>() {
                        if let Ok(mut preview) = state.preview_text.lock() {
                            preview.clear();
                            log::info!("[Capture] 预览文本缓存已清空");
                        }
                    }

                    if let Some(v) = &vad {
                        v.lock().unwrap().reset();
                    }

                    // ===== Partial/Final: 重置状态变量 =====
                    partial_segment_index = 0;
                    recognition_version = 0;
                    next_partial_sample = 0;
                    speech_start_sample = 0;
                    total_samples_processed = 0;
                    speech_started = false;
                    // Keep in-flight worker count across sessions; stale tasks still consume the single worker until they actually finish.
                    pending_queue.clear();

                    // Personal build always uses Cloud ASR. Native GGUF streaming
                    // remains compiled only when the legacy local-asr feature is explicitly enabled.
                    use_streaming_channel = false;

                    // 从 AppState 读取 streaming_mode 设置（Cloud ASR 分段预览）
                    if let Some(state) = app_handle.try_state::<crate::AppState>() {
                        if let Ok(mode) = state.streaming_mode.lock() {
                            streaming_mode = *mode;
                            log::info!("[Capture] streaming_mode from AppState: {}", streaming_mode);
                        }
                    }

                    let api_asr_enabled = app_handle
                        .try_state::<crate::config::AppServices>()
                        .and_then(|services| {
                            services.config.lock().ok().map(|config| config.asr_api.enabled)
                        })
                        .unwrap_or(false);

                    if api_asr_enabled {
                        api_asr_mode = true;
                        current_soft_threshold_secs = API_SOFT_THRESHOLD_SECS;
                        current_hard_threshold_secs = API_HARD_THRESHOLD_SECS;
                        log::info!("[Capture] Cloud ASR mode active");
                    }

                    #[cfg(feature = "local-asr")]
                    if !api_asr_enabled {
                        if let Some(services) = app_handle.try_state::<crate::config::AppServices>() {
                            if let Ok(model_manager_guard) = services.model_manager.lock() {
                                if let Some(model_manager) = model_manager_guard.as_ref() {
                                    if let Some(model_path) = model_manager.get_model_path_for_scene(&scene_id) {
                                        let caps = probe_gguf_capabilities(&model_path);
                                        use_streaming_channel = caps.supports_streaming.unwrap_or(false);
                                        if use_streaming_channel {
                                            let router = Arc::new(StreamRouter::new());
                                            let rx = router.open();
                                            let model_manager_arc = services.model_manager.clone();
                                            stream_active = Arc::new(AtomicBool::new(false));
                                            let worker = std::thread::spawn({
                                                let model_manager = model_manager_arc;
                                                let app_handle = app_handle.clone();
                                                let scene_id = scene_id.clone();
                                                let stream_active = stream_active.clone();
                                                move || run_stream_worker(
                                                    model_manager,
                                                    rx,
                                                    app_handle,
                                                    scene_id,
                                                    stream_active,
                                                )
                                            });
                                            stream_router = Some(router);
                                            stream_worker_handle = Some(worker);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    log::info!("[Capture] Recording started (streaming_mode: {}, use_streaming_channel: {}, scene: {})",
                        streaming_mode, use_streaming_channel, current_scene_id);
                    first_input_since = Some(Instant::now());
                    stop_flag.store(false, Ordering::Release);
                    let _ = start_reply.send(Ok(()));
                    // Capture is armed before any network setup. No socket,
                    // audio or vocabulary goes out while the mic is on standby.
                    if api_asr_enabled && streaming_mode {
                        realtime_settings = app_handle.try_state::<crate::config::AppServices>()
                            .and_then(|services| {
                                let config = services.config.lock().ok()?;
                                if !config.asr_api.realtime { return None; }
                                let prompt = crate::commands::transcribe::build_gpt_transcribe_prompt(
                                    &config.user_dictionary, None, false,
                                );
                                super::realtime::Settings::new(&config.asr_api, prompt)
                            });
                    }
                }
                Cmd::Stop(reply_tx) => {
                    recording = false;
                    stop_flag.store(true, Ordering::Release);
                    log::info!(
                        "[Capture] Stop command received, streaming_mode: {}, use_streaming_channel: {}",
                        streaming_mode, use_streaming_channel
                    );
                    log::info!(
                        "[Capture] processed_samples: {} samples ({:.2}s), memory: ~{:.2} MB",
                        processed_samples.len(),
                        get_duration_secs(&processed_samples),
                        processed_samples.len() * 4 / 1024 / 1024 // f32 = 4 bytes
                    );

                    // Stop the producer first, then include queued input and
                    // the padded resampler tail BEFORE freezing the final segment.
                    {
                        let mut drain = |frame: &[f32]| {
                            if let Some((true, added)) = handle_frame(frame, true, &vad, &mut processed_samples) {
                                if streaming_mode && !use_streaming_channel && added > 0 {
                                    if !speech_started {
                                        speech_started = true;
                                        speech_start_sample = total_samples_processed;
                                    }
                                    total_samples_processed += added;
                                    let tail = &processed_samples[processed_samples.len() - added..];
                                    segment_buffer.extend_from_slice(tail);
                                    if let Some(stream) = &mut realtime_stream {
                                        stream.append(&segment_buffer);
                                    }
                                }
                            }
                        };
                        while let Ok(AudioChunk::Samples(remaining)) =
                            sample_rx.recv_timeout(Duration::from_millis(50))
                        {
                            frame_resampler.push(&remaining, &mut drain);
                        }
                        frame_resampler.finish(&mut drain);
                    }

                    // Native local-model streaming stop path.
                    if use_streaming_channel {
                        #[cfg(feature = "local-asr")]
                        {
                        log::info!("[Capture] Stopping streaming transcription session");

                        // 发送 Finalize 命令并等待最终结果
                        if let Some(ref router) = stream_router {
                            if let Some(tx) = router.take() {
                                let (finalize_reply, finalize_rx) = mpsc::channel();
                                let _ = tx.send(StreamCmd::Finalize(finalize_reply));

                                // 等待最终结果
                                match finalize_rx.recv_timeout(Duration::from_secs(30)) {
                                    Ok(Some(text)) => {
                                        // 注意：run_stream_worker 已经发送了 streaming-text-update 事件
                                        // 这里只需要更新后端的 preview_text 状态
                                        log::info!(
                                            "[Capture] Stream finalized with text: {} chars",
                                            text.chars().count()
                                        );

                                        // 更新后端的 preview_text 状态（用于 get_preview_text 命令）
                                        if let Some(state) =
                                            app_handle.try_state::<crate::AppState>()
                                        {
                                            if let Ok(mut preview) = state.preview_text.lock() {
                                                *preview = text.clone();
                                                log::info!(
                                                    "[Capture] Updated preview_text to {} chars",
                                                    text.chars().count()
                                                );
                                            }
                                        }
                                    }
                                    Ok(None) => {
                                        // 不支持流式，fallback 到批量转录
                                        log::warn!("[Capture] Stream returned None, falling back to batch transcription");
                                        // TODO: 实现批量转录 fallback
                                    }
                                    Err(e) => {
                                        log::error!("[Capture] Stream finalize timeout: {}", e);
                                    }
                                }
                            }
                        }

                        // 等待 worker 线程结束
                        if let Some(handle) = stream_worker_handle.take() {
                            let _ = handle.join();
                            log::info!("[Capture] Stream worker thread joined");
                        }

                        // 清理状态
                        stream_router = None;

                        // 计算录音总时长
                        let recording_duration = recording_start_time
                            .map(|t| t.elapsed().as_secs_f64())
                            .unwrap_or(0.0);

                        // 发送停止事件（流式模式没有待处理时长）
                        let _ = app_handle.emit(
                            "streaming-recording-stopped",
                            StreamingRecordingStopped {
                                pending_duration_secs: 0.0,
                                recording_duration_secs: recording_duration,
                            },
                        );

                        log::info!("[Capture] Streaming transcription stopped");

                        // 重置 VAD 敏感度
                        reset_vad_sensitivity(&mut soft_threshold_active, &vad, "Stop (streaming)");

                        }
                    } else if streaming_mode {
                        log::info!("[Streaming] segment_buffer: {} samples ({:.2}s)",
                            segment_buffer.len(), get_duration_secs(&segment_buffer));

                        // 如果有剩余的 segment_buffer，触发 Final 识别
                        if !segment_buffer.is_empty() && speech_started {
                            log::info!(
                                "[Streaming] Triggering final recognition on stop: {:.2}s",
                                get_duration_secs(&segment_buffer)
                            );

                            recognition_version += 1;
                            let task = RecognitionTask {
                                realtime: realtime_stream.take(),
                                session_id: recognition_session_id,
                                samples: Arc::from(segment_buffer.as_slice()),
                                kind: RecognitionKind::Final,
                                segment_index: partial_segment_index,
                                version: recognition_version,
                                start_ms: samples_to_ms(speech_start_sample),
                                end_ms: samples_to_ms(total_samples_processed),
                            };

                            if api_asr_mode {
                                segments.queued(task.segment_index, task.samples.clone());
                            }
                            pending_queue.push(task);
                            log::info!("[Partial/Final] Stop: queued final recognition, index={}, version={}, buffer_len={}",
                                partial_segment_index, recognition_version, segment_buffer.len());
                        }

                        // 等待所有识别任务完成（包括队列中的和正在执行的）
                        // 必须同时检查：1) 队列非空 2) 有活跃线程
                        // 否则队列中的任务可能永远不会被启动
                        // Long recordings may leave multiple final segments queued.
                        // The previous 10s ceiling silently abandoned the tail.
                        let seconds = recording_start_time.map(|t| t.elapsed().as_secs()).unwrap_or_default();
                        let outstanding = current_threads + pending_queue.tasks.len();
                        let max_wait = super::recovery::stop_budget(api_asr_mode, seconds, outstanding);
                        log::info!(target:"voconly::mic_metrics",
                            "[Workflow] asr_stop_budget_s={} recording_s={} outstanding={}",
                            max_wait.as_secs(), seconds, outstanding);
                        let start = std::time::Instant::now();
                        let mut last_log_time = start;

                        loop {
                            // 先尝试从队列取任务执行（如果还有空闲 Worker）
                            while current_threads < MAX_PARALLEL_RECOGNITIONS && active_recognition_threads < MAX_PARALLEL_RECOGNITIONS + 1 && !pending_queue.is_empty() {
                                if let Some(task) = pending_queue.pop() {
                                    let previous_context = if rolling_asr_context.is_empty() {
                                        None
                                    } else {
                                        Some(tail_chars(&rolling_asr_context, API_ROLLING_CONTEXT_CHARS))
                                    };
                                    spawn_recognition_task(
                                        &recognition_tx,
                                        task,
                                        &app_handle,
                                        &current_scene_id,
                                        previous_context,
                                        live.clone(),
                                    );
                                    active_recognition_threads += 1;
                                    current_threads += 1;
                                    log::info!("[Stop] Started queued task, active_threads={}", active_recognition_threads);
                                }
                            }

                            // Wake on completion instead of adding a 50 ms
                            // polling tick to every final transcript.
                            if let Some(recognition) = (current_threads > 0 || !pending_queue.is_empty())
                                .then(|| recognition_rx.recv_timeout(Duration::from_millis(100)).ok()).flatten()
                            {
                                active_recognition_threads = active_recognition_threads.saturating_sub(1);

                                if recognition.session_id != recognition_session_id {
                                    log::debug!(
                                        "[Stop] Ignoring stale recognition result: result_session={}, current_session={}, active_threads={}",
                                        recognition.session_id,
                                        recognition_session_id,
                                        active_recognition_threads
                                    );
                                    continue;
                                }

                                current_threads = current_threads.saturating_sub(1);
                                apply_segment_result(&mut segments, &recognition, &app_handle);
                                match recognition.kind {
                                    RecognitionKind::Partial => {
                                        let event = StreamingPartialEvent {
                                            segment_index: recognition.segment_index,
                                            version: recognition.version,
                                            text: recognition.text.clone(),
                                            start_ms: recognition.start_ms,
                                            end_ms: recognition.end_ms,
                                        };
                                        let _ = app_handle.emit_to("float-panel", "streaming-partial-update", &event);
                                    }
                                    RecognitionKind::Final => {
                                        let event = StreamingFinalEvent {
                                            segment_index: recognition.segment_index,
                                            version: recognition.version,
                                            text: recognition.text.clone(),
                                            start_ms: recognition.start_ms,
                                            end_ms: recognition.end_ms,
                                        };
                                        let _ = app_handle.emit_to("float-panel", "streaming-final-update", &event);

                                        if !recognition.text.is_empty() {
                                            if let Some(state) = app_handle.try_state::<crate::AppState>() {
                                                if let Ok(mut preview) = state.preview_text.lock() {
                                                    if !preview.is_empty() {
                                                        preview.push(' ');
                                                    }
                                                    preview.push_str(&recognition.text);
                                                    log::info!("[Stop] Appended to preview_text, chars={}", recognition.text.chars().count());
                                                }
                                            }

                                            if !rolling_asr_context.is_empty() {
                                                rolling_asr_context.push(' ');
                                            }
                                            rolling_asr_context.push_str(&recognition.text);
                                            rolling_asr_context =
                                                tail_chars(&rolling_asr_context, API_ROLLING_CONTEXT_CHARS);

                                            let _ = app_handle.emit("transcription-result", TranscriptionText {
                                                text: recognition.text.clone(),
                                                duration: (recognition.end_ms - recognition.start_ms) as f64 / 1000.0,
                                            });
                                        }
                                    }
                                }
                            }

                            // 检查是否所有任务都完成：队列为空 且 没有活跃线程
                            let queue_empty = pending_queue.is_empty();
                            let all_done = queue_empty && current_threads == 0;

                            if all_done {
                                log::info!("[Stop] All recognition tasks completed (queue empty, no active threads)");
                                break;
                            }

                            // 超时检查
                            if start.elapsed() >= max_wait {
                                log::warn!(
                                    "[Stop] Timeout waiting for recognition tasks: queue_size={}, active_threads={}",
                                    pending_queue.tasks.len(), active_recognition_threads
                                );
                                break;
                            }

                            // 每 500ms 打印一次进度日志
                            if last_log_time.elapsed() >= std::time::Duration::from_millis(500) {
                                log::info!(
                                    "[Stop] Waiting for tasks: queue_size={}, active_threads={}, elapsed={:.1}s",
                                    pending_queue.tasks.len(), active_recognition_threads, start.elapsed().as_secs_f64()
                                );
                                last_log_time = std::time::Instant::now();
                            }

                        }

                        // 清理 buffer
                        full_recording.lock().unwrap().clear();
                        segment_buffer.clear();
                        processed_samples.clear();

                        // Notify frontend that recording stopped
                        let recording_duration = recording_start_time
                            .map(|t| t.elapsed().as_secs_f64())
                            .unwrap_or(0.0);
                        let _ = app_handle.emit(
                            "streaming-recording-stopped",
                            StreamingRecordingStopped {
                                pending_duration_secs: 0.0,
                                recording_duration_secs: recording_duration,
                            },
                        );

                        // 重置 VAD 敏感度
                        reset_vad_sensitivity(&mut soft_threshold_active, &vad, "Stop");
                    }

                    // Freeze the ordered result before the UI can request it. Entries
                    // still pending at the Stop deadline are recoverable as well.
                    live.store(false, Ordering::Release);
                    realtime_stream = None;
                    realtime_settings = None;
                    pending_queue.clear();
                    app_handle.state::<Mutex<super::recovery::Inbox>>()
                        .lock().unwrap_or_else(|e| e.into_inner())
                        .finish(std::mem::take(&mut segments));
                    idle_since = Instant::now();
                    let _ = reply_tx.send(std::mem::take(&mut processed_samples));

                    #[cfg(feature = "local-asr")]
                    {
                        if let Some(services) = app_handle.try_state::<crate::config::AppServices>() {
                            if let Ok(model_manager_guard) = services.model_manager.lock() {
                                if let Some(model_manager) = model_manager_guard.as_ref() {
                                    if let Ok(model_id) = model_manager.get_global_asr_model() {
                                        model_manager.recreate_session(&model_id);
                                    }
                                }
                            }
                        }
                    }

                    // Any task that somehow outlives Stop (for example after the
                    // bounded wait above) must not be able to mutate the next session.
                    current_threads = 0;
                    recognition_session_id = recognition_session_id.wrapping_add(1);
                    log::info!("Recording stopped");
                }
                Cmd::Cancel => {
                    live.store(false, Ordering::Release);
                    realtime_stream = None;
                    realtime_settings = None;
                    segments = super::recovery::Segments::default();
                    // Invalidate any in-flight recognition task immediately.
                    current_threads = 0;
                    recognition_session_id = recognition_session_id.wrapping_add(1);
                    rolling_asr_context.clear();
                    recording = false;
                    stop_flag.store(true, Ordering::Release);
                    log::info!("[Capture] Cancel command received, discarding all audio data");

                    // 清空预览文本
                    if let Some(state) = app_handle.try_state::<crate::AppState>() {
                        if let Ok(mut preview) = state.preview_text.lock() {
                            preview.clear();
                        }
                    }

                    // 清空所有 buffer
                    processed_samples.clear();
                    segment_buffer.clear();
                    in_speech_segment = false;

                    // ===== Partial/Final: 重置状态变量 =====
                    partial_segment_index = 0;
                    recognition_version = 0;
                    next_partial_sample = 0;
                    speech_start_sample = 0;
                    total_samples_processed = 0;
                    speech_started = false;
                    // Keep in-flight worker count across sessions; stale tasks still consume the single worker until they actually finish.
                    pending_queue.clear();

                    // Reset VAD status
                    last_vad_status = false;
                    let _ = app_handle.emit_to(
                        "float-panel",
                        "vad-status",
                        VadStatus { is_voice: false },
                    );

                    // Notify frontend
                    let recording_duration = recording_start_time
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or(0.0);
                    let _ = app_handle.emit(
                        "streaming-recording-stopped",
                        StreamingRecordingStopped {
                            pending_duration_secs: 0.0,
                            recording_duration_secs: recording_duration,
                        },
                    );

                    // Reset VAD sensitivity
                    reset_vad_sensitivity(&mut soft_threshold_active, &vad, "Cancel");

                    #[cfg(feature = "local-asr")]
                    if use_streaming_channel {
                        // 发送 Cancel 命令到 worker（如果有）
                        if let Some(ref router) = stream_router {
                            if let Some(tx) = router.take() {
                                let _ = tx.send(StreamCmd::Cancel);
                                log::info!(
                                    "[Capture] Cancel: sent Cancel command to stream router"
                                );
                            }
                        }

                        // 等待 worker 线程结束
                        if let Some(handle) = stream_worker_handle.take() {
                            let _ = handle.join();
                            log::info!("[Capture] Cancel: stream worker thread joined");
                        }

                        stream_router = None;
                        log::info!("[Capture] Cancel: stream router cleared");
                    }

                    idle_since = Instant::now();
                    log::info!("Recording cancelled, all data discarded");
                }
                Cmd::SetStreamingMode(enabled) => {
                    streaming_mode = enabled;
                    log::info!("Streaming mode set to: {}", enabled);
                }
                Cmd::Shutdown => {
                    live.store(false, Ordering::Release);
                    stop_flag.store(true, Ordering::Release);
                    return;
                }
            }
        }
    }
}

/// VAD status event payload
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VadStatus {
    is_voice: bool,
}

/// Transcription text result event payload
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptionText {
    text: String,
    duration: f64,
}

/// Streaming recording stopped event payload
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamingRecordingStopped {
    /// Duration of audio still pending transcription (in seconds)
    pending_duration_secs: f64,
    /// Total recording duration from start to stop (in seconds)
    recording_duration_secs: f64,
}

/// Frame resampler for converting input sample rate to 16kHz
/// Uses rubato's Fft resampler for high-quality sinc interpolation
use rubato::{Fft, FixedSync, Resampler};
use audioadapter_buffers::direct::InterleavedSlice;

struct FrameResampler {
    resampler: Option<Fft<f32>>,
    input_rate: usize,
    output_rate: usize,
    frame_duration: Duration,
    input_buffer: Vec<f32>,
    frame_samples: usize,
}

impl FrameResampler {
    fn new(input_rate: usize, output_rate: usize, frame_duration: Duration) -> Self {
        let frame_samples = (input_rate as f64 * frame_duration.as_secs_f64()) as usize;

        // Create resampler only if rates differ
        let resampler = if input_rate != output_rate {
            Some(
                Fft::new(
                    input_rate,
                    output_rate,
                    frame_samples,
                    1, // mono
                    FixedSync::Input,
                )
                .expect("Failed to create FFT resampler"),
            )
        } else {
            None
        };

        Self {
            resampler,
            input_rate,
            output_rate,
            frame_duration,
            input_buffer: Vec::new(),
            frame_samples,
        }
    }

    // Reuse FFT plans and allocations, never a previous recording's tail.
    fn reset(&mut self) {
        self.input_buffer.clear();
        if let Some(resampler) = &mut self.resampler {
            resampler.reset();
        }
    }

    fn push<F: FnMut(&[f32])>(&mut self, samples: &[f32], callback: &mut F) {
        // No resampling needed
        if self.resampler.is_none() {
            callback(samples);
            return;
        }

        // Buffer input samples
        self.input_buffer.extend(samples);

        // Process chunks when enough data is available
        if let Some(ref mut resampler) = self.resampler {
            while self.input_buffer.len() >= resampler.input_frames_next() {
                let needed = resampler.input_frames_next();
                let input_chunk: Vec<f32> = self.input_buffer.drain(..needed).collect();

                // Create adapter for interleaved mono data
                let input_adapter = InterleavedSlice::new(&input_chunk, 1, needed)
                    .expect("Failed to create input adapter");

                // Get expected output size
                let output_frames = resampler.output_frames_next();
                let mut output_buffer = vec
![0.0f32; output_frames];
                let mut output_adapter = InterleavedSlice::new_mut(&mut output_buffer, 1, output_frames)
                    .expect("Failed to create output adapter");

                // Process resampling
                resampler
                    .process_into_buffer(&input_adapter, &mut output_adapter, None)
                    .expect("Resampling failed");

                callback(&output_buffer);
            }
        }
    }

    fn finish<F: FnMut(&[f32])>(&mut self, callback: &mut F) {
        if self.input_buffer.is_empty() {
            return;
        }

        // Pad with zeros to match required input size
        if let Some(ref mut resampler) = self.resampler {
            let needed = resampler.input_frames_next();
            while self.input_buffer.len() < needed {
                self.input_buffer.push(0.0);
            }

            let input_chunk: Vec<f32> = self.input_buffer.drain(..).collect();

            // Create adapter for interleaved mono data
            let input_adapter = InterleavedSlice::new(&input_chunk, 1, needed)
                .expect("Failed to create input adapter");

            // Get expected output size
            let output_frames = resampler.output_frames_next();
            let mut output_buffer = vec
![0.0f32; output_frames];
            let mut output_adapter = InterleavedSlice::new_mut(&mut output_buffer, 1, output_frames)
                .expect("Failed to create output adapter");

            // Process resampling
            resampler
                .process_into_buffer(&input_adapter, &mut output_adapter, None)
                .expect("Resampling failed");

            callback(&output_buffer);
        }
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;
    #[test]
    fn resetting_fft_drops_previous_voice_and_partial_frame() {
        let mut r = FrameResampler::new(48000, 16000, Duration::from_millis(32));
        r.push(&vec![0.9; 5001], &mut |_| {});
        r.reset();
        let mut out = Vec::new();
        r.push(&vec![0.0; 4800], &mut |s| out.extend_from_slice(s));
        r.finish(&mut |s| out.extend_from_slice(s));
        assert!(!out.is_empty() && out.iter().all(|v| *v == 0.0));
    }
}
