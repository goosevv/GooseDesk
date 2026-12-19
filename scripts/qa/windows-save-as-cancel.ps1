# Hosted native proof. Opens the real Save As dialog and dismisses it without saving.
# Nothing is saved; the installed production executable has no test-only switches.
param([Parameter(Mandatory = $true)][string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:GOOSEDESK_RUNNER_TYPE -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or ![Environment]::Is64BitProcess) {
  throw 'Fresh GitHub-hosted Windows x64 runner required.'
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class GooseDeskQAPointer {
    [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPhysicalPoint(Point p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint flags);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool SetPhysicalCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
    delegate bool EachWindow(IntPtr hwnd, IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumWindows(EachWindow f, IntPtr arg);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint cmd);
    [DllImport("user32.dll", SetLastError=true)] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder value, int size);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder value, int size);
    public sealed class DialogHit {
        public IntPtr Handle;
        public bool ExactTitle, ExactOwner, DialogClass;
    }
    public static DialogHit[] Dialogs(IntPtr owner, uint expectedPid, string[] titles) {
        var found = new List<DialogHit>();
        EnumWindows(delegate(IntPtr hwnd, IntPtr arg) {
            uint actualPid;
            if (hwnd == owner || !IsWindowVisible(hwnd) || GetWindowThreadProcessId(hwnd, out actualPid) == 0 || actualPid != expectedPid) return true;
            var windowClass = new StringBuilder(64);
            GetClassName(hwnd, windowClass, windowClass.Capacity);
            var caption = new StringBuilder(128);
            GetWindowText(hwnd, caption, caption.Capacity);
            bool exactOwner = GetWindow(hwnd, 4) == owner; // GW_OWNER
            bool exactTitle = Array.IndexOf(titles, caption.ToString()) >= 0;
            bool dialogClass = windowClass.ToString() == "#32770";
            if (exactOwner || exactTitle || dialogClass) found.Add(new DialogHit { Handle=hwnd, ExactTitle=exactTitle, ExactOwner=exactOwner, DialogClass=dialogClass });
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }
    public static bool IsOwnedSaveDialog(IntPtr dialog, IntPtr owner, uint expectedPid, string[] titles) {
        uint ownerPid;
        if (dialog == IntPtr.Zero || owner == IntPtr.Zero ||
            GetWindowThreadProcessId(owner, out ownerPid) == 0 || ownerPid != expectedPid) return false;
        foreach (DialogHit hit in Dialogs(owner, expectedPid, titles))
            if (hit.Handle == dialog && hit.ExactOwner && hit.ExactTitle && hit.DialogClass) return true;
        return false;
    }
    public static bool CloseOwnedSaveDialog(IntPtr dialog, IntPtr owner, uint expectedPid, string[] titles) {
        // Never send input to the foreground globally, or to a reused/unverified handle.
        return IsOwnedSaveDialog(dialog, owner, expectedPid, titles) &&
            PostMessage(dialog, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
    }
    static bool Hit(Point p, IntPtr window, uint expectedPid) {
        IntPtr hit = WindowFromPhysicalPoint(p);
        uint actualPid;
        return hit != IntPtr.Zero && GetAncestor(hit, 2) == window &&
            GetWindowThreadProcessId(window, out actualPid) != 0 && actualPid == expectedPid;
    }
    public static bool Click(int x, int y, IntPtr window, uint expectedPid) {
        Point p = new Point { X = x, Y = y };
        if (window == IntPtr.Zero || !Hit(p, window, expectedPid) || !SetPhysicalCursorPos(x, y)) return false;
        if (!Hit(p, window, expectedPid)) return false;
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
        return true;
    }
}
'@
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ((Split-Path -Leaf $Exe) -ne 'GooseDesk.exe') { throw 'Pass the installed candidate executable, not an installer.' }
$root = Join-Path $env:RUNNER_TEMP ('goosedesk-export-cancel-' + [Guid]::NewGuid())
$downloads = Join-Path $env:USERPROFILE 'Downloads'
$documents = [Environment]::GetFolderPath('MyDocuments')
$desktopDir = [Environment]::GetFolderPath('DesktopDirectory')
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
function Wait-ForUI([string]$Description, [scriptblock]$Find, [int]$Seconds = 30, [switch]$AllowMissing) {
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
  if (!$AllowMissing) { throw "Could not observe $Description." }
}
function Buttons([System.Windows.Automation.AutomationElement]$Within) {
  $Within.FindAll($descendants, $buttonCondition) | Where-Object { $_.Current.IsEnabled -and !$_.Current.IsOffscreen }
}
function Click-NativeUI([System.Windows.Automation.AutomationElement]$Item, [System.Windows.Automation.AutomationElement]$Window, [int]$ProcessId) {
    # The WebView menu can disappear synchronously when a button is activated.
    # Use a checked desktop click instead of an InvokePattern request whose
    # response can be read only after the activated node disappears.
    $info = $Item.Current
    $bounds = $info.BoundingRectangle
    if (!$info.IsEnabled -or $info.IsOffscreen -or $bounds.IsEmpty -or $bounds.Width -lt 2 -or $bounds.Height -lt 2) {
        throw "No visible bounds for $($info.Name)."
    }
    $point = [System.Windows.Point]::new(0, 0)
    if (!$Item.TryGetClickablePoint([ref]$point) -or !$bounds.Contains($point)) {
        $point = [System.Windows.Point]::new($bounds.Left + $bounds.Width/2, $bounds.Top + $bounds.Height/2)
    }
    $x = [int][Math]::Round($point.X)
    $y = [int][Math]::Round($point.Y)
    $handle = [IntPtr]::new($Window.Current.NativeWindowHandle)
    if (!$bounds.Contains([double]$x, [double]$y) -or ![GooseDeskQAPointer]::Click($x, $y, $handle, [uint32]$ProcessId)) {
        throw "Could not safely hit $($info.Name) in its own GooseDesk window at ($x,$y)."
    }
    Write-Host "Used bounded native pointer for $($info.Name)."
}
function GooseDeskMarkdownPaths {
  foreach ($folder in (@($root,$downloads,$documents,$desktopDir) | Select-Object -Unique)) {
    if ($folder -and (Test-Path -LiteralPath $folder -PathType Container)) {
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
  Click-NativeUI $open $main $proc.Id
  $export = Wait-ForUI 'Markdown export action' {
    Buttons $main | Where-Object { $_.Current.Name -in @('Текст Markdown (.md)','Markdown text (.md)') } | Select-Object -First 1
  }
  Click-NativeUI $export $main $proc.Id
  [string[]]$titles = @('Сохранить файл GooseDesk','Зберегти файл GooseDesk','Save GooseDesk export')
  $mainHwnd = [IntPtr]::new($main.Current.NativeWindowHandle)
  $known = @{
    preparing = @('Подготовка файла…','Підготовка файлу…','Preparing download…')
    save_failed = @('Не удалось сохранить файл','Не вдалося зберегти файл','Could not save the file')
    api_failed = @('Не удалось скачать дерево','Не вдалося завантажити дерево','Could not download the tree')
    cancelled = @('Сохранение отменено','Збереження скасовано','Save cancelled')
    markdown_still_visible = @('Текст Markdown (.md)','Markdown text (.md)')
  }
  $diag = @{ last = '' }
  $dialogHandle = Wait-ForUI 'native owned Save As and its exact title' {
    $hits = @([GooseDeskQAPointer]::Dialogs($mainHwnd,[uint32]$proc.Id,$titles))
    $candidate = $hits | Where-Object { $_.ExactOwner -and $_.ExactTitle -and $_.DialogClass } | Select-Object -First 1
    if ($candidate) {
      Write-Host 'Observed exact same-PID native Save As, with ownership verified.'
      return $candidate.Handle
    }
    $state = @()
    foreach ($el in $main.FindAll($descendants,$any)) {
      $info = $el.Current
      if ($info.IsOffscreen -or !$info.Name) { continue }
      foreach ($stage in $known.Keys) {
        foreach ($label in $known[$stage]) {
          if ($info.Name.StartsWith($label,[StringComparison]::Ordinal)) { $state += $stage; break }
        }
      }
    }
    $summary = 'owned=' + @($hits | Where-Object { $_.ExactOwner }).Count + '; exactTitle=' + @($hits | Where-Object { $_.ExactTitle }).Count + '; classDialog=' + @($hits | Where-Object { $_.DialogClass }).Count + '; ui=' + (($state | Sort-Object -Unique) -join ',')
    if ($summary -ne $diag.last) { $diag.last = $summary; Write-Host "Save As diagnostic: $summary" }
    if ($state -contains 'save_failed' -or $state -contains 'api_failed' -or $state -contains 'cancelled') {
      throw "Markdown action reached a terminal UI state before the observed modal: $summary"
    }
  }
  $cancel = Wait-ForUI 'Save As Cancel button' {
    if ([GooseDeskQAPointer]::IsOwnedSaveDialog($dialogHandle,$mainHwnd,[uint32]$proc.Id,$titles)) {
      $dialog = [System.Windows.Automation.AutomationElement]::FromHandle($dialogHandle)
      Buttons $dialog | Where-Object { $_.Current.AutomationId -eq '2' -or $_.Current.Name -in @('Cancel','Отмена','Скасувати') } | Select-Object -First 1
    }
  } -Seconds 10 -AllowMissing
  if ($cancel) {
    if (![GooseDeskQAPointer]::IsOwnedSaveDialog($dialogHandle,$mainHwnd,[uint32]$proc.Id,$titles)) {
      throw 'The verified Save As window changed before Cancel.'
    }
    Click-NativeUI $cancel ([System.Windows.Automation.AutomationElement]::FromHandle($dialogHandle)) $proc.Id
  } else {
    if (![GooseDeskQAPointer]::CloseOwnedSaveDialog($dialogHandle,$mainHwnd,[uint32]$proc.Id,$titles)) {
      throw 'Cancel was not exposed by UI Automation and the owned Save As could not be closed.'
    }
    Write-Host 'Cancel not exposed by UI Automation; requested close on the verified Save As only.'
  }
  $null = Wait-ForUI 'closed native dialog' {
    $visible = @([GooseDeskQAPointer]::Dialogs($mainHwnd,[uint32]$proc.Id,$titles) | Where-Object {
      $_.ExactOwner -and $_.ExactTitle -and $_.DialogClass
    })
    $visible.Count -eq 0 -and $main.Current.IsEnabled
  }
  if (Compare-Object -ReferenceObject (@('sentinel') + $filesBefore) -DifferenceObject (@('sentinel') + @(GooseDeskMarkdownPaths))) {
    throw 'The observed Markdown file list changed despite dismissing Save As.'
  }
  if (!$proc.CloseMainWindow() -or !$proc.WaitForExit(20000)) { throw 'Desktop did not close after cancelling export.' }
  Write-Host 'PASS real installed WebView opened its own native Save As dialog; dismissal left no new Markdown file.'
}
finally {
  if ($proc -and !$proc.HasExited) { Stop-Process -Id $proc.Id -ErrorAction SilentlyContinue }
  $env:GOOSEDESK_DB_PATH = $priorDb
  $env:GOOSEDESK_SEED_DEMO = $priorDemo
}
