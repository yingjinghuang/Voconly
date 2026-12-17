//! Audio capture and VAD (Voice Activity Detection) module
//!
//! This module provides:
//! - Audio capture using cpal
//! - Voice Activity Detection using Silero VAD (ort 2.0)
//! - Smoothed VAD with prefill/hangover/onset logic

mod capture;
pub(crate) mod realtime;
pub(crate) mod recovery;
mod decoder;
mod silero;
#[cfg(feature = "local-asr")]
mod stream_router;
#[cfg(feature = "local-asr")]
mod streaming;
mod streaming_decoder;
mod vad;

pub use capture::AudioCapture;
pub use decoder::{get_audio_info, decode_audio_file, AudioInfo, DecoderError};
pub use silero::SileroVad;
#[cfg(feature = "local-asr")]
pub use stream_router::{StreamCmd, StreamRouter};
#[cfg(feature = "local-asr")]
pub use streaming::{
    drain_until_finalize, emit_streaming_text, run_stream_worker, StreamingErrorEvent,
    StreamingTextEvent, StreamingTranscription,
};
pub use streaming_decoder::StreamingDecoder;
pub use vad::{SensitivityLevel, SmoothedVad, VadFrame, VoiceActivityDetector};

/// Sample rate for Whisper (16kHz)
pub const WHISPER_SAMPLE_RATE: usize = 16000;
