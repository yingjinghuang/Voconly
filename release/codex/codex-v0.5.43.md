# Voconly Extended for Windows 0.5.43

This release targets the remaining intermittent recording-start failure where the floating pill appears red for roughly 1–2 seconds and then disappears without the user pressing the shortcut again.

## What the red/green indicator means

- Red: the microphone is still connecting and recording has **not** started yet.
- Green: the backend has confirmed that recording is active.

The previous UI reused the “Recording” label during the red initialization phase, which was misleading. It now explicitly shows “Connecting microphone...” until the backend is truly ready.

## Recording reliability fix

Windows/WASAPI can occasionally let `cpal::Stream::play()` return success while the input endpoint never delivers audio callbacks. The old worker then waited for its ~2 second stream timeout, which precisely produced the red-pill-then-disappear symptom.

v0.5.43 now:

- requires a real microphone input callback within 800ms before the stream is considered ready;
- tracks the timestamp of every CPAL input callback as a stream heartbeat;
- rejects a recording start if the callback heartbeat is stale for more than 1 second;
- recycles an apparently alive stream when its callback heartbeat has stalled;
- keeps the existing worker-death, explicit CPAL-error, cleanup, and delayed retry recovery from v0.5.41/v0.5.42;
- clarifies the floating-pill status text during microphone initialization.

## 中文说明

这个版本针对剩余的偶发问题：按下 Alt 后药丸先显示红点，约 1–2 秒后自行消失，但用户并没有再次按快捷键。

红点实际上不是“录音结束”，而是“麦克风仍在连接，录音尚未真正开始”；只有后端确认录音启动后才会变成绿点。

Windows/WASAPI 偶尔会出现 `Stream::play()` 返回成功、但实际上没有任何麦克风音频 callback 的静默卡死。旧代码会继续等约 2 秒，直到 audio worker timeout，这与当前现象高度一致。

v0.5.43 改为必须收到真实麦克风 callback 才算初始化成功，并持续监测 callback heartbeat；如果输入流表面存活但已经不再送音频，会主动重建，而不是继续等待到超时。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
