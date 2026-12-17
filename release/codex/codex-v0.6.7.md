# Voconly Personal for Windows 0.6.7

运行 `Voconly_0.6.7_x64-setup.exe` 升级。保留现有语音识别、u:ai 和 Codex 配置。

## 录音启动

- 提示音与麦克风初始化同时进行。提示音输出设备唤醒过慢时跳过开始提示音，避免录进听写。首次启动仍需等待 Windows 打开麦克风，请等浮窗进入录音状态再说话。
- 默认停止后立即释放设备。可在「设置 → 系统」开启「连续录音加速（本次运行）」。停止后麦克风最多保持开启 60 秒，Windows 会显示使用中。待机期间直接丢弃音频，不保存或发送。关闭选项会释放待机麦克风，退出软件后设置恢复关闭。
- 开启后录两句，中间停几秒。可在「设置 → 系统 → 最近一次录音诊断」复制第二次的耗时。默认日志中的 `[Mic]` 分别记录设备初始化、首次音频回调、录音就绪和复用状态。

## 比较润色质量和速度

保存 u:ai 模型后，在「AI 服务」展开「对比 u:ai 和 Codex」。若 Codex 列出了 6.1 Sol 和 6.2 Sol，会预选两者。点击「开始对比」让每个模型处理相同的 3 段中文口述样例。包含两个 Codex 模型时共 9 次请求，会使用各自的额度。不会切换日常服务，也不会发送个人听写、词典或自定义提示词。

成功返回的中位耗时、失败类别和每条回复会分别显示。关键词提醒只供核对。点「复制结果（含样例回复）」可分享本轮对比。常规听写日志中的 `[Edit]` 记录出错保留原文、文字长度和数字或英文词变化计数，没有正文。Codex 诊断增加首次重试时间及服务提供的 HTTP 状态码。修正了完成回复可能拼入中断片段的问题。

## Windows x64

Run the installer to upgrade. Microphone setup overlaps the start cue. Optional **Faster repeat recording** under Settings → System keeps the mic open for up to 60 seconds after stopping. Windows shows it in use. Idle audio is discarded. The option resets on exit.

After saving u:ai, open **AI Services → Compare u:ai and Codex**. The test rotates three fixed Chinese samples across the saved u:ai model and up to two Codex models. It uses each service’s allowance and leaves your active model unchanged. Compare the replies and median times, then copy the results including sample replies if desired.
