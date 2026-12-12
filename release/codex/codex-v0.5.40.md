# Voconly Extended for Windows 0.5.40

This release fixes an intermittent recording-session failure where pressing the configured Alt shortcut could briefly show the recording pill and immediately dismiss it, after which recording sometimes remained unavailable until Voconly was restarted.

## Highlights

- Fixed stale or unavailable audio-worker state being treated as a successful recording start.
- Recording startup failures now cleanly cancel, close, and discard a poisoned audio capture before the next attempt.
- Recording stop/close failures now always clear the logical recording state instead of leaving Voconly stuck in a half-recording state.
- Added a one-time automatic retry after backend cleanup so transient stale-worker failures can recover during the same shortcut action.
- Preserved the normal warm audio-capture path when recording starts and stops successfully.

## 中文说明

- 修复偶发的快捷键录音故障：按下 Alt 后录音提示可能只闪一下就消失，随后必须重启 Voconly 才能继续录音。
- audio worker 不可用时不再错误地返回“启动成功”。
- 录音启动失败后会主动取消、关闭并丢弃异常的 audio capture，避免后续继续复用坏状态。
- stop/close 出错时也会强制清除录音状态，避免前后端状态卡死。
- 后端清理后会自动重试一次录音启动，尽量让一次 Alt 操作即可自恢复。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
