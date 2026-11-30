# 测试记录

测试日期：2026-11-30。环境：Windows x64、Rust 1.96.0、ZigZag 0.1.14。

## 已通过

| 测试 | 结果 |
|---|---|
| `cargo fmt -p zigzag -- --check` | 通过 |
| `python tools/check_cli_i18n.py` | 197 条目录、197 条非空翻译、161 处占位符，0 错误 |
| `python tools/audit_l10n.py` | GUI 2048/2048，100%，无失败 |
| `python tools/check_vendor_tokens.py` | 通过；vendor Rust 无语义改动 |
| `cargo test --locked --no-default-features` | 427 通过，10 忽略，0 失败 |
| `cargo test --locked --features gui --bin zigzag-studio -- --test-threads=1` | 554 通过，15 忽略，0 失败 |
| Agent GUI 专项测试 | 54/54 通过，包括真实鼠标点击指南和帮助链接 |
| `cargo check --locked --features gui,ble` | 通过 |
| `cargo check --locked --features gui,ble,community-zh` | 通过 |
| `cargo test --bin zigzag` | 14/14 通过 |
| CLI 中文帮助 | 命令、选项、默认值、可选值和用法均为中文 |
| CLI 中文参数错误 | 缺失必需参数、未知参数、无效值、未知子命令、缺失选项值五类通过 |
| CLI 英文回归 | 英文帮助和错误包装保留，退出码为 2 |
| PowerShell 脚本解析 | 补丁、发布和生命周期测试脚本通过 |
| Python 工具编译检查 | `tools/` 全部通过 |
| 安装器语言资源键一致性 | 12 种语言通过 |
| 官方/社区针迹等价 | badge、lettering、groups 的 DST/PES 共 6 对逐字节一致 |
| 中文 GUI 截图 | 主界面、首选项、Agent、问题、关于、云端均已启动、截图并人工检查 |
| 补丁生命周期 | 官方安装副本上的安装、状态、恢复、卸载、备份和私有注册表还原通过 |
| 官方安装保护 | 原官方三个可执行文件哈希未变，官方语言值仍为 `en` |
| Inno Setup 安装/卸载 | 隔离目录安装、中文 CLI/GUI 启动、独立 AppId 和配置、彻底卸载通过 |
| 便携 ZIP | 解压、中文 CLI 帮助、GUI 启动和截图通过 |
| 静态 CRT Windows x64 release 构建 | 通过；三个可执行文件均未签名 |

## 测试命令

```sh
cargo fmt -p zigzag -- --check
python tools/check_cli_i18n.py
python tools/audit_l10n.py
python tools/check_vendor_tokens.py
cargo test --locked --no-default-features
cargo test --locked --features gui -- --test-threads=1
ZIGZAG_UPDATE_PO=0 cargo test --features gui --bin zigzag-studio language::
cargo check --locked --features gui,ble
cargo check --locked --features gui,ble,community-zh
```

发布脚本还会运行：

```sh
python tools/check_cli_errors.py ./zigzag-cli.exe
python tools/check_stitch_equivalence.py ./official-zigzag.exe ./zigzag-cli.exe examples/badge.svg examples/lettering.svg examples/groups.svg
python tools/capture_gui.py ./ZigZag.exe examples/badge.svg ./screenshots
```

补丁生命周期测试使用官方安装副本，不修改真实官方安装目录：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\test_patch_lifecycle.ps1 `
  -SourceDir 'E:\path\to\official-copy' `
  -InstallDir 'E:\path\to\fresh-test-directory' `
  -ManifestPath '.\patch\patch-manifest.json'
```

## 范围限制

真实刺绣机、真实 AI 账户、第三方 MCP 客户端、macOS/Linux 和全部显卡/DPI 组合未验证，详见 `KNOWN-ISSUES.md`。GUI 截图证明程序能够启动并绘制对应界面，不能替代人工检查所有交互状态。

旧版小写 `zigzag.exe` CLI 布局无法与 `ZigZag.exe` 在 Windows 不区分大小写的文件系统上同时存在，因此该兼容分支未做场景验证；当前官方 0.1.14 的 `zigzag-cli.exe` 布局已完整验证。
