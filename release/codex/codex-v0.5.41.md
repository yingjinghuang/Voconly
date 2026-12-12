# Voconly Extended for Windows 0.5.41

This release hardens the recording-start path against intermittent Windows audio-stream interruptions that could make the recording pill flash briefly and disappear after Voconly had been running for a while.

## Highlights

- Recording start now requires an explicit acknowledgement from the Rust audio worker; successfully writing a command into the channel is no longer treated as proof that recording actually started.
- Finished/stale audio workers are detected with `JoinHandle::is_finished()` and recycled before the microphone is reopened.
- Dead input streams are detected sooner, reducing the time Voconly can remain attached to a zombie audio worker.
- Recording startup now retries up to three times with short backoff; each failed attempt resets the poisoned capture before retrying.
- Frontend recorder state is synchronized immediately with its ref to avoid transient state mismatches.
- If recording still cannot start, Voconly now shows the actual backend error instead of silently hiding the recording pill.

## 中文说明

- 修复 Voconly 运行一段时间后，偶发按下 Alt 时录音框只闪一下就消失的问题。
- 录音启动不再以“Start 命令成功写入 channel”为成功标准，而是必须等待 Rust audio worker 明确回执。
- 自动识别已经退出但句柄仍残留的 audio worker，并在下一次录音前重建。
- 缩短异常音频流的失活检测时间，减少 Windows 音频设备切换、休眠唤醒或麦克风状态变化后留下僵尸 worker 的概率。
- 启动失败会最多进行 3 次带短暂退避的重建重试。
- 前端录音状态与同步 ref 立即保持一致，减少短暂状态错位。
- 如果最终仍无法启动录音，会直接显示后端返回的具体错误，不再只是录音框闪一下后消失。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
