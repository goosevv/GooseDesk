# Optional hosted native proof. Opens the real Save As dialog and cancels it.
# Nothing is saved; the installed production executable has no test-only switches.
param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:GOOSEDESK_RUNNER_TYPE -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or ![Environment]::Is64BitProcess) {
  throw 'Fresh GitHub-hosted Windows x64 runner required.'
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ((Split-Path -Leaf $Exe) -ne 'GooseDesk.exe') { throw 'Pass the installed candidate executable, not an installer.' }
$root = Join-Path $env:RUNNER_TEMP ('goosedesk-export-cancel-' + [Guid]::NewGuid())
$downloads = Join-Path $env:USERPROFILE 'Downloads'
New-Item -Path $root -ItemType Directory | Out-Null
$priorDb = $env:GOOSEDESK_DB_PATH
$priorDemo = $env:GOOSEDESK_SEED_DEMO
$env:GOOSEDESK_DB_PATH = Join-Path $root 'demo.sqlite'
$env:GOOSEDESK_SEED_DEMO = '1'
$buttonType = [System.Windows.Automation.ControlType]::Button
$desktop = [System.Windows.Automation.AutomationElement]::RootElement
$children = [System.Windows.Automation.TreeScope]::Children
$descendants = [System.Windows.Automation.TreeScope]::Descendants
$any = [System.Windows.Automation.Condition]::TrueCondition
$buttonCondition = [System.Windows.Automation.PropertyCondition]::new(
  [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $buttonType)
function Wait-ForUI([string]$Description, [scriptblock]$Find, [int]$Seconds = 30) {
  $until = [DateTime]::UtcNow.AddSeconds($Seconds)
  while ([DateTime]::UtcNow -lt $until) {
    try {
      $item = & $Find
      if ($item) { return $item }
    } catch [System.Windows.Automation.ElementNotAvailableException] {
      # Browser document can rebuild between a UIA search and reading Current.
    }
    Start-Sleep -Milliseconds 100
  }
  throw "Could not observe $Description."
}
function Buttons([System.Windows.Automation.AutomationElement]$Within) {
  $Within.FindAll($descendants, $buttonCondition) | Where-Object { $_.Current.IsEnabled -and !$_.Current.IsOffscreen }
}
function Click-NativeUI([System.Windows.Automation.AutomationElement]$Item) {
  $pattern = $null
  if (!$Item.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$pattern)) {
    throw "No InvokePattern for $($Item.Current.Name)."
  }
  ([System.Windows.Automation.InvokePattern]$pattern).Invoke()
}
function GooseDeskMarkdownPaths {
  foreach ($folder in @($root,$downloads)) {
    if (Test-Path -LiteralPath $folder -PathType Container) {
      Get-ChildItem -LiteralPath $folder -File -Filter 'GooseDesk*.md' | ForEach-Object FullName
    }
  }
}
$proc = $null
try {
  $filesBefore = @(GooseDeskMarkdownPaths)
  $proc = Start-Process -FilePath $Exe -WorkingDirectory $root -PassThru
  $main = Wait-ForUI 'main GooseDesk window' {
    $proc.Refresh()
    if (!$proc.HasExited -and $proc.MainWindowHandle -ne [IntPtr]::Zero) {
      [System.Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
    }
  }
  $open = Wait-ForUI 'native WebView tree-export button' {
    Buttons $main | Where-Object { $_.Current.Name -in @('Экспорт дерева','Експорт дерева','Export tree') } | Select-Object -First 1
  }
  Click-NativeUI $open
  $export = Wait-ForUI 'Markdown export action' {
    Buttons $main | Where-Object { $_.Current.Name -in @('Текст Markdown (.md)','Markdown text (.md)') } | Select-Object -First 1
  }
  Click-NativeUI $export
  $owner = [System.Windows.Automation.PropertyCondition]::new(
    [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $proc.Id)
  $dialog = Wait-ForUI 'real GooseDesk Save As window owned by the app process' {
    $desktop.FindAll($children,$owner) | Where-Object {
      $_.Current.Name -in @('Сохранить файл GooseDesk','Зберегти файл GooseDesk','Save GooseDesk export')
    } | Select-Object -First 1
  }
  $cancel = Wait-ForUI 'Save As Cancel button' {
    Buttons $dialog | Where-Object { $_.Current.AutomationId -eq '2' -or $_.Current.Name -in @('Cancel','Отмена','Скасувати') } | Select-Object -First 1
  }
  Click-NativeUI $cancel
  $null = Wait-ForUI 'closed native dialog' {
    $visible = @($desktop.FindAll($children,$owner) | Where-Object {
      $_.Current.Name -in @('Сохранить файл GooseDesk','Зберегти файл GooseDesk','Save GooseDesk export')
    })
    $visible.Count -eq 0 -and $main.Current.IsEnabled
  }
  if (Compare-Object -ReferenceObject (@('sentinel') + $filesBefore) -DifferenceObject (@('sentinel') + @(GooseDeskMarkdownPaths))) {
    throw 'A Markdown file appeared despite cancelling Save As.'
  }
  if (!$proc.CloseMainWindow() -or !$proc.WaitForExit(20000)) { throw 'Desktop did not close after cancelling export.' }
  Write-Host 'PASS real installed WebView opened its own native Save As dialog; Cancel closed it without saving.'
}
finally {
  if ($proc -and !$proc.HasExited) { Stop-Process -Id $proc.Id -ErrorAction SilentlyContinue }
  $env:GOOSEDESK_DB_PATH = $priorDb
  $env:GOOSEDESK_SEED_DEMO = $priorDemo
}
