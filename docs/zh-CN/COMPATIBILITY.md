# 兼容性说明

## 版本与平台

- 基础版本：ZigZag 0.1.14，上游标签 `v0.1.14`。
- 本交付平台：Windows x64，静态 C 运行时，不需要额外安装 Visual C++ 可再发行包。
- 最低系统：Windows 10 版本 1709；与上游 Skitch 蓝牙要求一致。
- Rust 工具链要求以 `Cargo.toml` 的 `rust-version` 为准。

## 与官方安装共存

社区安装包使用：

- 独立 AppId：`{{4E810B6C-63A8-4B65-A6F8-0CEE7B75F201}`。
- 独立默认目录：`%LOCALAPPDATA%\Programs\ZigZag-zh-CN`。
- 私有语言注册表项：`HKCU\Software\ZigZag-zh-CN\Language`。
- 独立配置目录：Windows 为 `%APPDATA%\ZigZag-zh-CN`，macOS 为 `~/Library/Application Support/ZigZag-zh-CN`，Linux 为 `${XDG_CONFIG_HOME:-~/.config}/zigzag-zh-cn`。
- 独立快捷方式名称：“ZigZag 简体中文社区版”。

不会删除或修改官方版的：

- 安装目录和可执行文件；
- `HKCU\Software\ZigZag\Language` 偏好；
- `zigzag://` 协议注册；
- 文件打开关联；
- 设计文件、字体文件和机器配置。

## 官方目录补丁

补丁仅接受哈希完全匹配的官方 0.1.14 Windows x64 文件：

- `ZigZag.exe`
- `zigzag-cli.exe`（若旧安装使用 `zigzag.exe`，脚本会自动适配）
- `zigzag-mcp.exe`

版本相同但哈希不同、已被其他补丁修改、来源不明或架构不同的文件会被拒绝。补丁不修改 `fonts/`、设计文件、设置 JSON 或第三方依赖。

安装时在 `.zigzag-zh-cn-backup` 保存原始程序和私有语言注册表状态。社区程序使用独立配置目录，不读取、迁移或覆盖官方配置；恢复前再次核对当前程序和备份哈希，防止覆盖未知修改。

## 语言兼容

- 保留英文和原有 10 种非英文 GUI 语言。
- 运行时切换不重启程序。
- `ZIGZAG_LANG` 可覆盖保存偏好和系统语言。
- CLI 支持 `--lang en|zh_Hans` 和 `ZIGZAG_LANG`。
- 缺失翻译回退英文；所有现有语言目录均保持完整。
- 安装器提供与 GUI 相同的 12 种向导语言，默认列出简体中文。

## 设计与机器兼容

本地化不改变：

- 刺绣核心算法、针迹计算和图形处理精度；
- 密度、间距、长度、底针、拔伸补偿等默认值；
- PES、DST、EXP、JEF、VP3、PEC、PEN 文件格式结构；
- 机器通信协议、设置字节和 MCP 工具协议；
- 原有快捷键和参数语义；
- 用户设计和配置。

同一示例设计和参数的官方/社区输出等价性由 `tools/check_stitch_equivalence.py` 逐字节比较 DST 和 PES。该脚本只证明本环境测试样本的算法输出一致，不替代真实机器试绣。

## 跨平台源码

没有为汉化引入 Windows 专用 GUI 依赖。`community-zh` 只影响社区元数据和私有注册表选择；非 Windows 构建仍按原逻辑选择系统语言。macOS/Linux 二进制未随本 Windows 交付物提供，其实机兼容性见 `KNOWN-ISSUES.md`。
