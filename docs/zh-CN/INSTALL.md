# ZigZag 0.1.14 简体中文社区版安装说明

本版本是**非官方、未签名的社区构建**，不是 ZigZag 官方发布版，也没有使用官方数字签名。安装前请确认下载来源可信，并核对交付目录中的 `SHA256SUMS-zh-CN.txt`。

## 1. 推荐：独立安装包

运行：

```text
ZigZag-0.1.14-zh-CN-x86_64-windows-setup.exe
```

- Windows x64；Windows 10 版本 1709 或更高。
- 默认安装到 `%LOCALAPPDATA%\Programs\ZigZag-zh-CN`，普通用户权限即可安装。
- 使用独立 AppId，可与官方版本共存；卸载社区版不会卸载官方版。
- 可选择桌面快捷方式和将 `zigzag-cli` 加入 PATH。
- 不注册、不接管 `zigzag://` 协议，也不接管文件打开关联。
- 只向私有注册表项 `HKCU\Software\ZigZag-zh-CN\Language` 写入语言；不改官方版偏好。
- 社区版使用 `%APPDATA%\ZigZag-zh-CN` 保存自己的设置、机器配置和会话，不迁移或覆盖官方配置。
- 卸载时移除本社区版安装的文件、其 PATH 条目和私有语言值；社区配置目录会保留，以免误删用户资料。

安装包默认使用简体中文。程序内可在“首选项 › 通用 › 语言”切换英文或其他已支持语言。

## 2. 便携 ZIP

将以下文件解压到有写入权限的文件夹：

```text
ZigZag-0.1.14-zh-CN-x86_64-windows.zip
```

直接运行 `ZigZag.exe`。命令行程序名为 `zigzag-cli.exe`，MCP 桥接程序名为 `zigzag-mcp.exe`。便携版不写安装注册表项，也不添加 PATH；首次运行按系统语言选择语言，中文系统会使用简体中文。

指定界面语言：

```powershell
.\ZigZag.exe --help
.\zigzag-cli.exe --lang zh_Hans --help
$env:ZIGZAG_LANG = 'zh_Hans'
.\ZigZag.exe
```

## 3. 官方 0.1.14 安装目录补丁

补丁只用于**未修改的官方 ZigZag 0.1.14 Windows x64**。它替换 `ZigZag.exe`、`zigzag-cli.exe`（代码保留旧名 `zigzag.exe` 的兼容分支）和 `zigzag-mcp.exe`，不修改设计文件、字体文件、用户配置或官方语言注册表值。补丁后的社区程序改用 `%APPDATA%\ZigZag-zh-CN`，不会自动导入或改写官方配置；恢复官方程序后，原有官方配置仍留在原目录。

> 注意：Windows 不区分大小写，`ZigZag.exe` 与小写 `zigzag.exe` 指向同一个文件，因此无法在普通 Windows 安装目录中同时放置 Studio 和旧名 CLI。当前官方 0.1.14 的 `zigzag-cli.exe` 布局已验证；旧名分支仅作为兼容逻辑保留，未在 Windows 上做场景验证。

先查看状态：

```powershell
powershell -NoProfile -File .\patch\community-patch.ps1 -Action Status
```

若自动检测不到，请显式指定目录：

```powershell
powershell -NoProfile -File .\patch\community-patch.ps1 -Action Status -InstallDir "E:\Program Files\ZigZag"
```

确认三个程序均为 `official` 后安装：

```powershell
powershell -NoProfile -File .\patch\community-patch.ps1 -Action Install -InstallDir "E:\Program Files\ZigZag"
```

安装前会验证版本、原始 SHA-256、补丁文件 SHA-256，并在安装目录的 `.zigzag-zh-cn-backup` 中备份三个程序和语言注册表状态。安装期间请关闭 ZigZag 和可能占用可执行文件的杀毒扫描。

恢复官方程序但保留备份：

```powershell
powershell -NoProfile -File .\patch\community-patch.ps1 -Action Restore -InstallDir "E:\Program Files\ZigZag"
```

恢复官方程序并删除补丁备份：

```powershell
powershell -NoProfile -File .\patch\community-patch.ps1 -Action Uninstall -InstallDir "E:\Program Files\ZigZag"
```

若 PowerShell 阻止本地脚本，可只在当前 PowerShell 进程中允许已签名或本地脚本，不要修改系统级执行策略：

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy RemoteSigned
```

## 4. 完整性检查

在交付目录中运行：

```powershell
Get-FileHash .\ZigZag-0.1.14-zh-CN-x86_64-windows-setup.exe -Algorithm SHA256
Get-FileHash .\ZigZag-0.1.14-zh-CN-x86_64-windows.zip -Algorithm SHA256
```

与 `SHA256SUMS-zh-CN.txt` 对照。Git Bash、macOS、Linux 可使用：

```sh
sha256sum -c SHA256SUMS-zh-CN.txt
```

`patch-manifest.json` 和 `patch-files` 中的 SHA-256 用于补丁安装前的强制校验。校验失败时不要安装。

## 5. 安全与隐私

- 汉化没有新增广告、遥测、数据收集或额外网络请求。
- 保留软件原有的机器通信、更新检查和 AI/MCP 外部服务行为；是否使用这些功能仍由原软件逻辑决定。
- 官方来源：<https://github.com/simpsoka/zigzag>。
- 社区构建未冒充官方签名；SmartScreen 提示未知发布者属于预期情况。
