//! Persistent OpenAI Realtime transcription session for API-first microphone input.
//!
//! One recording owns one WebSocket session. VAD still decides turn boundaries,
//! but every committed turn is transcribed by the same gpt-transcribe session so
//! earlier finalized turns automatically provide context for later turns.

use audioadapter_buffers::direct::InterleavedSlice;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use rubato::{Fft, FixedSync, Resampler};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::tungstenite::{
    client::IntoClientRequest,
    http::{header::AUTHORIZATION, HeaderValue},
    Message,
};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::config::AsrApiConfig;
use crate::dictionary::UserDictionary;

const OPENAI_REALTIME_URL: &str = "wss://api.openai.com/v1/realtime?intent=transcription";
const INPUT_RATE: usize = 16_000;
const REALTIME_RATE: usize = 24_000;
const RESAMPLE_CHUNK: usize = 512;
const WS_AUDIO_CHUNK_BYTES: usize = 9_600;

type RealtimeSocket =
    WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

enum RealtimeApiCmd {
    /// Append 16 kHz mono float samples to the current turn. The worker keeps a
    /// turn-local resampler so arbitrary VAD frame sizes do not introduce padding
    /// between frames.
    Append(Vec<f32>),
    /// Commit the current turn. This command is enqueued synchronously at the VAD
    /// boundary so samples from the next turn can never overtake the commit.
    Commit {
        reply: mpsc::Sender<Result<String, String>>,
    },
    Cancel,
}

/// A committed Realtime turn whose boundary is already fixed in the worker
/// command queue. Recognition threads may wait on this ticket without touching
/// the live audio router.
pub struct RealtimeCommit {
    rx: mpsc::Receiver<Result<String, String>>,
    timeout: Duration,
}

impl RealtimeCommit {
    pub fn wait(self) -> Result<String, String> {
        self.rx
            .recv_timeout(self.timeout + Duration::from_secs(5))
            .map_err(|_| "Realtime ASR turn timed out".to_string())?
    }
}

/// Thread-safe handle used by the existing recognition queue.
pub struct RealtimeApiRouter {
    tx: tokio_mpsc::UnboundedSender<RealtimeApiCmd>,
    timeout: Duration,
}

impl RealtimeApiRouter {
    /// Queue audio without blocking the capture thread on network I/O.
    pub fn append(&self, samples: &[f32]) -> Result<(), String> {
        if samples.is_empty() {
            return Ok(());
        }
        self.tx
            .send(RealtimeApiCmd::Append(samples.to_vec()))
            .map_err(|_| "Realtime ASR session is not available".to_string())
    }

    /// Enqueue the turn boundary immediately and return a receiver that a
    /// recognition worker can wait on without blocking audio capture.
    pub fn commit_async(&self) -> Result<RealtimeCommit, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(RealtimeApiCmd::Commit { reply: reply_tx })
            .map_err(|_| "Realtime ASR session is not available".to_string())?;
        Ok(RealtimeCommit {
            rx: reply_rx,
            timeout: self.timeout,
        })
    }

    pub fn cancel(&self) {
        let _ = self.tx.send(RealtimeApiCmd::Cancel);
    }
}

/// Only the official OpenAI endpoint is upgraded automatically. Custom
/// OpenAI-compatible endpoints keep using the existing HTTP transcription path.
pub fn supports_realtime_api(api: &AsrApiConfig) -> bool {
    if !api.enabled || api.api_key.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return false;
    }

    let base = api
        .base_url
        .trim()
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let official_openai = base == "https://api.openai.com/v1"
        || base == "https://api.openai.com";

    official_openai && api.model.trim().eq_ignore_ascii_case("gpt-transcribe")
}

struct TurnPcmEncoder {
    resampler: Fft<f32>,
    input_buffer: Vec<f32>,
}

