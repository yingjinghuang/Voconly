fn main() {
    // Voconly Personal ships no local GGUF/transcribe-cpp runtime.
    // The only bundled speech model is the lightweight Silero VAD resource.
    tauri_build::build()
}
