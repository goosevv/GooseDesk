# Run only on fresh GitHub-hosted 64-bit Windows in pwsh. Candidate artifacts trusted by caller.
# No account, provider handoff, network download, elevated install, or production update.
param([Parameter(Mandatory)][string]$Installer,[Parameter(Mandatory)][string]$Manifest,
      [string]$PreviousInstaller,[string]$PreviousManifest)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:GOOSEDESK_RUNNER_TYPE -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or ![Environment]::Is64BitProcess) { throw 'Fresh hosted Windows x64 runner required' }
$dir = Join-Path $env:LOCALAPPDATA 'Programs\GooseDesk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GooseDesk'
$profile = Join-Path $env:RUNNER_TEMP ('goosedesk-profile-' + [guid]::NewGuid())
if ((Test-Path $dir) -or (Test-Path $key)) { throw 'Existing install: refuse to modify' }
New-Item -Path $profile -ItemType Directory | Out-Null
$env:GOOSEDESK_DB_PATH = Join-Path $profile 'ci-smoke.sqlite'
$env:GOOSEDESK_SEED_DEMO = '0'
function Install-Checked([string]$exe,[string]$json) {
  $exe=(Resolve-Path $exe).Path
  $m=Get-Content -Raw -LiteralPath $json | ConvertFrom-Json
  if (!$m.sha256 -or (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $m.sha256) { throw 'Artifact hash mismatch' }
  $p=Start-Process -FilePath $exe -ArgumentList '/S' -PassThru
  if (!$p.WaitForExit(90000) -or $p.ExitCode -ne 0) { throw "Silent install failed: $($p.ExitCode)" }
  $r=Get-ItemProperty -LiteralPath $key
  if ($r.DisplayVersion -ne $m.version -or $r.InstallLocation -ne $dir -or (Get-Content -Raw -LiteralPath (Join-Path $dir '.goosedesk-install')) -ne 'GooseDesk') {throw "Registered candidate mismatch"}
  $sc=Join-Path ([Environment]::GetFolderPath('Programs')) 'GooseDesk.lnk'
  $ln=(New-Object -ComObject WScript.Shell).CreateShortcut($sc)
  if (!(Test-Path $sc) -or $ln.TargetPath -ne (Join-Path $dir 'app\GooseDesk.exe')) { throw 'Start Menu shortcut target mismatch' }
  Write-Host "PASS installed and registered $($m.version), Start Menu target matches."
}
function Run-Checked {
  $p=Start-Process -FilePath (Join-Path $dir 'app\GooseDesk.exe') -PassThru
  $deadline=[DateTime]::UtcNow.AddSeconds(60)
  do {$p.Refresh(); if ($p.HasExited) {throw "Desktop exited at startup: $($p.ExitCode)"}; if ($p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -match 'GooseDesk' -and (Test-Path $env:GOOSEDESK_DB_PATH)) {break};Start-Sleep -Milliseconds 250} while ([DateTime]::UtcNow -lt $deadline)
  if ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.MainWindowTitle -notmatch 'GooseDesk' -or !(Test-Path $env:GOOSEDESK_DB_PATH)) {throw 'Named native window and disposable database not observed'}
  if (!$p.CloseMainWindow() -or !$p.WaitForExit(20000)) {throw 'Desktop did not close normally'}
  Write-Host 'PASS native top-level window, disposable SQLite creation and close.'
}
if ($PreviousInstaller) { if (!$PreviousManifest) {throw 'Previous manifest required'}; Install-Checked $PreviousInstaller $PreviousManifest; Run-Checked }
Install-Checked $Installer $Manifest
Run-Checked

# Windows PowerShell loads the desktop UI Automation assemblies from Windows.
& powershell.exe -NoLogo -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'windows-save-as-cancel.ps1') -Exe (Join-Path $dir 'app\GooseDesk.exe')
if ($LASTEXITCODE -ne 0) { throw 'Native Save As smoke failed' }
# Uninstaller may relaunch a detached child; poll registry and filesystem rather than trusting its launcher alone.
$p=Start-Process -FilePath (Join-Path $dir 'Uninstall.exe') -ArgumentList '/S' -PassThru
if (!$p.WaitForExit(90000) -or $p.ExitCode -ne 0) {throw 'Uninstaller failed'}
$deadline=[DateTime]::UtcNow.AddSeconds(45)
while (((Test-Path $key) -or (Test-Path (Join-Path $dir 'app\GooseDesk.exe'))) -and [DateTime]::UtcNow -lt $deadline) {Start-Sleep -Milliseconds 250}
if ((Test-Path $key) -or (Test-Path (Join-Path $dir 'app\GooseDesk.exe')) -or !(Test-Path $env:GOOSEDESK_DB_PATH)) {throw 'Uninstall or retained test profile failed'}
Write-Host 'PASS removed application and registration; disposable user profile retained.'