impl TurnPcmEncoder {
    fn new() -> Result<Self, String> {
        let resampler = Fft::new(
            INPUT_RATE,
            REALTIME_RATE,
            RESAMPLE_CHUNK,
            1,
            FixedSync::Input,
        )
        .map_err(|error| format!("Failed to create Realtime ASR resampler: {}", error))?;
        Ok(Self {
            resampler,
            input_buffer: Vec::new(),
        })
    }

    fn push(&mut self, samples: &[f32]) -> Result<Vec<u8>, String> {
        self.input_buffer.extend_from_slice(samples);
        let mut output_samples = Vec::<f32>::new();

        while self.input_buffer.len() >= self.resampler.input_frames_next() {
            let needed = self.resampler.input_frames_next();
            let input_chunk: Vec<f32> = self.input_buffer.drain(..needed).collect();
            process_resample_chunk(&mut self.resampler, &input_chunk, &mut output_samples)?;
        }

        Ok(float_samples_to_pcm16(&output_samples))
    }

    fn finish(&mut self) -> Result<Vec<u8>, String> {
        if self.input_buffer.is_empty() {
            return Ok(Vec::new());
        }

        let needed = self.resampler.input_frames_next();
        self.input_buffer.resize(needed, 0.0);
        let input_chunk: Vec<f32> = self.input_buffer.drain(..).collect();
        let mut output_samples = Vec::<f32>::new();
        process_resample_chunk(&mut self.resampler, &input_chunk, &mut output_samples)?;
        Ok(float_samples_to_pcm16(&output_samples))
    }
}

fn process_resample_chunk(
    resampler: &mut Fft<f32>,
    input_chunk: &[f32],
    output_samples: &mut Vec<f32>,
) -> Result<(), String> {
    let needed = input_chunk.len();
    let input_adapter = InterleavedSlice::new(input_chunk, 1, needed)
        .map_err(|error| format!("Failed to adapt Realtime ASR input: {}", error))?;
    let output_frames = resampler.output_frames_next();
    let mut output_buffer = vec![0.0f32; output_frames];
    let mut output_adapter = InterleavedSlice::new_mut(&mut output_buffer, 1, output_frames)
        .map_err(|error| format!("Failed to adapt Realtime ASR output: {}", error))?;

    resampler
        .process_into_buffer(&input_adapter, &mut output_adapter, None)
        .map_err(|error| format!("Realtime ASR resampling failed: {}", error))?;
    output_samples.extend_from_slice(&output_buffer);
    Ok(())
}

fn float_samples_to_pcm16(samples: &[f32]) -> Vec<u8> {
    let mut pcm = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let value = (clamped * i16::MAX as f32) as i16;
        pcm.extend_from_slice(&value.to_le_bytes());
    }
    pcm
}

/// Start a dedicated worker for one recording session. Connection/configuration
/// is lazy so starting microphone capture never waits on the network.
pub fn start_realtime_api_worker(
    api: AsrApiConfig,
    dictionary: UserDictionary,
) -> (Arc<RealtimeApiRouter>, thread::JoinHandle<()>) {
    let (tx, rx) = tokio_mpsc::unbounded_channel();
    let timeout = Duration::from_secs(api.timeout_secs.max(10));
    let router = Arc::new(RealtimeApiRouter { tx, timeout });

    let handle = thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                warn!("[RealtimeASR] Failed to create runtime: {}", error);
                return;
            }
        };

        runtime.block_on(run_worker(rx, api, dictionary));
    });

    (router, handle)
}

