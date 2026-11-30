# 简体中文本地化维护指南

## 架构

- GUI 使用项目原有的 gettext 风格英文原文键：`tr`、`trc`、`tr!`、`trn!`。
- 模板：`po/zigzag.pot`；简体中文：`po/zh_Hans.po`；内部代码为 `zh_Hans`，接受 `zh-CN`、`zh-SG`、`zh-Hans` 等简体中文别名，不映射到繁体中文。
- CLI 使用独立目录 `po/cli_zh_Hans.po` 和 `src/cli_i18n.rs`，避免 GUI 依赖进入核心 CLI。
- 翻译在运行时嵌入可执行文件。语言优先级为：`ZIGZAG_LANG` → 已保存偏好 → 安装器私有语言值 → 系统区域设置 → 英文。
- 未知键和缺失翻译回退英文。参数占位符和复数形式由测试校验。
- `src/studio/messages.rs` 只在显示边界翻译已知核心/规划器问题文本；不改变核心、MCP、机器协议或返回给代理的原始数据。
- UI 字体由 `src/studio/theme.rs` 和 eframe 系统字体回退提供。`fonts/` 是刺绣字母设计字体，不属于 UI 字体，不得为汉化替换或修改。
- 社区版使用 Cargo feature `community-zh`，在关于页和 Windows 版本资源中明确标记为非官方、未签名社区构建。

## 禁止修改的固定内容

MCP 工具名称、JSON Schema 字段、API 参数、通信协议、文件格式结构、内部标识符、快捷键、默认参数、精度、针迹算法均不得因翻译而改变。只能使用精确的、带上下文的文本替换，不能全局替换程序标识符。

## 新增或修改 GUI 文本

1. 在源码中使用 `tr("English source")`；同一英文原文有不同含义时使用 `trc("context", "English source")`。
2. 对动态句使用 `tr!("... {name}", name = value)`，对复数使用 `trn!`。
3. 更新模板和所有语言目录：

   ```sh
   ZIGZAG_UPDATE_PO=1 cargo test --features gui --bin zigzag-studio language::tests::translation_files_are_current -- --nocapture
   ```

4. 填写新增条目。简中条目必须非空，其他语言也保持完整，确保英文回退之外的现有语言不回退。
5. 更新术语时同步 `docs/zh-CN/terminology.csv`。
6. 运行检查和测试：

   ```sh
   cargo fmt -p zigzag -- --check
   python tools/check_cli_i18n.py
   python tools/audit_l10n.py --json dist/audit/l10n-audit.json --csv dist/audit/l10n-inventory.csv
   cargo test
   cargo test --features gui
   ZIGZAG_UPDATE_PO=0 cargo test --features gui --bin zigzag-studio language:: -- --nocapture
   ```

`language::fits::each_translation_fits` 会检查所有语言的裁切和重叠，耗时较长，应完整运行。布局失败应优先缩短译文或调整显示布局，不得放大默认字号或破坏其他语言。

## 新增或修改 CLI 文本

- CLI 源码中的 `t!` / `cli_tr("...")` 英文原文必须存在于 `po/cli_zh_Hans.po`。
- 带值模板使用 `{name}` 占位符。
- 只本地化帮助、状态和错误显示；Clap 参数名、值解析、校验规则、退出码、机器可读输出保持不变。
- 运行 `python tools/check_cli_i18n.py`，该工具会检查缺失、孤立、空译、未翻译英文及占位符。
- 修改 Clap 错误包装后，至少手工验证缺失参数、未知参数、无效值、未知子命令和缺失选项值。

## 文本清单和术语

- `docs/zh-CN/terminology.csv` 是人工维护的术语表。
- `tools/audit_l10n.py` 从 POT、中文目录和源码生成完整 JSON/CSV 清单。
- `po/english-only.txt` 限制未标记 UI 文本数量；不得通过扩大允许数量来绕过检查。
- 品牌名、格式扩展名、协议词和固定语法有意排除，不算遗漏。
- 第三方系统对话框、操作系统错误、外部 AI 服务返回和真实设备返回不能在静态扫描中完全验证，见 `KNOWN-ISSUES.md`。

## 构建社区版

Windows x64：

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc --features gui,ble,community-zh --bin zigzag-studio --bin zigzag --bin zigzag-mcp
```

`packaging/windows/community-release.ps1` 设置静态 CRT、生成便携 ZIP、补丁清单、安装包、审计产物和最终交付 ZIP。安装包需要 Inno Setup 7（也兼容 6.3 以上）；脚本不会对任何文件签名。

GitHub Actions 工作流 `.github/workflows/windows-community-zh.yml` 只构建和上传社区工件，不调用官方签名流程，不上传至官方 Release。

## 升级流程

1. 以新的官方版本为基础，复核上游源码和 i18n 架构变化。
2. 合并本地化修改，避免格式化整个 `vendor/`；算法目录不得带入逻辑改动。
3. 重新生成 POT，补齐所有语言的新条目。
4. 更新 `Cargo.toml`、安装器欢迎文本、补丁版本检查和原始哈希。
5. 重跑全部测试、布局检查、CLI 错误测试和针迹等价比较。
6. 在干净 Windows x64 环境测试安装、便携运行、补丁安装/恢复/卸载。
7. 生成校验和、审计报告、文件变更清单和最终 ZIP。
8. 物理刺绣机、真实 AI 账户和外部服务需单独实机验证，不能用静态测试代替。

## 质量门槛

发布前必须满足：

- GUI POT 条目 100% 有非空中文翻译，占位符和复数形式一致。
- CLI 独立目录无缺失、孤立、空译或占位符错误。
- 全语言布局检查通过。
- 所有 Rust 测试通过。
- 中文与英文帮助、错误包装和语言切换正常。
- 同一设计和参数在官方与社区 CLI 下生成一致的针迹输出。
- 补丁版本/哈希/备份/回滚验证通过，且不触碰设计文件；旧名 `zigzag.exe` 在 Windows 上无法与 `ZigZag.exe` 同时存在，应在支持大小写敏感文件系统的环境单独验证该兼容分支。
- 安装包、便携包、补丁和最终 ZIP 的 SHA-256 已生成并核对。
