param(
    [Parameter(Mandatory = $true)]
    [string]$SourceDir,
    [Parameter(Mandatory = $true)]
    [string]$InstallDir,
    [Parameter(Mandatory = $true)]
    [string]$ManifestPath,
    [string]$Output = (Join-Path (Get-Location) 'patch-lifecycle-results.txt')
)

$ErrorActionPreference = 'Stop'
$ManifestPath = (Resolve-Path -LiteralPath $ManifestPath).ProviderPath
$Patch = Join-Path (Split-Path $PSScriptRoot -Parent) 'packaging\windows\community-patch.ps1'
$PatchFiles = Join-Path (Split-Path $ManifestPath -Parent) 'patch-files'
$manifest = Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$lines = [Collections.Generic.List[string]]::new()
function Record([string]$Text) {
    $lines.Add($Text)
    Write-Host $Text
}
function Invoke-Patch([string]$Action, [string]$Dir, [string]$Source = $PatchFiles) {
    $log = Join-Path $Dir "lifecycle-$Action.log"
    & $Patch -Action $Action -InstallDir $Dir -SourceDir $Source -ManifestPath $ManifestPath *> $log
    if (-not $?) { throw "$Action failed in $Dir" }
}
function Assert-Hash([string]$Path, [string]$Expected) {
    $actual = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $Expected) { throw "Hash mismatch for ${Path}: $actual != $Expected" }
}
function Test-State([string]$Dir, [string]$CliName, [string]$Edition) {
    foreach ($name in @('ZigZag.exe', $CliName, 'zigzag-mcp.exe')) {
        $manifestName = if ($CliName -eq 'zigzag.exe' -and $name -eq 'zigzag.exe') { 'zigzag-cli.exe' } else { $name }
        $expected = $manifest.files.$manifestName.patched
        if ($Edition -eq 'official') { $expected = $manifest.files.$manifestName.original }
        $path = Join-Path $Dir $name
        Assert-Hash $path $expected
        Record "  $name : $Edition"
    }
    $backup = Join-Path $Dir '.zigzag-zh-cn-backup'
    if ($Edition -eq 'community') {
        if (-not (Test-Path -LiteralPath (Join-Path $backup 'backup-manifest.json'))) { throw 'Missing backup manifest' }
        $saved = Get-Content -LiteralPath (Join-Path $backup 'backup-manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($name in @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')) {
            Assert-Hash (Join-Path $backup $name) $manifest.files.$name.original
        }
        Record '  Backup: three valid official binaries'
    } elseif (Test-Path -LiteralPath $backup) {
        Record '  Backup retained'
    } else {
        Record '  Backup absent'
    }
}
function Copy-Official([string]$Dir) {
    New-Item -ItemType Directory -Path $Dir -Force | Out-Null
    foreach ($name in @('ZigZag.exe', 'zigzag-cli.exe', 'zigzag-mcp.exe')) {
        Copy-Item -LiteralPath (Join-Path $SourceDir $name) -Destination (Join-Path $Dir $name)
    }
    if (Test-Path -LiteralPath (Join-Path $SourceDir 'settings.json')) {
        Copy-Item -LiteralPath (Join-Path $SourceDir 'settings.json') -Destination (Join-Path $Dir 'settings.json')
    }
}

if (Test-Path -LiteralPath $InstallDir) { throw "Test directory already exists: $InstallDir" }
Copy-Official $InstallDir
Test-State $InstallDir 'zigzag-cli.exe' 'official'
$originalRegistry = $null
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\ZigZag-zh-CN')
if ($key) {
    $originalRegistry = $key.GetValue('Language', $null)
    $key.Dispose()
}
$failure = $null
try {
    Record 'Lifecycle: install standard CLI names'
    Invoke-Patch 'Install' $InstallDir
    Test-State $InstallDir 'zigzag-cli.exe' 'community'
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\ZigZag-zh-CN')
    if (-not $key -or $key.GetValue('Language') -ne 'zh_Hans') { throw 'Private language registry was not installed' }
    $key.Dispose()
    Record '  Private language registry: zh_Hans'
    Invoke-Patch 'Restore' $InstallDir
    Test-State $InstallDir 'zigzag-cli.exe' 'official'
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\ZigZag-zh-CN')
    $restored = if ($key) { $key.GetValue('Language', $null) } else { $null }
    if ($key) { $key.Dispose() }
    if ($restored -ne $originalRegistry) { throw 'Registry state was not restored' }
    $registryLabel = if ($null -eq $originalRegistry) { '<absent>' } else { $originalRegistry }
    Record "  Registry restored: $registryLabel"
    Invoke-Patch 'Uninstall' $InstallDir
    Test-State $InstallDir 'zigzag-cli.exe' 'official'
    Record 'Lifecycle standard names: OK'
    Record 'Legacy lowercase zigzag.exe layout is not constructible on this case-insensitive Windows filesystem.'
    Record 'Patch lifecycle: OK'
} catch {
    $failure = $_
    Record ("ERROR: " + $_.Exception.Message)
} finally {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\ZigZag-zh-CN')
    $finalRegistry = if ($key) { $key.GetValue('Language', $null) } else { $null }
    if ($key) { $key.Dispose() }
    if ($finalRegistry -ne $originalRegistry) {
        $message = 'Final registry state differs from pre-test state: ' + $(if ($null -eq $finalRegistry) { '<absent>' } else { $finalRegistry })
        if ($null -eq $failure) { $failure = [ArgumentException]::new($message) }
        Record ("ERROR: " + $message)
        $backup = Join-Path $InstallDir '.zigzag-zh-cn-backup'
        if (Test-Path -LiteralPath $backup) {
            try {
                Invoke-Patch 'Restore' $InstallDir
                Record '  Cleanup restore completed'
            } catch {
                Record ("ERROR: Cleanup restore failed: " + $_.Exception.Message)
            }
        }
    }
    [IO.File]::WriteAllLines($Output, $lines, [Text.UTF8Encoding]::new($false))
}
if ($null -ne $failure) { throw $failure }