async fn run_worker(
    mut rx: tokio_mpsc::UnboundedReceiver<RealtimeApiCmd>,
    api: AsrApiConfig,
    dictionary: UserDictionary,
) {
    let mut socket: Option<RealtimeSocket> = None;
    let mut disabled_reason: Option<String> = None;
    let mut turn_encoder = match TurnPcmEncoder::new() {
        Ok(encoder) => encoder,
        Err(error) => {
            warn!("[RealtimeASR] Resampler setup failed: {}", error);
            return;
        }
    };

    while let Some(cmd) = rx.recv().await {
        match cmd {
            RealtimeApiCmd::Cancel => {
                if let Some(mut ws) = socket.take() {
                    let _ = ws.close(None).await;
                }
                info!("[RealtimeASR] Session cancelled");
                break;
            }
            RealtimeApiCmd::Append(samples) => {
                if disabled_reason.is_some() {
                    continue;
                }

                if socket.is_none() {
                    match connect_and_configure(&api, &dictionary).await {
                        Ok(ws) => {
                            info!("[RealtimeASR] Persistent transcription session connected");
                            socket = Some(ws);
                        }
                        Err(error) => {
                            warn!("[RealtimeASR] Session setup failed; HTTP fallback will be used for the rest of this recording: {}", error);
                            disabled_reason = Some(error);
                            continue;
                        }
                    }
                }

                let pcm = match turn_encoder.push(&samples) {
                    Ok(pcm) => pcm,
                    Err(error) => {
                        disabled_reason = Some(error.clone());
                        warn!("[RealtimeASR] Streaming resample failed: {}", error);
                        continue;
                    }
                };

                if !pcm.is_empty() {
                    if let Some(ws) = socket.as_mut() {
                        if let Err(error) = send_audio_append(ws, &pcm).await {
                            disabled_reason = Some(error.clone());
                            warn!("[RealtimeASR] Audio append failed; switching this recording to HTTP: {}", error);
                            if let Some(mut ws) = socket.take() {
                                let _ = ws.close(None).await;
                            }
                        }
                    }
                }
            }
            RealtimeApiCmd::Commit { reply } => {
                if let Some(reason) = disabled_reason.as_ref() {
                    let _ = reply.send(Err(format!(
                        "Realtime ASR disabled for this recording after an earlier failure: {}",
                        reason
                    )));
                    turn_encoder = match TurnPcmEncoder::new() {
                        Ok(encoder) => encoder,
                        Err(error) => {
                            warn!("[RealtimeASR] Failed to reset resampler: {}", error);
                            break;
                        }
                    };
                    continue;
                }

                // A commit can arrive before any append only in an abnormal path.
                if socket.is_none() {
                    match connect_and_configure(&api, &dictionary).await {
                        Ok(ws) => socket = Some(ws),
                        Err(error) => {
                            disabled_reason = Some(error.clone());
                            let _ = reply.send(Err(error));
                            continue;
                        }
                    }
                }

                let result = async {
                    let tail = turn_encoder.finish()?;
                    let ws = socket
                        .as_mut()
                        .ok_or_else(|| "Realtime ASR socket unavailable".to_string())?;
                    if !tail.is_empty() {
                        send_audio_append(ws, &tail).await?;
                    }
                    let transcript =
                        commit_and_wait(ws, Duration::from_secs(api.timeout_secs.max(10))).await?;
                    if crate::commands::transcribe::contains_unexpected_script(&transcript) {
                        return Err(
                            "Realtime ASR returned text outside the configured Chinese/English scripts"
                                .to_string(),
                        );
                    }
                    Ok(transcript)
                }
                .await;

                // Every committed VAD turn gets a fresh resampler. The WebSocket
                // session remains persistent, preserving transcript context.
                turn_encoder = match TurnPcmEncoder::new() {
                    Ok(encoder) => encoder,
                    Err(error) => {
                        warn!("[RealtimeASR] Failed to reset resampler: {}", error);
                        disabled_reason = Some(error.clone());
                        let _ = reply.send(Err(error));
                        continue;
                    }
                };

                if let Err(error) = &result {
                    disabled_reason = Some(error.clone());
                    if let Some(mut ws) = socket.take() {
                        let _ = ws.close(None).await;
                    }
                }

                let _ = reply.send(result);
            }
        }
    }

    if let Some(mut ws) = socket {
        let _ = ws.close(None).await;
    }
    debug!("[RealtimeASR] Worker exited");
}

