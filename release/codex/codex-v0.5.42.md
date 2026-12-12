# Voconly Extended for Windows 0.5.42

This release addresses a long-running microphone failure where the recording pill could flash and disappear after Voconly had been open for some time.

## Highlights

- Track the health of the underlying CPAL/WASAPI input stream independently from the audio worker thread.
- Detect the case where the worker thread is still alive but the Windows microphone stream has already failed.
- Mark the microphone stream unhealthy immediately from the CPAL stream-error callback.
- Recycle and rebuild a stale capture before the next recording start instead of reusing a zombie audio stream.
- Reject recording start when the underlying stream is unhealthy so the existing retry/recovery path can rebuild it cleanly.
- Preserve the v0.5.41 worker acknowledgement and delayed retry logic.

## 中文说明

- 修复 Voconly 长时间运行后偶发出现的“按 Alt 后录音框只闪一下就消失”问题。
- v0.5.41 已能检测 audio worker 线程退出，但 Windows 底层麦克风 stream 可能已经失效而 worker 线程仍然存活。
- v0.5.42 新增底层 CPAL/WASAPI stream 健康状态检测。
- 一旦底层 stream 报错，会立即标记为异常；下一次录音会主动销毁并重建 capture，而不是继续复用僵尸音频流。
- 与 v0.5.41 的启动确认和延迟重试机制配合，覆盖更深一层的长期运行音频设备异常。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
