# Voconly Personal for Windows 0.6.8

运行 `Voconly_0.6.8_x64-setup.exe` 升级。保留现有快捷键、模型和润色设置。

## 试一下快速录音

1. 在首页或「设置 → 系统」开启「快速录音（本次运行）」。等到显示「麦克风已就绪」，再按原来的快捷键。看到浮窗进入录音状态就可以说话。
2. 说完按同一个快捷键停止。隔一两分钟再录一句。「设置 → 系统 → 最近一次录音诊断」可复制最近一次的计时。
3. 快速录音默认关闭。开启后立即打开麦克风，跳过开始提示音，保留原来的停止和错误提示音设置。Windows 会显示麦克风使用中。待命时丢弃输入，不保存或发送待命音频。
4. 空闲 15 分钟自动释放。点「重新预热」可再次待命，也可以直接按快捷键正常启动。每次正常录完重新计时。关闭开关会释放待机麦克风，退出应用后开关复位。

## 识别与润色

- 如果云端暂时无法识别某一段，浮窗保持录音状态并提示有片段待补转。停止后可重试缺失片段，避免直接输入残缺内容。
- 使用 Codex 润色时，录音开始后可提前准备本地进程。超时后在后台尝试重建一次，不重发听写，不发起额外模型生成。实际润色请求优先。
- 取消文字送出前重复的动画等待。短句沿用所选模式。临时想直接输入时，可用「不润色」模式的快捷键。
- 快捷键同时也是组合键前缀时，轻点松手便会确认单键，不必等满 100 毫秒。
- 默认日志增加收到按键事件到录音就绪、停止后等待识别、润色与文字送出耗时。u:ai 分别记录请求准备、等到响应头和读取解析响应的时间。新增计时不含听写正文和密钥。

## Windows x64

Run the installer to upgrade. **Quick recording (this session)** is available on Home and in Settings → System. It opens the mic immediately, skips the start tone, and discards idle audio. Windows shows the mic in use. Standby expires after 15 idle minutes. Switch it off to release an idle mic. It resets on exit.

Recoverable recognition gaps keep the recording controls visible. Retry missing segments after stopping. Codex can prepare its local process during recording and replace a timed-out process without repeating the request. New timing logs cover startup, final recognition, editing, text delivery and u:ai HTTP phases. The selected model, shortcuts and short-text editing preferences stay unchanged.