async fn connect_and_configure(
    api: &AsrApiConfig,
    dictionary: &UserDictionary,
) -> Result<RealtimeSocket, String> {
    let key = api
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "ASR API key is empty".to_string())?;

    let mut request = OPENAI_REALTIME_URL
        .into_client_request()
        .map_err(|error| format!("Failed to build Realtime request: {}", error))?;
    request.headers_mut().insert(
        AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {}", key))
            .map_err(|error| format!("Invalid ASR authorization header: {}", error))?,
    );

    // WebSocket is an optimization with a lossless HTTP fallback. Fail fast on
    // blocked/proxied networks instead of making every dictation wait on setup.
    let connect_timeout = Duration::from_secs(6);
    let (mut ws, _response) = tokio::time::timeout(connect_timeout, connect_async(request))
        .await
        .map_err(|_| "Realtime ASR connection timed out".to_string())?
        .map_err(|error| format!("Realtime ASR connection failed: {}", error))?;

    let prompt = crate::commands::transcribe::build_gpt_transcribe_prompt(dictionary, true);
    let keywords = crate::commands::transcribe::gpt_transcribe_keywords(dictionary);

    let transcription = json!({
        "model": api.model.trim(),
        "prompt": prompt,
        "keywords": keywords,
        "languages": ["zh", "en"]
    });

    let update = json!({
        "type": "session.update",
        "session": {
            "type": "transcription",
            "audio": {
                "input": {
                    "format": {
                        "type": "audio/pcm",
                        "rate": REALTIME_RATE
                    },
                    "transcription": transcription,
                    "turn_detection": null
                }
            }
        }
    });

    ws.send(Message::Text(update.to_string().into()))
        .await
        .map_err(|error| format!("Failed to configure Realtime ASR: {}", error))?;

    wait_for_session_updated(&mut ws, connect_timeout).await?;
    Ok(ws)
}

async fn wait_for_session_updated(
    ws: &mut RealtimeSocket,
    timeout: Duration,
) -> Result<(), String> {
    tokio::time::timeout(timeout, async {
        while let Some(message) = ws.next().await {
            let message =
                message.map_err(|error| format!("Realtime ASR setup read failed: {}", error))?;
            match message {
                Message::Text(text) => {
                    let event: Value = serde_json::from_str(text.as_str())
                        .map_err(|error| format!("Invalid Realtime ASR event: {}", error))?;
                    match event.get("type").and_then(Value::as_str).unwrap_or("") {
                        "session.updated" => return Ok(()),
                        "error" => return Err(realtime_error_message(&event)),
                        _ => {}
                    }
                }
                Message::Ping(payload) => {
                    ws.send(Message::Pong(payload))
                        .await
                        .map_err(|error| format!("Realtime ASR pong failed: {}", error))?;
                }
                Message::Close(_) => {
                    return Err("Realtime ASR closed during session setup".to_string())
                }
                _ => {}
            }
        }
        Err("Realtime ASR closed during session setup".to_string())
    })
    .await
    .map_err(|_| "Realtime ASR session configuration timed out".to_string())?
}

async fn send_audio_append(
    ws: &mut RealtimeSocket,
    pcm24: &[u8],
) -> Result<(), String> {
    for chunk in pcm24.chunks(WS_AUDIO_CHUNK_BYTES) {
        let event = json!({
            "type": "input_audio_buffer.append",
            "audio": BASE64.encode(chunk)
        });
        ws.send(Message::Text(event.to_string().into()))
            .await
            .map_err(|error| format!("Realtime ASR audio send failed: {}", error))?;
    }
    Ok(())
}

