[CmdletBinding()]
param(
    [ValidateSet('Install', 'Uninstall', 'Restore', 'Status')]
    [string]$Action = 'Install',
    [string]$InstallDir,
    [string]$SourceDir = (Join-Path $PSScriptRoot 'patch-files'),
    [string]$ManifestPath = (Join-Path $PSScriptRoot 'patch-manifest.json'),
    [string]$BackupDir
)

$ErrorActionPreference = 'Stop'
$script:LogPath = $null

function Write-Log {
    param([string]$Message)
    $line = '{0} {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Message
    Write-Host $line
    if ($script:LogPath) {
        Add-Content -LiteralPath $script:LogPath -Value $line -Encoding UTF8
    }
}

function Get-FileHash256 {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-TargetName {
    param([string]$Name)
    if ($Name -eq 'zigzag-cli.exe' -and
        -not (Test-Path -LiteralPath (Join-Path $InstallDir $Name)) -and
        (Test-Path -LiteralPath (Join-Path $InstallDir 'zigzag.exe'))) {
        return 'zigzag.exe'
    }
    return $Name
}

function Find-InstallDir {
    $candidates = [System.Collections.Generic.List[string]]::new()
    if ($env:ZIGZAG_DIR) { $candidates.Add($env:ZIGZAG_DIR) }
    foreach ($root in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA)) {
        if ($root) { $candidates.Add((Join-Path $root 'Programs\ZigZag')) }
        if ($root) { $candidates.Add((Join-Path $root 'ZigZag')) }
    }
    $uninstallRoots = @(
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    foreach ($root in $uninstallRoots) {
        Get-ItemProperty -Path $root -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.DisplayName -match '^ZigZag' -and $_.InstallLocation) {
                $candidates.Add($_.InstallLocation)
            }
        }
    }
    $fallback = $null
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath (Join-Path $candidate 'ZigZag.exe'))) {
            $resolved = (Resolve-Path -LiteralPath $candidate).Path
            if (-not $fallback) { $fallback = $resolved }
            try {
                $manifest = Assert-Manifest
                if ((Get-FileHash256 -Path (Join-Path $resolved 'ZigZag.exe')) -eq $manifest.files.'ZigZag.exe'.original) {
                    return $resolved
                }
            } catch {
                continue
            }
        }
    }
    if ($fallback) { return $fallback }
    throw '未找到 ZigZag。请用 -InstallDir "C:\path\to\ZigZag" 指定安装目录。'
}

function Get-RegistryValue {
    param([string]$KeyPath, [string]$Name)
    $key = $null
    try {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($KeyPath)
        if ($null -eq $key) { return $null }
        return $key.GetValue($Name, $null)
    } catch {
        return $null
    } finally {
        if ($key) { $key.Dispose() }
    }
}

function Set-RegistryValue {
    param([string]$KeyPath, [string]$Name, [string]$Value)
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($KeyPath)
    try {
        $key.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]::String)
    } finally {
        $key.Dispose()
    }
}

function Remove-RegistryValue {
    param([string]$KeyPath, [string]$Name)
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($KeyPath, $true)
    if ($null -eq $key) { return }
    $empty = $false
    try {
        if ($key.GetValueNames() -contains $Name) { $key.DeleteValue($Name) }
        $empty = $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0
    } finally {
        $key.Dispose()
    }
    if ($empty) { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey($KeyPath, $false) }
}

function Assert-Manifest {
    $manifest = Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.product -ne 'ZigZag' -or $manifest.version -ne '0.1.14') {
        throw "此补丁仅支持 ZigZag 0.1.14。清单版本：$($manifest.product) $($manifest.version)"
    }
    foreach ($name in @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')) {
        if (-not $manifest.files.$name.original -or -not $manifest.files.$name.patched) {
            throw "清单缺少 $name 的哈希值。"
        }
    }
    return $manifest
}

function Assert-Version {
    param([string]$Path, [string]$Expected)
    $actual = (Get-Item -LiteralPath $Path).VersionInfo.FileVersion
    if ($actual -ne $Expected) {
        throw "$Path 的文件版本为 $actual；需要 0.1.14。"
    }
}

