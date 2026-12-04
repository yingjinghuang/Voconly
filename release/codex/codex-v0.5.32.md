# Voconly Codex for Windows 0.5.32

这是 yingjinghuang/Voconly 的 Windows Codex 分支安装包，基于上游 Voconly。

## 下载与安装

下载 Assets 中的 **Voconly_0.5.32_x64-setup.exe**，退出正在运行的 Voconly 后安装。无需下载源码或到 Actions 中寻找临时构建包。

本版保留 Voconly 的应用标识与本地配置目录。安装完成后，在“关于”页面核对版本为 **0.5.32**。

## 使用方式

1. 在语音识别设置中保留你的本地模型，例如 Qwen-ASR（千问）。这一层负责把声音转成文字。
2. 在文字润色设置中选择 Codex，并完成 ChatGPT 登录或连接检查。这一层接收识别后的文本进行润色，需要可用的 Codex 账号与网络连接。
3. Codex 在后台运行；正常文字润色不需要操作额外的终端窗口。

## 本版变化

- 整合 Windows 下 Codex 后台进程启动与通信的修复。
- 区分语音识别和 Codex 润色阶段，并提供失败原因，便于定位连接或模型问题。
- 发布前运行 Codex stdio 协议和进程处理的自动化测试，然后构建 Windows NSIS 安装包。
- “关于”页面提供本 fork 的 Release 入口，后续通过这里手动下载更新。

## 版本与更新说明

这是独立 fork 的 Windows 发行版，不是上游作者的正式发行版。此 Release 不发布上游签名更新文件，也不通过上游自动更新通道分发；继续使用 Codex 功能时，请从本仓库的 Releases 下载新版安装包。

本地 ASR 仍在设备上运行。选择 Codex 润色时，识别出的文本会交给 Codex 处理；Codex 登录与额度以你的账号为准。

自动化测试覆盖进程和协议处理，不能代替你设备上的麦克风、驱动、模型和真实账号的端到端验证。
