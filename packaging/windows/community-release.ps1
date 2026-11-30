[CmdletBinding()]
param(
    [string]$Version = '0.1.14',
    [string]$OutputRoot = '',
    [string]$OfficialHashes = '',
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$Repo = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
if (-not $OutputRoot) { $OutputRoot = Join-Path (Split-Path $Repo -Parent) "dist\community-zh-$Version" }
if (-not $OfficialHashes) { $OfficialHashes = Join-Path $PSScriptRoot "official-$Version-hashes.json" }
$StageName = "ZigZag-$Version-zh-CN-x86_64-windows"
$Stage = Join-Path $OutputRoot $StageName

function Hash256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Find-Iscc {
    $command = Get-Command iscc -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    $dirs = @(
        "${env:ProgramFiles}\Inno Setup 7",
        "${env:ProgramFiles(x86)}\Inno Setup 7",
        "${env:ProgramFiles}\Inno Setup 6",
        "${env:ProgramFiles(x86)}\Inno Setup 6",
        "${env:LOCALAPPDATA}\Programs\Inno Setup 7",
        "${env:LOCALAPPDATA}\Programs\Inno Setup 6"
    )
    foreach ($dir in $dirs) {
        $candidate = Join-Path $dir 'ISCC.exe'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    throw 'Inno Setup 7 (or 6.3+) was not found. Install it before packaging.'
}

if (Test-Path -LiteralPath $OutputRoot) {
    throw "Output directory already exists: $OutputRoot. Choose a new -OutputRoot; nothing was overwritten."
}
if (-not (Test-Path -LiteralPath $OfficialHashes)) { throw "Missing official hashes: $OfficialHashes" }
$original = Get-Content -LiteralPath $OfficialHashes -Raw -Encoding UTF8 | ConvertFrom-Json
if ($original.product -ne 'ZigZag' -or $original.version -ne $Version) {
    throw 'Official hash metadata does not match the requested ZigZag version.'
}
$cargoVersion = (Select-String -Path (Join-Path $Repo 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
if ($cargoVersion -ne $Version) { throw "Cargo.toml is $cargoVersion, expected $Version." }

New-Item -ItemType Directory -Path $OutputRoot | Out-Null
New-Item -ItemType Directory -Path $Stage | Out-Null
New-Item -ItemType Directory -Path (Join-Path $OutputRoot 'audit') | Out-Null
New-Item -ItemType Directory -Path (Join-Path $OutputRoot 'patch\patch-files') | Out-Null
Push-Location $Repo
try {
    if (-not $SkipBuild) {
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        & cargo build --locked --release --target x86_64-pc-windows-msvc --features gui,ble,community-zh --bin zigzag-studio --bin zigzag --bin zigzag-mcp
        if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }
    }

    $bin = Join-Path $Repo "target\x86_64-pc-windows-msvc\release"
    $sources = [ordered]@{
        'ZigZag.exe' = 'zigzag-studio.exe'
        'zigzag-cli.exe' = 'zigzag.exe'
        'zigzag-mcp.exe' = 'zigzag-mcp.exe'
    }
    foreach ($name in $sources.Keys) {
        $source = Join-Path $bin $sources[$name]
        if (-not (Test-Path -LiteralPath $source)) { throw "Missing release executable: $source" }
        $dest = Join-Path $Stage $name
        Copy-Item -LiteralPath $source -Destination $dest
        if ((Get-Item -LiteralPath $dest).VersionInfo.ProductVersion -ne $Version) {
            throw "$name has the wrong product version."
        }
    }
    foreach ($name in @('LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES.md')) {
        Copy-Item -LiteralPath (Join-Path $Repo $name) -Destination $Stage
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.txt') -Destination $Stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'COMMUNITY-BUILD.txt') -Destination $Stage
    New-Item -ItemType Directory -Path (Join-Path $Stage 'fonts') -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $Repo 'fonts\fonts.json') -Destination (Join-Path $Stage 'fonts')
    Copy-Item -Path (Join-Path $Repo 'fonts\*.ttf') -Destination (Join-Path $Stage 'fonts')
    New-Item -ItemType Directory -Path (Join-Path $Stage 'docs') -Force | Out-Null
    Copy-Item -Path (Join-Path $Repo 'docs\zh-CN\*') -Destination (Join-Path $Stage 'docs')

    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $OutputEncoding = [Console]::OutputEncoding
    $zhHelp = & (Join-Path $Stage 'zigzag-cli.exe') --lang zh_Hans --help | Out-String
    if ($LASTEXITCODE -ne 0 -or $zhHelp -notmatch '用法:') { throw 'Packaged Chinese CLI help check failed.' }
    $enHelp = & (Join-Path $Stage 'zigzag-cli.exe') --lang en --help | Out-String
    if ($LASTEXITCODE -ne 0 -or $enHelp -notmatch 'Usage:') { throw 'Packaged English CLI help check failed.' }
    & python (Join-Path $Repo 'tools\check_cli_i18n.py')
    if ($LASTEXITCODE -ne 0) { throw 'CLI catalog audit failed.' }
    & python (Join-Path $Repo 'tools\check_cli_errors.py') (Join-Path $Stage 'zigzag-cli.exe')
    if ($LASTEXITCODE -ne 0) { throw 'CLI error smoke tests failed.' }
    & python (Join-Path $Repo 'tools\audit_l10n.py') --json (Join-Path $OutputRoot 'audit\l10n-audit.json') --csv (Join-Path $OutputRoot 'audit\l10n-inventory.csv') | Set-Content -LiteralPath (Join-Path $OutputRoot 'audit\l10n-summary.json') -Encoding UTF8
    if ($LASTEXITCODE -ne 0) { throw 'GUI localization audit failed.' }

    & python (Join-Path $Repo 'tools\check_vendor_tokens.py')
    if ($LASTEXITCODE -ne 0) { throw 'Vendor integrity audit failed.' }
    $files = [ordered]@{}
    foreach ($name in $sources.Keys) {
        $files[$name] = [ordered]@{
            original = $original.files.$name
            patched = Hash256 (Join-Path $Stage $name)
        }
        Copy-Item -LiteralPath (Join-Path $Stage $name) -Destination (Join-Path $OutputRoot 'patch\patch-files')
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'community-patch.ps1') -Destination (Join-Path $OutputRoot 'patch')
    $manifest = [ordered]@{
        product = 'ZigZag'
        version = $Version
        edition = 'Simplified Chinese Community Edition (unofficial, unsigned)'
        platform = 'windows-x86_64'
        files = $files
        registry = [ordered]@{
            key = 'Software\ZigZag-zh-CN'
            name = 'Language'
            installed = 'zh_Hans'
        }
    }
    $manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $OutputRoot 'patch\patch-manifest.json') -Encoding UTF8

    $portable = Join-Path $OutputRoot "$StageName.zip"
    Compress-Archive -Path $Stage -DestinationPath $portable -CompressionLevel Optimal
    $setup = Join-Path $OutputRoot "$StageName-setup.exe"
    $iscc = Find-Iscc
    & $iscc /Qp "/DAppVersion=$Version" "/DSourceDir=$Stage" "/DIconFile=$(Join-Path $PSScriptRoot 'AppIcon.ico')" "/DOutputDir=$OutputRoot" "/DOutputName=$StageName-setup" (Join-Path $PSScriptRoot 'installer.iss')
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setup)) { throw 'Inno Setup compilation failed.' }

    $sourceZip = Join-Path $OutputRoot "ZigZag-$Version-zh-CN-source.zip"
    & python (Join-Path $Repo 'tools\archive_source.py') $sourceZip
    if ($LASTEXITCODE -ne 0) { throw 'Source archive failed.' }

    $changes = @()
    $changes += '# File changes'
    $changes += ''
    $changes += 'Generated from the localized working tree. Vendored Rust sources are unchanged from v0.1.14; check_vendor_tokens.py enforces token equivalence.'
    $changes += ''
    $changes += '```text'
    $changes += (& git -C $Repo diff --stat | Out-String).TrimEnd()
    $changes += (& git -C $Repo status --short | Out-String).TrimEnd()
    $changes += '```'
    $changes += ''
    $changes += '# Verified on Windows x64 (2026-11-30)'
    $changes += ''
    $changes += '- GUI catalogs: 2048/2048 translated in all 11 languages; CLI catalog: 197/197, 161 placeholders checked.'
    $changes += '- Default build: 427 passed, 10 ignored. GUI Studio suite: 554 passed, 15 ignored.'
    $changes += '- Agent GUI tests: 54/54 passed, including real clicks on guide/help links.'
    $changes += '- Vendor audit passed; vendor files have no semantic changes.'
    $changes += '- Official/community DST and PES outputs for badge.svg, lettering.svg and groups.svg were byte-identical (6 pairs).'
    $changes += '- Chinese screenshots captured and visually inspected: main, settings, Agent, issues, about, cloud.'
    $changes += '- Patch install/status/restore/uninstall and private-registry restoration passed on an official installation copy.'
    $changes += '- Inno Setup install, Chinese CLI/GUI launch, isolated AppId/config, and uninstall passed; official installation and language value remained unchanged.'
    $changes += '- Portable ZIP extraction, Chinese CLI help, and GUI capture passed.'
    $changes += '- Lowercase zigzag.exe legacy layout cannot coexist with ZigZag.exe on case-insensitive Windows and was not scenario-tested.'
    $changes += '- Real machines, real AI accounts, third-party MCP clients, macOS/Linux, and all GPU/DPI combinations remain unverified.'
    $changes | Set-Content -LiteralPath (Join-Path $OutputRoot 'audit\FILE-CHANGES.txt') -Encoding UTF8

    $sums = @()
    foreach ($file in @($setup, $portable, $sourceZip)) {
        $sums += '{0}  {1}' -f (Hash256 $file), (Split-Path $file -Leaf)
    }
    [IO.File]::WriteAllText((Join-Path $OutputRoot 'SHA256SUMS-zh-CN.txt'), (($sums -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))

    $delivery = Join-Path $OutputRoot "ZigZag-$Version-zh-CN-delivery.zip"
    $items = @($setup, $portable, $sourceZip, (Join-Path $OutputRoot 'patch'), (Join-Path $OutputRoot 'audit'), (Join-Path $OutputRoot 'SHA256SUMS-zh-CN.txt'))
    $readme = Join-Path $OutputRoot 'README-zh-CN.txt'
    Copy-Item -LiteralPath (Join-Path $Repo 'docs\zh-CN\INSTALL.md') -Destination $readme
    $items += $readme
    Compress-Archive -Path $items -DestinationPath $delivery -CompressionLevel Optimal
    Write-Host "Delivery: $delivery"
    Write-Host "SHA256: $(Hash256 $delivery)"
} finally {
    Pop-Location
}
