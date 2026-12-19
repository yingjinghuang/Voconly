# Voconly Personal for Windows 0.8.0

下载并运行 **Voconly_0.8.0_x64-setup.exe**。已有版本可直接覆盖升级，保留原来的快捷键、模型和润色设置。

## 连续听写

- 等上一句转写完成，进入润色时就可以按原快捷键开始下一句。最多 4 条任务按先后顺序输出，包含正在处理的一条。退出程序前请等队列处理完，待处理任务只保存在内存中。
- 逐句检查录音开始时的窗口和输入控件。如果焦点已变，保留文字供手动复制。Esc 取消本次录音，已经进入润色队列的内容会继续处理。
- 麦克风收到首个回调就通知录音线程，连续录音复用重采样器并清空旧缓冲。快速录音仍需自行开启。
- 云端转写收尾按录音长度和剩余分段调整等待时间，约 15 秒至 5 分钟。缺段时保留音频供补转。润色失败时保留转录原文。

## 文件和诊断

- 文件转录由 Rust 在后台处理，先保存原文，再执行可选的 AI 操作。失败时保留原文和上一次成功的结果。
- 文件历史按需读取，每页 10 条摘要，查看、复制、导出读取全文。
- 日志分别统计冷启动、热启动、转写收尾、排队、润色和输入耗时。每项显示本次启动后最近最多 100 条的样本数、P50 和 P95。无需额外运行对照测试。

## Windows x64

Run **Voconly_0.8.0_x64-setup.exe** to update in place. Start another recording once transcription finishes, even during polishing. Up to four results are delivered in order, with a separate target check for each recording. Wait for in-memory tasks to finish before quitting. Esc cancels the active recording. The previous controller remains available through `VOCONLY_LEGACY_SHORTCUTS=1` on restart.

File jobs save the original before optional editing. History loads previews on demand. Stage timings include rolling P50 and P95, with separate cold and warm microphone measurements.
