# Voconly Personal for Windows 0.6.3

## A new home focused on your usage

- A clean, insights-first home page inspired by Typeless, with four prominent metrics: total output, estimated time saved, average output speed and total recording time.
- Active days, current streak, longest streak and a navigable 26-week activity calendar. Hover over individual days to see counts, output and recording duration.
- Shortcuts and compact service/configuration status move to a secondary column, with a stacked layout at smaller window sizes.
- The obsolete technical cloud-only notice has been removed. The About page continues to explain data flow and privacy.
- Chinese and English localization.

## Statistics and privacy

All statistics are computed from the full retained local SQLite history, not just the first page. Existing history is preserved without a schema migration. Stats refresh after successful additions, deletions and clearing; date rollover updates calendar and streaks.

Word/character totals follow the existing final-output counting rules; they do not measure original spoken words. Estimated time saved assumes 40 output words/characters per minute of typing, subtracts recording duration, and excludes processing wait. It is an estimate, not measured productivity. No additional keyboard monitoring or cloud analytics are introduced.

## 中文说明

- 首页改为使用洞察仪表盘，展示累计输出字词、预计节省时间、平均输出速度和累计录音时间。
- 新增活跃天数、当前连续天数、最长连续天数及可翻阅的 26 周使用热力图。
- 快捷键和服务状态移至次要区域；小窗口自动调整为上下布局。
- 删除主页的 Cloud-only 技术说明，保留 About 内的数据流和隐私说明。
- 从完整本地历史库实时汇总，无须清除或迁移已有记录。删除历史后统计也会更新。
- 节省时间按每分钟 40 字/词估算，不包含识别和润色等待时间；统计字词数指最终输出而非原始口述。

## Validation

The formal release workflow gates publication on the TypeScript/Vite build, calendar and metric tests, SQLite/history tests, existing voice/input and dictionary regressions, Windows installer build and exact source/checksum verification. Real Windows visual and interaction validation is to be performed by the user after installation.