function Install-Patch {
    $manifest = Assert-Manifest
    $names = @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')
    foreach ($name in $names) {
        $target = Join-Path $InstallDir (Get-TargetName $name)
        $source = Join-Path $SourceDir $name
        if (-not (Test-Path -LiteralPath $source)) { throw "缺少补丁文件：$source" }
        Assert-Version -Path $target -Expected '0.1.14'
        $hash = Get-FileHash256 -Path $target
        if ($hash -ne $manifest.files.$name.original) {
            if ($hash -eq $manifest.files.$name.patched) { throw "$name 已安装社区汉化补丁。" }
            throw "$name 与官方 0.1.14 构建不符（$hash），已停止安装。"
        }
        $sourceHash = Get-FileHash256 -Path $source
        if ($sourceHash -ne $manifest.files.$name.patched) {
            throw "$source 与 patch-manifest.json 不符（$sourceHash），已停止安装。"
        }
    }

    New-Item -ItemType Directory -Path $BackupDir -Force | Out-Null
    $backupManifestPath = Join-Path $BackupDir 'backup-manifest.json'
    if (Test-Path -LiteralPath $backupManifestPath) {
        $backup = Get-Content -LiteralPath $backupManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($backup.install_dir -and $backup.install_dir -ne $InstallDir) {
            throw "此备份属于 $($backup.install_dir)，不能用于 $InstallDir。"
        }
        foreach ($name in $names) {
            $hash = Get-FileHash256 -Path (Join-Path $BackupDir $name)
            if ($hash -ne $backup.files.$name) { throw "现有备份不完整或已更改：$name" }
        }
    } else {
        $backupFiles = [ordered]@{}
        foreach ($name in $names) {
            $target = Join-Path $InstallDir (Get-TargetName $name)
            Copy-Item -LiteralPath $target -Destination (Join-Path $BackupDir $name) -Force
            $backupFiles[$name] = Get-FileHash256 -Path (Join-Path $BackupDir $name)
        }
        $backup = [ordered]@{
            product = 'ZigZag'
            version = '0.1.14'
            created = (Get-Date).ToUniversalTime().ToString('o')
            install_dir = $InstallDir
            files = $backupFiles
            registry = [ordered]@{
                key = $manifest.registry.key
                name = $manifest.registry.name
                existed = ($null -ne (Get-RegistryValue $manifest.registry.key $manifest.registry.name))
                value = Get-RegistryValue $manifest.registry.key $manifest.registry.name
            }
        }
        $backup | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $backupManifestPath -Encoding UTF8
    }

    $oldRegistry = Get-RegistryValue $manifest.registry.key $manifest.registry.name
    $installed = [System.Collections.Generic.List[string]]::new()
    try {
        foreach ($name in $names) {
            $source = Join-Path $SourceDir $name
            $target = Join-Path $InstallDir (Get-TargetName $name)
            $temp = Join-Path $InstallDir ($name + '.zh-cn-new')
            Copy-Item -LiteralPath $source -Destination $temp -Force
            if ((Get-FileHash256 -Path $temp) -ne $manifest.files.$name.patched) {
                throw "临时补丁文件校验失败：$name"
            }
            Move-Item -LiteralPath $temp -Destination $target -Force
            $installed.Add($name)
        }
        Set-RegistryValue $manifest.registry.key $manifest.registry.name $manifest.registry.installed
    } catch {
        foreach ($name in $installed) {
            Copy-Item -LiteralPath (Join-Path $BackupDir $name) -Destination (Join-Path $InstallDir (Get-TargetName $name)) -Force
        }
        if ($null -eq $oldRegistry) {
            Remove-RegistryValue $manifest.registry.key $manifest.registry.name
        } else {
            Set-RegistryValue $manifest.registry.key $manifest.registry.name $oldRegistry
        }
        throw
    }
    Write-Log "已在 $InstallDir 安装 ZigZag 简体中文社区补丁"
}

function Restore-Patch {
    param([switch]$RemoveBackup)
    $manifest = Assert-Manifest
    if (-not (Test-Path -LiteralPath (Join-Path $BackupDir 'backup-manifest.json'))) {
        throw "在 $BackupDir 中未找到补丁备份。"
    }
    $backup = Get-Content -LiteralPath (Join-Path $BackupDir 'backup-manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $names = @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')
    foreach ($name in $names) {
        $saved = Join-Path $BackupDir $name
        $target = Join-Path $InstallDir (Get-TargetName $name)
        if (-not (Test-Path -LiteralPath $saved)) { throw "缺少备份文件：$saved" }
        if ((Get-FileHash256 -Path $saved) -ne $backup.files.$name) { throw "备份哈希不符：$name" }
        Assert-Version -Path $target -Expected '0.1.14'
        $current = Get-FileHash256 -Path $target
        if ($current -ne $manifest.files.$name.original -and $current -ne $manifest.files.$name.patched) {
            throw "$name 在补丁安装后已更改；为避免覆盖，已停止恢复。"
        }
    }
    $oldRegistry = Get-RegistryValue $manifest.registry.key $manifest.registry.name
    foreach ($name in $names) {
        $temp = Join-Path $InstallDir ($name + '.zh-cn-restore')
        Copy-Item -LiteralPath (Join-Path $BackupDir $name) -Destination $temp -Force
        Move-Item -LiteralPath $temp -Destination (Join-Path $InstallDir (Get-TargetName $name)) -Force
    }
    if ($backup.registry.existed) {
        Set-RegistryValue $manifest.registry.key $manifest.registry.name $backup.registry.value
    } else {
        Remove-RegistryValue $manifest.registry.key $manifest.registry.name
    }
    foreach ($name in $names) {
        $hash = Get-FileHash256 -Path (Join-Path $InstallDir (Get-TargetName $name))
        if ($hash -ne $manifest.files.$name.original) { throw "恢复后校验失败：$name" }
    }
    if ($RemoveBackup) { Remove-Item -LiteralPath $BackupDir -Recurse -Force }
    Write-Log "已在 $InstallDir 恢复官方 ZigZag 0.1.14"
}

if (-not $InstallDir) { $InstallDir = Find-InstallDir }
$InstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
if (-not $BackupDir) { $BackupDir = Join-Path $InstallDir '.zigzag-zh-cn-backup' }
$script:LogPath = Join-Path $InstallDir 'zigzag-zh-cn-patch.log'

switch ($Action) {
    'Install' { Install-Patch }
    'Restore' { Restore-Patch }
    'Uninstall' { Restore-Patch -RemoveBackup }
    'Status' {
        $manifest = Assert-Manifest
        foreach ($name in @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')) {
            $path = Join-Path $InstallDir (Get-TargetName $name)
            $hash = Get-FileHash256 -Path $path
            $state = if ($hash -eq $manifest.files.$name.original) { 'official' }
                elseif ($hash -eq $manifest.files.$name.patched) { 'community-zh' }
                else { 'unknown' }
            Write-Log "$name : $state : $hash"
        }
        Write-Log "Backup: $BackupDir"
    }
}
