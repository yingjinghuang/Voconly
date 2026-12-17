//! One socket per VAD segment. Only the ordered recognition worker can commit.
//! The audio callback never waits for the network or for an async channel.
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{future::AbortHandle, SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc, Arc,
};
use std::time::{Duration, Instant};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc as channel,
    time::timeout,
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    WebSocketStream,
};

const URL: &str = "wss://api.openai.com/v1/realtime?intent=transcription";
pub(crate) const MODEL: &str = "gpt-live-transcribe";
static LAST: std::sync::Mutex<Option<(&str, u64, &str)>> = std::sync::Mutex::new(None);

pub(crate) fn last_attempt() -> Option<(&'static str, u64, &'static str)> {
    LAST.lock().ok().and_then(|v| *v)
}

const OPEN: u8 = 0;
const COMMITTED: u8 = 1;
const ABANDONED: u8 = 2;
const BATCH: usize = 1024; // 64 ms of 16 kHz audio
type Reply = Result<String, &'static str>;

// No Debug or Serialize. The credential never enters the URL, events or logs.
#[derive(Clone)]
pub(crate) struct Settings {
    key: String,
    update: Value,
}

impl Settings {
    pub(crate) fn new(api: &crate::config::AsrApiConfig, prompt: String) -> Option<Self> {
        if !api.enabled
            || !api.realtime
            || !matches!(
                api.base_url.trim().trim_end_matches('/'),
                "https://api.openai.com/v1" | "https://api.openai.com/v1/audio/transcriptions"
            )
        {
            return None;
        }
        let key = api.api_key.as_deref()?.trim();
        if key.is_empty() {
            return None;
        }
        Some(Self {
            key: key.to_owned(),
            update: json!({
                "type":"session.update", "session":{"type":"transcription", "audio":{"input":{
                    "format":{"type":"audio/pcm","rate":24000},
                    "transcription":{"model":MODEL, "languages":["zh","en"], "delay":"medium", "prompt":prompt},
                    "turn_detection": null
                }}}
            }),
        })
    }

    pub(crate) fn start(&self) -> Stream {
        let settings = self.clone();
        let (stream, rx, tx, phase, registration) = Stream::channels();
        let task = async move {
            let start = Instant::now();
            let response = connect(settings, rx, phase, start).await;
            let _ = tx.send(response);
        };
        // Stop can occupy a Tauri executor thread until the last segment
        // completes. Keep socket I/O independent even on single-core systems.
        static IO: std::sync::OnceLock<Option<tokio::runtime::Runtime>> =
            std::sync::OnceLock::new();
        if let Some(runtime) = IO.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("voconly-asr")
                .enable_all()
                .build()
                .ok()
        }) {
            runtime.spawn(futures_util::future::Abortable::new(task, registration));
        }
        stream
    }
}

enum Input {
    Audio(Vec<f32>),
    Commit,
}

pub(crate) struct Stream {
    tx: channel::Sender<Input>,
    reply: mpsc::Receiver<Reply>,
    phase: Arc<AtomicU8>,
    cancel: AbortHandle,
    sent: usize,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.abandon();
        self.cancel.abort();
    }
}

impl Stream {
    fn channels() -> (
        Self,
        channel::Receiver<Input>,
        mpsc::Sender<Reply>,
        Arc<AtomicU8>,
        futures_util::future::AbortRegistration,
    ) {
        // At most ~4 s can queue during handshake. A stall always leaves the
        // full original segment in the existing HTTP/recovery path.
        let (tx, rx) = channel::channel(64);
        let (result, reply) = mpsc::channel();
        let phase = Arc::new(AtomicU8::new(OPEN));
        let (cancel, registration) = AbortHandle::new_pair();
        (
            Self {
                tx,
                reply,
                phase: phase.clone(),
                cancel,
                sent: 0,
            },
            rx,
            result,
            phase,
            registration,
        )
    }

    fn abandon(&self) -> bool {
        self.phase
            .compare_exchange(OPEN, ABANDONED, Ordering::AcqRel, Ordering::Acquire)
            .unwrap_or_else(|phase| phase)
            != COMMITTED
    }

    /// The caller owns the growing segment, including VAD prefill and hangover.
    /// Read each sample exactly once and keep a sub-batch tail until finish.
    pub(crate) fn append(&mut self, segment: &[f32]) {
        if self.phase.load(Ordering::Acquire) != OPEN {
            return;
        }
        while segment.len() >= self.sent + BATCH {
            let end = self.sent + BATCH;
            if self
                .tx
                .try_send(Input::Audio(segment[self.sent..end].to_vec()))
                .is_err()
            {
                self.abandon();
                self.cancel.abort();
                return;
            }
            self.sent = end;
        }
    }

