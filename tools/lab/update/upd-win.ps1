# Update now, end to end, on Windows: the portable zip path (README.md). Off-screen test copies in
# folders of their own (never the installed MDM), fake 9.9.9 releases signed with a throwaway key
# made for this run (mkrel.py), served by the lab server on 127.0.0.1. Needs a release-mode build
# with the `test-update` feature (Install::detect says "built from source" in debug builds).
#
#   tools\lab\update\upd-win.ps1 -Exe target\release\misterdownloadmanager.exe -Server target\release\labserver.exe
#   ... -Only good,bad-hash         some scenarios
#   ... -Shots -ShotDir <folder>    also Download complete and "Installing the update..." in
#                                   en, de, ar, light and dark (the scenarios still run first)
#
# Scenarios and what each must show (the run fails otherwise, exit code 1):
#   good            downloaded, checked, put in place, the new copy started with /updated, the old ended
#   bad-hash        refused: nothing replaced, nothing started
#   other-key       the checksum list signed by another key: refused, nothing replaced or started
#   close-download  the window closed while it downloads (1 MB/s): nothing replaced or started
#   close-install   the window closed during "Installing the update...": replaced, nothing started
#   killed          MDM ended while the files are being put in place: its program is there, starts,
#                   and that start puts the old version back whole
#
# -DataRoot <folder on another drive>: the copies' data, so the update's files too, are kept there.
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][string]$Server,
  [string]$Work = "",
  [string[]]$Only = @(),
  [switch]$Shots,
  [string]$ShotDir = "",
  [string]$DataRoot = "",
  [int]$Port = 8298,
  [int]$SlowPort = 8297
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$Exe = (Resolve-Path $Exe).Path
$Server = (Resolve-Path $Server).Path
$Exe0 = $Exe
if (-not $Work) { $Work = Join-Path $root "target\update-e2e" }
if (Test-Path $Work) { Remove-Item -Recurse -Force $Work }
New-Item -ItemType Directory -Force $Work | Out-Null
if ($Shots -and -not $ShotDir) { $ShotDir = Join-Path $Work "shots" }
if ($ShotDir) { New-Item -ItemType Directory -Force $ShotDir | Out-Null }
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class UW {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static List<KeyValuePair<IntPtr,string>> Of(uint pid) {
    var r = new List<KeyValuePair<IntPtr,string>>();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) {
        var sb = new StringBuilder(512); GetWindowText(h, sb, 512);
        r.Add(new KeyValuePair<IntPtr,string>(h, sb.ToString()));
      }
      return true;
    }, IntPtr.Zero);
    return r;
  }
}
"@
$t0 = Get-Date
# To the console and log.txt, never to the pipeline (a function's output is its result).
function Log([string]$m) {
  $l = "[{0,6:N1}s] {1}" -f ((Get-Date) - $t0).TotalSeconds, $m
  Write-Host $l
  Add-Content -Encoding utf8 -Path "$Work\log.txt" -Value $l
}
$WM_CLOSE = 0x10

