# 汉化覆盖范围与清单

## 自动清单结果

本次 0.1.14 社区版的静态审计结果为：

| 范围 | 结果 |
|---|---|
| GUI gettext 模板 `po/zigzag.pot` | 2048 条 |
| 简体中文 GUI 目录 `po/zh_Hans.po` | 2048/2048 条非空翻译，100% |
| 其他 10 个 GUI 语言目录 | 各 2048/2048 条非空翻译 |
| CLI 独立目录 `po/cli_zh_Hans.po` | 197/197 条非空翻译 |
| CLI 占位符检查 | 161 处通过 |
| 未翻译成英文的中文条目 | 0 |
| 源码中标记的 GUI 文本 | 1945 处 |
| 直接 UI 字面量检查 | 5 处，均有翻译或属于固定内容 |
| 安装器附加消息 | 12 种语言，自定义消息键一致 |

完整机器可读结果：

- `audit/l10n-summary.json`：汇总和失败列表。
- `audit/l10n-audit.json`：完整清单及每条源码引用。
- `audit/l10n-inventory.csv`：可用 Excel 打开的逐条清单（UTF-8 BOM）。
- `docs/zh-CN/terminology.csv`：统一术语表。

这些数字由 `tools/audit_l10n.py` 和 `tools/check_cli_i18n.py` 生成，不是人工估算。

## 已覆盖的界面与行为

- 菜单、工具栏、工具提示、浮动面板、属性面板、图层面板、对象和路径操作。
- 缎面针、填针、平针、轮廓填针、毛毯边、贴布绣、曲径填针、波纹填针、十字绣、格纹、花纹填针、手动针迹等针迹与参数。
- 文字与字母排版、花纹、颜色、绣线、绣框、机器型号、状态和刺绣进度。
- 文件打开、存储、置入、导出、工单、共享、云端、最近使用和文件对话框周边提示。
- 设计检查、规划器问题、警告与错误显示；数值和原始诊断保持不变。
- 机器管理、USB/WLAN/Skitch 相关 UI 和人工可读提示。
- AI Agent 面板、安装与登录提示、MCP 状态与工具显示；工具名称和协议字段不翻译。
- 首选项、通用、机器、Agent、账户、关于、更新与社区构建签名状态说明。
- 命令行帮助、版本、命令说明、参数说明、状态输出、设计检查、USB/WLAN/Skitch 输出和 Clap 参数错误。
- Windows 安装器、卸载器基础文本来自 Inno Setup 对应语言资源；社区附加消息覆盖可信来源、未签名、PATH、欢迎和完成页面。
- 运行时切换语言、系统语言检测、保存偏好、英文回退、占位符、复数和伪本地化布局测试。

## 有意保留英文的内容

- 品牌名、公司名、产品名、机器型号和协议专名。
- PES、DST、EXP、JEF、VP3、PEC、PEN、SVG 等格式名和扩展名。
- MCP 工具名称、JSON Schema 字段、API 参数、内部标识符和通信命令。
- 快捷键、固定参数值、文件格式结构和机器协议字节。
- 用户设计中的文字、文件名、路径、外部服务返回和真实设备返回。
- 第三方系统原生对话框与操作系统自身错误。

## 显示边界翻译

核心库和 MCP 继续返回原始英文诊断，避免改变协议或机器可读行为。Studio 在 `src/studio/messages.rs` 中把已知问题映射为当前界面语言；未知的未来诊断仍回退英文，不会猜测或破坏数据。

CLI 的 Clap 错误只替换人工可读包装，包括错误标题、用法标题和帮助提示。参数名、用户输入、校验原因、退出码和参数语义保持不变。

## 审计复现

```sh
python tools/audit_l10n.py --json audit/l10n-audit.json --csv audit/l10n-inventory.csv
python tools/check_cli_i18n.py
python tools/check_cli_errors.py ./zigzag-cli.exe
```

权威完整性检查仍以 Rust 语言测试为准：

```sh
ZIGZAG_UPDATE_PO=0 cargo test --features gui --bin zigzag-studio language::
```