    /// None means no commit could have been sent. A lost acknowledgement after
    /// that boundary must go to manual recovery, never a second paid request.
    pub(crate) fn finish(
        self,
        samples: &[f32],
        live: &AtomicBool,
    ) -> Option<Result<String, String>> {
        let start = Instant::now();
        let tail = samples.get(self.sent..)?;
        let queued = live.load(Ordering::Acquire)
            && samples.len() >= 1600
            && tail.len() < BATCH
            && (tail.is_empty() || self.tx.try_send(Input::Audio(tail.to_vec())).is_ok())
            && self.tx.try_send(Input::Commit).is_ok();
        let result = loop {
            if !live.load(Ordering::Acquire) {
                return Some(Err("Recording cancelled".into()));
            }
            if !queued {
                break self.reply.try_recv().unwrap_or(Err("not_queued"));
            }
            match self.reply.recv_timeout(Duration::from_millis(25)) {
                Ok(value) => break value,
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err("disconnected"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if start.elapsed() >= Duration::from_millis(600) && self.abandon() {
                        break Err("setup_deadline");
                    }
                    if start.elapsed() >= Duration::from_secs(10) {
                        break Err("final_deadline");
                    }
                }
            }
        };
        let reason = result.as_ref().err().copied().unwrap_or("ok");
        let fallback = self.abandon();
        log::info!(target:"voconly::asr_metrics",
            "[ASR] mode=realtime audio_ms={} finish_ms={} result={} fallback_http={}",
            samples.len()/16,start.elapsed().as_millis(),reason,fallback);
        let status = if fallback {
            "http"
        } else if result.is_err() {
            "recovery"
        } else {
            "live"
        };
        if let Ok(mut last) = LAST.lock() {
            *last = Some((status, start.elapsed().as_millis() as u64, reason));
        }
        if fallback {
            None
        } else {
            Some(result.map_err(|reason| {
                format!("Realtime ASR failed ({reason}). Retry the missing segment.")
            }))
        }
    }
}

async fn connect(
    settings: Settings,
    rx: channel::Receiver<Input>,
    phase: Arc<AtomicU8>,
    start: Instant,
) -> Reply {
    let mut request = URL.into_client_request().map_err(|_| "request")?;
    let mut header =
        HeaderValue::from_str(&format!("Bearer {}", settings.key)).map_err(|_| "credential")?;
    header.set_sensitive(true);
    request.headers_mut().insert("authorization", header);
    let (socket, _) = timeout(
        Duration::from_secs(4),
        connect_async_with_config(request, None, true),
    )
    .await
    .map_err(|_| "connect_timeout")?
    .map_err(|err| match err {
        tokio_tungstenite::tungstenite::Error::Http(r) => match r.status().as_u16() {
            401 | 403 => "auth",
            429 => "rate_limit",
            _ => "handshake",
        },
        _ => "connect",
    })?;
    run(socket, settings.update, rx, phase, start).await
}