# --- The releases: one folder each, signed with this run's throwaway keys.
$keys = "$Work\keys"
$base = "http://127.0.0.1:$Port/files"
$asset = "MisterDownloadManager-9.9.9-portable.zip"
function Release([string]$name, [string[]]$more) {
  $out = "$Work\rel-$name"
  & python "$PSScriptRoot\mkrel.py" --keys $keys --out $out --base $base --asset $asset --kind zip `
    --program $Exe --program-name misterdownloadmanager.exe @more | ForEach-Object { Log "  $_" }
  if ($LASTEXITCODE) { throw "mkrel.py failed" }
  $out
}
# The small files of the "killed" scenario.
$many = 10000
Log "making the fake releases (throwaway keys in $keys)"
$rel = @{
  "good" = Release "good" @()
  "bad-hash" = Release "bad-hash" @("--sums", "bad")
  "other-key" = Release "other-key" @("--signer", "other")
  "many" = Release "many" @("--files", "$many")
  "slow" = Release "slow" @("--pad", "30", "--asset-base", "http://127.0.0.1:$SlowPort")
}
$key = "$keys\test-key.asc"

# --- "killed": MDM ended with some of the files in place and some still waiting, then started again.
function Stop-Halfway($app, [string]$copy) {
  $update = "$copy\.mdm-update"; $exe = "$copy\misterdownloadmanager.exe"
  $r = @{ halfway = $false; program = $false; starts = $false; whole = $false }
  $until = (Get-Date).AddSeconds(90)
  while ((Get-Date) -lt $until) {
    if ([IO.File]::Exists("$update\list") -and -not [IO.File]::Exists("$update\new\many\00100.txt")) { break }
  }
  # Not Stop-Process: the update can be over by the time it ends MDM.
  $app.Kill()
  $app.WaitForExit()
  $new = @([IO.Directory]::GetFiles("$copy\many") | Where-Object { [IO.File]::ReadAllText($_) -eq "new`n" }).Count
  $waiting = if (Test-Path "$update\new\many") { [IO.Directory]::GetFiles("$update\new\many").Count } else { 0 }
  Log "  MDM ended: $new files of the new version in place, $waiting waiting"
  $r.halfway = $new -gt 0 -and $waiting -gt 0
  $r.program = (Test-Path $exe) -and (Get-FileHash $exe).Hash -eq (Get-FileHash $Exe0).Hash
  $again = Start-Process -PassThru $exe
  for ($i = 0; $i -lt 300 -and -not $r.starts; $i++) { Start-Sleep -Milliseconds 100; $r.starts = @([UW]::Of([uint32]$again.Id)).Count -gt 0 }
  $new = @([IO.Directory]::GetFiles("$copy\many") | Where-Object { [IO.File]::ReadAllText($_) -ne "old`n" }).Count
  $left = (Get-ChildItem $copy -Force -Name | Sort-Object) -join ", "
  Log "  started again: $new files of the new version left; folder: $left"
  $r.whole = $new -eq 0 -and $left -eq "data, many, misterdownloadmanager.exe" -and [IO.Directory]::GetFiles("$copy\many").Count -eq $many
  $r
}