async fn commit_and_wait(
    ws: &mut RealtimeSocket,
    timeout: Duration,
) -> Result<String, String> {
    ws.send(Message::Text(
        json!({"type": "input_audio_buffer.commit"})
            .to_string()
            .into(),
    ))
    .await
    .map_err(|error| format!("Realtime ASR commit failed: {}", error))?;

    tokio::time::timeout(timeout, async {
        let mut item_id: Option<String> = None;
        let mut completed: HashMap<String, String> = HashMap::new();
        let mut failed: HashMap<String, String> = HashMap::new();

        while let Some(message) = ws.next().await {
            let message =
                message.map_err(|error| format!("Realtime ASR read failed: {}", error))?;

            match message {
                Message::Text(text) => {
                    let event: Value = serde_json::from_str(text.as_str())
                        .map_err(|error| format!("Invalid Realtime ASR event: {}", error))?;
                    let event_type = event.get("type").and_then(Value::as_str).unwrap_or("");

                    match event_type {
                        "input_audio_buffer.committed" => {
                            if let Some(id) = event.get("item_id").and_then(Value::as_str) {
                                item_id = Some(id.to_string());
                            }
                        }
                        "conversation.item.input_audio_transcription.completed" => {
                            if let Some(id) = event.get("item_id").and_then(Value::as_str) {
                                let transcript = event
                                    .get("transcript")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                completed.insert(id.to_string(), transcript);
                            }
                        }
                        "conversation.item.input_audio_transcription.failed" => {
                            if let Some(id) = event.get("item_id").and_then(Value::as_str) {
                                failed.insert(id.to_string(), realtime_error_message(&event));
                            }
                        }
                        "error" => return Err(realtime_error_message(&event)),
                        _ => {}
                    }

                    if let Some(id) = item_id.as_deref() {
                        if let Some(error) = failed.remove(id) {
                            return Err(error);
                        }
                        if let Some(transcript) = completed.remove(id) {
                            return Ok(transcript);
                        }
                    }
                }
                Message::Ping(payload) => {
                    ws.send(Message::Pong(payload))
                        .await
                        .map_err(|error| format!("Realtime ASR pong failed: {}", error))?;
                }
                Message::Close(_) => {
                    return Err("Realtime ASR connection closed before transcript".to_string())
                }
                _ => {}
            }
        }

        Err("Realtime ASR connection closed before transcript".to_string())
    })
    .await
    .map_err(|_| "Realtime ASR transcription timed out".to_string())?
}

fn realtime_error_message(event: &Value) -> String {
    event
        .pointer("/error/message")
        .and_then(Value::as_str)
        .or_else(|| event.get("message").and_then(Value::as_str))
        .map(|message| format!("Realtime ASR error: {}", message))
        .unwrap_or_else(|| "Realtime ASR request failed".to_string())
}

fn resample_to_pcm24(samples: &[f32]) -> Result<Vec<u8>, String> {
    let mut encoder = TurnPcmEncoder::new()?;
    let mut pcm = encoder.push(samples)?;
    pcm.extend_from_slice(&encoder.finish()?);
    Ok(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_official_gpt_transcribe_uses_realtime() {
        let mut api = AsrApiConfig::default();
        api.enabled = true;
        api.api_key = Some("test".into());
        assert!(supports_realtime_api(&api));

        api.model = "gpt-live-transcribe".into();
        assert!(!supports_realtime_api(&api));

        api.model = "gpt-transcribe".into();
        api.base_url = "https://example.com/v1".into();
        assert!(!supports_realtime_api(&api));
    }

    #[test]
    fn pcm24_resampling_produces_even_nonempty_pcm() {
        let input = vec![0.1f32; 1600];
        let output = resample_to_pcm24(&input).unwrap();
        assert!(!output.is_empty());
        assert_eq!(output.len() % 2, 0);
    }

    #[test]
    fn streaming_resampling_matches_one_shot_resampling() {
        let input: Vec<f32> = (0..4097)
            .map(|index| ((index as f32) * 0.013).sin() * 0.4)
            .collect();

        let expected = resample_to_pcm24(&input).unwrap();

        let mut encoder = TurnPcmEncoder::new().unwrap();
        let mut streamed = Vec::new();
        for chunk in input.chunks(137) {
            streamed.extend_from_slice(&encoder.push(chunk).unwrap());
        }
        streamed.extend_from_slice(&encoder.finish().unwrap());

        assert_eq!(streamed, expected);
    }
}