// 16 kHz mono -> 24 kHz PCM16LE. Keep phase across chunks by emitting
// three samples for each pair, interpolating against the previous endpoint.
#[derive(Default)]
struct Pcm {
    last: Option<f32>,
}
impl Pcm {
    fn encode(&mut self, audio: &[f32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(audio.len() * 3 + 2);
        let mut push = |sample: f32| {
            bytes
                .extend_from_slice(&((sample.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes())
        };
        for pair in audio.chunks(2) {
            let a = pair[0];
            let b = *pair.get(1).unwrap_or(&a);
            push((self.last.unwrap_or(a) + 2. * a) / 3.);
            push((2. * a + b) / 3.);
            if pair.len() == 2 {
                push(b);
            }
            self.last = Some(b);
        }
        bytes
    }
}

fn message(value: Value) -> Message {
    Message::Text(value.to_string().into())
}

async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    mut socket: WebSocketStream<S>,
    update: Value,
    mut rx: channel::Receiver<Input>,
    phase: Arc<AtomicU8>,
    start: Instant,
) -> Reply {
    let mut pcm = Pcm::default();
    let mut ready = false;
    let mut committed = false;
    let mut item = None;
    let mut completion = None;
    let mut delta_ms = None;
    let mut commit_ms = 0;
    let mut ready_ms = 0;
    socket
        .send(message(update))
        .await
        .map_err(|_| "configure")?;
    loop {
        tokio::select! {
            command = rx.recv(), if ready && !committed => {
                let payload = match command.ok_or("cancelled")? {
                    Input::Audio(samples) => json!({
                        "type": "input_audio_buffer.append",
                        "audio": STANDARD.encode(pcm.encode(&samples))
                    }),
                    Input::Commit => {
                        // Race the finish deadline BEFORE starting any commit write.
                        phase.compare_exchange(OPEN, COMMITTED, Ordering::AcqRel, Ordering::Acquire)
                            .map_err(|_| "abandoned")?;
                        committed = true;
                        commit_ms = start.elapsed().as_millis();
                        json!({"type": "input_audio_buffer.commit"})
                    }
                };
                socket.send(message(payload)).await.map_err(|_| "send")?;
            }
            frame = socket.next() => {
                let data = match frame.ok_or("closed")?.map_err(|_| "receive")? {
                    Message::Text(text) => text,
                    Message::Close(_) => return Err("closed"),
                    _ => continue,
                };
                let event: Value = serde_json::from_str(&data).map_err(|_| "invalid_event")?;
                let id = || event["item_id"].as_str().filter(|s| !s.is_empty())
                    .map(str::to_owned).ok_or("missing_id");
                match event["type"].as_str().unwrap_or_default() {
                    "session.updated" if !ready => {
                        ready = true;
                        ready_ms = start.elapsed().as_millis();
                    }
                    "error" => return Err(match event.pointer("/error/code").and_then(Value::as_str) {
                        Some("invalid_api_key" | "model_not_found" | "insufficient_quota") => "access",
                        Some("rate_limit_exceeded") => "rate_limit",
                        _ if !ready => "session_rejected",
                        _ => "server_error",
                    }),
                    "conversation.item.input_audio_transcription.failed" => return Err("transcription_failed"),
                    "conversation.item.input_audio_transcription.delta" => {
                        delta_ms.get_or_insert(start.elapsed().as_millis());
                    }
                    "input_audio_buffer.committed" if committed && item.is_none() => item = Some(id()?),
                    "conversation.item.input_audio_transcription.completed" if committed && completion.is_none() => {
                        let text = event["transcript"].as_str().map(str::trim)
                            .filter(|s| !s.is_empty()).ok_or("empty")?;
                        if crate::commands::transcribe::contains_unexpected_script(text) {
                            return Err("unexpected_script");
                        }
                        completion = Some((id()?, text.to_owned()));
                    }
                    "input_audio_buffer.committed" | "conversation.item.input_audio_transcription.completed" => {
                        return Err("unexpected_turn");
                    }
                    _ => {}
                }
                if let (Some(expected), Some((actual, text))) = (&item, &completion) {
                    if expected != actual { return Err("wrong_item"); }
                    log::info!(target: "voconly::asr_metrics",
                        "[ASR] mode=realtime ready_ms={} first_delta_ms={} commit_ms={} final_ms={}",
                        ready_ms, delta_ms.map_or(-1, |v| v as i64), commit_ms, start.elapsed().as_millis());
                    return Ok(text.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::DuplexStream;
    use tokio_tungstenite::tungstenite::protocol::Role;

    #[test]
    fn only_explicit_official_endpoints_with_key_can_stream() {
        let mut api = crate::config::AsrApiConfig {
            enabled: true,
            base_url: "https://api.openai.com/v1".into(),
            api_key: Some("test-key".into()),
            ..Default::default()
        };
        assert!(Settings::new(&api, String::new()).is_none());
        api.realtime = true;
        let settings = Settings::new(&api, "voice".into()).unwrap();
        assert_eq!(
            settings.update["session"]["audio"]["input"]["transcription"]["model"],
            MODEL
        );
        assert!(settings.update["session"]["audio"]["input"]["turn_detection"].is_null());
        assert!(!settings.update.to_string().contains("test-key"));
        for url in [
            "https://api.openai.com.evil/v1",
            "http://api.openai.com/v1",
            "https://api.openai.com/v1?foo",
            "https://example.org/v1",
        ] {
            api.base_url = url.into();
            assert!(Settings::new(&api, String::new()).is_none());
        }
        api.base_url = "https://api.openai.com/v1/audio/transcriptions/".into();
        api.api_key = None;
        assert!(Settings::new(&api, String::new()).is_none());
    }

    #[test]
    fn resampling_has_no_chunk_boundary_or_duration_drift() {
        let samples: Vec<_> = (0..16001).map(|i| (i as f32 * 0.1).sin()).collect();
        let mut pcm = Pcm::default();
        let bytes: Vec<_> = samples
            .chunks(BATCH)
            .flat_map(|chunk| pcm.encode(chunk))
            .collect();
        assert_eq!(bytes.len(), 48004);
        assert_eq!(bytes, Pcm::default().encode(&samples));
        assert_eq!(
            Pcm::default().encode(&[1., 1.]),
            [255, 127, 255, 127, 255, 127]
        );
    }

    #[test]
    fn backpressure_and_cancel_never_commit_a_partial_segment() {
        let (mut stream, _rx, _tx, phase, _) = Stream::channels();
        let samples = vec![0.2; BATCH * 66];
        stream.append(&samples);
        assert_eq!(phase.load(Ordering::Acquire), ABANDONED);
        assert!(stream.finish(&samples, &AtomicBool::new(true)).is_none());
        let (mut stream, mut rx, _tx, phase, _) = Stream::channels();
        stream.append(&samples[..2048]);
        assert!(stream
            .finish(&samples[..2048], &AtomicBool::new(false))
            .unwrap()
            .is_err());
        assert_eq!(phase.load(Ordering::Acquire), ABANDONED);
        while let Ok(input) = rx.try_recv() {
            assert!(matches!(input, Input::Audio(_)));
        }
    }

    async fn read(socket: &mut WebSocketStream<DuplexStream>) -> Value {
        let event = timeout(Duration::from_secs(3), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_slice(&event.into_data()).unwrap()
    }

    #[tokio::test]
    async fn stream_while_speaking_but_deliver_only_the_committed_item() {
        for case in [
            "success", "reverse", "wrong_id", "empty", "lost_ack", "rejected",
        ] {
            let (mut stream, rx, tx, phase, _registration) = Stream::channels();
            let (a, b) = tokio::io::duplex(32768);
            let client = WebSocketStream::from_raw_socket(a, Role::Client, None).await;
            let mut server = WebSocketStream::from_raw_socket(b, Role::Server, None).await;
            let io = tokio::spawn(async move {
                let response = run(
                    client,
                    json!({"type":"session.update"}),
                    rx,
                    phase,
                    Instant::now(),
                )
                .await;
                tx.send(response).unwrap();
            });
            assert_eq!(read(&mut server).await["type"], "session.update");
            let samples = vec![0.24; 2473];
            stream.append(&samples[..BATCH]);
            if case == "rejected" {
                server
                    .send(message(
                        json!({"type":"error","error":{"message":"private"}}),
                    ))
                    .await
                    .unwrap();
                io.await.unwrap();
                stream.append(&samples);
                assert!(stream.finish(&samples, &AtomicBool::new(true)).is_none());
                continue;
            }
            server
                .send(message(json!({"type":"session.updated"})))
                .await
                .unwrap();
            let first = read(&mut server).await;
            assert_eq!(first["type"], "input_audio_buffer.append");
            let mut audio = STANDARD.decode(first["audio"].as_str().unwrap()).unwrap();
            server.send(message(json!({"type":"conversation.item.input_audio_transcription.delta","item_id":"a","delta":"draft"}))).await.unwrap();
            stream.append(&samples);
            let expected = Pcm::default().encode(&samples);
            let answer = tokio::task::spawn_blocking(move || {
                stream.finish(&samples, &AtomicBool::new(true))
            });
            for _ in 0..2 {
                let next = read(&mut server).await;
                audio.extend(STANDARD.decode(next["audio"].as_str().unwrap()).unwrap());
            }
            assert_eq!(audio, expected);
            assert_eq!(read(&mut server).await["type"], "input_audio_buffer.commit");
            if case != "lost_ack" {
                let ack = message(json!({"type":"input_audio_buffer.committed","item_id":"a"}));
                let done = message(
                    json!({"type":"conversation.item.input_audio_transcription.completed",
                    "item_id":if case=="wrong_id" {"b"}else{"a"}, "transcript":if case=="empty" {""}else{"一句话"}}),
                );
                let events = if case == "reverse" {
                    [done, ack]
                } else {
                    [ack, done]
                };
                for event in events {
                    server.send(event).await.unwrap();
                }
            }
            drop(server);
            let result = answer
                .await
                .unwrap()
                .expect("after commit, never replay automatically");
            if matches!(case, "success" | "reverse") {
                assert_eq!(result.unwrap(), "一句话");
            } else {
                assert!(result.is_err());
            }
            io.await.unwrap();
        }
    }

    #[test]
    fn expired_setup_cannot_late_commit_after_http_fallback() {
        let (mut stream, _rx, _tx, phase, _) = Stream::channels();
        let samples = vec![0.2; 2048];
        stream.append(&samples);
        assert!(stream.finish(&samples, &AtomicBool::new(true)).is_none());
        assert_eq!(phase.load(Ordering::Acquire), ABANDONED);
    }
}