# --- One run: a copy in its own folder (portable: data\ beside it), its update window, Update now.
function Run([string]$name, [string]$relDir, [int]$hold = 0, [string]$close = "", [string]$lang = "en",
             [bool]$dark = $false, [bool]$shots = $false) {
  $w = "$Work\$name"; $copy = "$w\copy"
  New-Item -ItemType Directory -Force "$copy\data", "$w\Downloads" | Out-Null
  Copy-Item $Exe "$copy\misterdownloadmanager.exe"
  $data = "$copy\data"
  if ($DataRoot) { $data = Join-Path $DataRoot "mdm-update-$name-$PID"; New-Item -ItemType Directory -Force $data | Out-Null }
  if ($close -eq "kill") {
    New-Item -ItemType Directory "$copy\many" | Out-Null
    0..($many - 1) | ForEach-Object { [IO.File]::WriteAllText(("$copy\many\{0:D5}.txt" -f $_), "old`n") }
  }
  # The settings every run starts from (docs-shots.ps1's), written by Python: exact JSON, no BOM.
  @'
import json, sys
path, lang, dark, dl = sys.argv[1:5]
dark = dark == "1"
cats = ["General", "Compressed", "Documents", "Music", "Programs", "Video", "Torrents"]
s = dict(language=lang, language_asked=True, helpers_asked=True, extension_never_ask=True,
         update_check=False, torrent_incoming=False, torrent_upnp=False, torrent_dht=False,
         torrent_lsd=False, dark_mode_support=dark, always_dark=dark,
         category_dirs=[[c, dl] for c in cats])
json.dump({"next_id": 1, "items": [], "version": 2, "settings": s}, open(path, "w"))
'@ | python - "$data\downloads.json" $lang $(if ($dark) { "1" } else { "0" }) "$w\Downloads"
  $srv = Start-Process -PassThru -WindowStyle Hidden $Server -ArgumentList "--bind", "127.0.0.1:$Port", "--files", $relDir
  $slow = $null
  if ($close -eq "download") {
    $slow = Start-Process -PassThru -WindowStyle Hidden python -ArgumentList "`"$PSScriptRoot\slowserve.py`"", "`"$relDir`"", "$SlowPort", "1000000"
  }
  $env:MDM_OFFSCREEN = "1"
  $env:MDM_DATA_DIR = $data
  $env:MDM_UPDATE_FEED = "$base/latest.json"
  $env:MDM_TEST_UPDATE_KEY = $key
  if ($hold) { $env:MDM_TEST_UPDATE_HOLD = "$hold" } else { Remove-Item Env:MDM_TEST_UPDATE_HOLD -ErrorAction SilentlyContinue }
  $r = @{ started = $false; oldEnded = $false; marker = $false }
  try {
    $app = Start-Process -PassThru "$copy\misterdownloadmanager.exe"
    $main = $null
    for ($i = 0; $i -lt 200 -and -not $main; $i++) { Start-Sleep -Milliseconds 100; $main = [UW]::Of([uint32]$app.Id) | Select-Object -First 1 }
    if (-not $main) { throw "$name`: MDM showed no window" }
    Start-Sleep 2
    $suffix = "$lang-" + $(if ($dark) { "dark" } else { "light" })
    if ($shots) {
      $before = [UW]::Of([uint32]$app.Id) | ForEach-Object { $_.Key }
      & "$copy\misterdownloadmanager.exe" /d "http://127.0.0.1:$Port/zipgen/2M/holiday-photos.zip" /p "$w\Downloads" /n | Out-Null
      Start-Sleep 4
      $dc = [UW]::Of([uint32]$app.Id) | Where-Object { $before -notcontains $_.Key } | Select-Object -Last 1
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $dc.Value -Out "$ShotDir\download-complete-$suffix.png" | Out-Null
      Log "  shot download-complete-$suffix.png ($($dc.Value))"
      [UW]::PostMessage($dc.Key, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
      Start-Sleep 1
    }
    $before = [UW]::Of([uint32]$app.Id) | ForEach-Object { $_.Key }
    & "$copy\misterdownloadmanager.exe" /show updates | Out-Null
    $upd = $null
    for ($i = 0; $i -lt 150 -and -not $upd; $i++) { Start-Sleep -Milliseconds 100; $upd = [UW]::Of([uint32]$app.Id) | Where-Object { $before -notcontains $_.Key } | Select-Object -First 1 }
    if (-not $upd) { throw "$name`: no update window" }
    Start-Sleep 2
    & "$copy\misterdownloadmanager.exe" /show update-now | Out-Null
    Log "  Update now pressed ($($upd.Value))"
    if ($close -eq "kill") { return Stop-Halfway $app $copy }
    if ($close -eq "download") {
      Start-Sleep -Milliseconds 1500
      [UW]::PostMessage($upd.Key, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
      Log "  the update window closed while it downloads"
    }
    if ($shots) {
      # Downloaded and checked well within this; the hold keeps "Installing the update...".
      Start-Sleep 12
      & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$ShotDir\update-installing-$suffix.png" | Out-Null
      Log "  shot update-installing-$suffix.png"
      return $r
    }
    if ($close -eq "install") {
      Start-Sleep 3
      [UW]::PostMessage($upd.Key, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
      Log "  the update window closed during 'Installing the update...'"
    }
    $deadline = (Get-Date).AddSeconds([Math]::Max(30, $hold + 25))
    while ((Get-Date) -lt $deadline) {
      if (-not $r.oldEnded -and $app.HasExited) { $r.oldEnded = $true; Log "  the old copy ended" }
      if (-not $r.started) {
        $new = Get-CimInstance Win32_Process -Filter "Name='misterdownloadmanager.exe'" | Where-Object { $_.CommandLine -like "*$copy*" -and $_.CommandLine -like "*/updated*" }
        if ($new) { $r.started = $true; Log "  a new copy started: $($new.CommandLine)" }
      }
      if ($r.oldEnded -and $r.started) { break }
      Start-Sleep -Milliseconds 250
    }
    if (-not $r.started) {
      $still = [UW]::Of([uint32]$app.Id) | Where-Object { $_.Key -eq $upd.Key }
      if ($still) { & "$root\tools\lab\cap-own.ps1" -ProcessId $app.Id -Title $upd.Value -Out "$w\update-window.png" | Out-Null }
    }
    $r.marker = Test-Path "$copy\NEW-COPY.txt"
    Log "  folder: $((Get-ChildItem $copy -Name) -join ', ')"
    return $r
  } finally {
    Get-CimInstance Win32_Process -Filter "Name='misterdownloadmanager.exe'" | Where-Object { $_.CommandLine -like "*$copy*" } |
      ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue
    if ($slow) { Stop-Process -Id $slow.Id -Force -ErrorAction SilentlyContinue }
    if ($DataRoot -and (Test-Path -LiteralPath $data)) { Remove-Item -LiteralPath $data -Recurse -Force }
    Remove-Item Env:MDM_DATA_DIR, Env:MDM_OFFSCREEN, Env:MDM_UPDATE_FEED, Env:MDM_TEST_UPDATE_KEY, Env:MDM_TEST_UPDATE_HOLD -ErrorAction SilentlyContinue
    Start-Sleep 1
  }
}

# --- The scenarios: (release, hold, close, expected started / old ended / replaced).
$scenarios = [ordered]@{
  "good"           = @{ rel = "good";      hold = 4; close = "";         want = @{ started = $true;  oldEnded = $true;  marker = $true } }
  "bad-hash"       = @{ rel = "bad-hash";  hold = 0; close = "";         want = @{ started = $false; oldEnded = $false; marker = $false } }
  "other-key"      = @{ rel = "other-key"; hold = 0; close = "";         want = @{ started = $false; oldEnded = $false; marker = $false } }
  "close-download" = @{ rel = "slow";      hold = 0; close = "download"; want = @{ started = $false; oldEnded = $false; marker = $false } }
  "close-install"  = @{ rel = "good";      hold = 8; close = "install";  want = @{ started = $false; oldEnded = $false; marker = $true } }
  "killed"         = @{ rel = "many";      hold = 0; close = "kill";     want = @{ halfway = $true; program = $true; starts = $true; whole = $true } }
}
$failed = @()
foreach ($name in $scenarios.Keys) {
  if ($Only.Count -and $Only -notcontains $name) { continue }
  $s = $scenarios[$name]
  Log "=== $name"
  $got = Run $name $rel[$s.rel] $s.hold $s.close
  $bad = @($s.want.Keys | Where-Object { $got[$_] -ne $s.want[$_] })
  $line = ($got.Keys | Sort-Object | ForEach-Object { "$_=$($got[$_])" }) -join " "
  if ($bad.Count) { $failed += $name; Log "FAIL $name`: $line (expected $(($bad | ForEach-Object { "$_=$($s.want[$_])" }) -join ' '))" }
  else { Log "PASS $name`: $line" }
}
if ($Shots) {
  foreach ($lang in "en", "de", "ar") {
    foreach ($dark in $false, $true) {
      Log "=== shots $lang $(if ($dark) { 'dark' } else { 'light' })"
      Run "shots-$lang-$dark" $rel["good"] 300 "" $lang $dark $true | Out-Null
    }
  }
  Log "shots in $ShotDir"
}
if ($failed.Count) { Log "failed: $($failed -join ', ')"; exit 1 }
Log "all passed"
