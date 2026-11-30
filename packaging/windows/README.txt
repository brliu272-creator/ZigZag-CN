ZigZag 简体中文社区版 0.1.14（非官方、未签名）
================================================

ZigZag.exe       Studio 编辑器
zigzag-cli.exe   命令行工具
zigzag-mcp.exe   MCP 客户端启动桥接程序

这是非官方、未签名的社区构建，不是 ZigZag 官方发布版，也没有使用官方数字签名。
SmartScreen 提示未知发布者属于预期情况。安装前请核对 SHA256SUMS-zh-CN.txt。

安装与共存
----------
安装包默认安装到 %LOCALAPPDATA%\Programs\ZigZag-zh-CN，普通用户权限即可安装。
社区版使用独立 AppId、快捷方式、私有语言注册表项和 %APPDATA%\ZigZag-zh-CN
配置目录，不接管 zigzag:// 协议、文件关联或官方配置，也不会在卸载时删除官方版。

安装包可添加桌面快捷方式或将 zigzag-cli 加入 PATH。便携 ZIP 可直接解压运行，
不写安装注册表项或 PATH；首次运行按系统语言选择界面语言。

语言
----
程序内可在“首选项 > 通用 > 语言”切换英文或其他已支持语言。命令行可使用：

  zigzag-cli.exe --lang zh_Hans --help
  zigzag-cli.exe --lang en --help
  set ZIGZAG_LANG=zh_Hans

MCP
---
将客户端的 zigzag-mcp.exe 指向社区安装目录中的实际路径，例如：

  C:\Users\<用户>\AppData\Local\Programs\ZigZag-zh-CN\zigzag-mcp.exe

更多安装、补丁、兼容性和测试说明见 docs\zh-CN\。
上游项目：https://github.com/simpsoka/zigzag
许可证：Apache-2.0，详见 LICENSE、NOTICE 和 THIRD-PARTY-NOTICES.md。
