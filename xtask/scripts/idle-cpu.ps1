[CmdletBinding()]
param(
  [string]$Exe = "",
  [switch]$Demo,
  [int]$Seconds = 30,
  [int]$SettleMs = 2000,
  [string]$Label = "idle",
  [double]$MaxPercent = 0,
  [int]$ReadyTimeoutMs = 120000,
  [string]$Backend = ""
)
# Idle CPU measurement for a FilmCraft desktop window.
# Launches the exe, waits for its window and for the process to become calm (the app is past
# start-up work such as GPU pipeline compilation), then samples process CPU and per-thread CPU
# for $Seconds while idle. Exits 1 when the idle CPU exceeds MaxPercent of one core.
$AppArgs = if ($Demo) { "--demo" } else { "" }
if (-not $Exe) {
  $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path (Split-Path $PSScriptRoot -Parent | Split-Path -Parent) "target" }
  $Exe = Join-Path $target "release\RavenAtolye.exe"
}
if (-not (Test-Path $Exe)) { Write-Error "exe not found: $Exe (build it with cargo build --release -p filmcraft; output RavenAtolye.exe)"; exit 2 }
if ($Backend) { $env:WGPU_BACKEND = $Backend }
$p = if ($AppArgs) { Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru } else { Start-Process -FilePath $Exe -PassThru }
if ($Backend) { Remove-Item Env:WGPU_BACKEND -ErrorAction SilentlyContinue }
$exitCode = 0
try {
  $swReady = [System.Diagnostics.Stopwatch]::StartNew()
  while ($swReady.ElapsedMilliseconds -lt $ReadyTimeoutMs) {
    Start-Sleep -Milliseconds 100
    $p.Refresh()
    if ($p.HasExited) { Write-Error "exited early"; exit 2 }
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
  }
  if ($p.MainWindowHandle -eq [IntPtr]::Zero) { Write-Output ("[{0}] FAIL: no window" -f $Label); exit 2 }
  $windowMs = $swReady.ElapsedMilliseconds
  $calm = $false
  $calmMs = $windowMs
  while ($swReady.ElapsedMilliseconds -lt $ReadyTimeoutMs) {
    $p.Refresh()
    if ($p.HasExited) { Write-Error "exited early"; exit 2 }
    $c0 = $p.TotalProcessorTime.TotalSeconds
    Start-Sleep -Milliseconds 500
    $p.Refresh()
    $c1 = $p.TotalProcessorTime.TotalSeconds
    if (($c1 - $c0) / 0.5 * 100.0 -lt 10.0) { $calm = $true; $calmMs = $swReady.ElapsedMilliseconds; break }
  }
  Write-Output ("[{0}] pid={1} window_ms~{2} calm={3} calm_ms~{4}" -f $Label, $p.Id, $windowMs, $calm, $calmMs)
  if (-not $calm) { Write-Output ("[{0}] FAIL: process stayed busy (no idle)" -f $Label); exit 1 }
  if ($SettleMs -gt 0) { Start-Sleep -Milliseconds $SettleMs }
  $p.Refresh()
  $cpu0 = $p.TotalProcessorTime.TotalSeconds
  $thr0 = @{}
  foreach ($t in $p.Threads) { try { $thr0[$t.Id] = $t.TotalProcessorTime.TotalSeconds } catch {} }
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  Start-Sleep -Seconds $Seconds
  $sw.Stop()
  $p.Refresh()
  $cpu1 = $p.TotalProcessorTime.TotalSeconds
  $wall = $sw.Elapsed.TotalSeconds
  $pct = ($cpu1 - $cpu0) / $wall * 100.0
  Write-Output ("[{0}] wall={1:F1}s cpu={2:F2}s idle={3:F1}% (of one core)" -f $Label, $wall, ($cpu1 - $cpu0), $pct)
  $rows = @()
  foreach ($t in $p.Threads) {
    try {
      $c1 = $t.TotalProcessorTime.TotalSeconds
      if ($thr0.ContainsKey($t.Id)) { $d = $c1 - $thr0[$t.Id] } else { $d = $c1 }
      if ($d -gt 0.05) { $rows += [pscustomobject]@{ Tid = $t.Id; CpuS = [math]::Round($d, 2); Pct = [math]::Round($d / $wall * 100, 1); State = $t.ThreadState } }
    } catch {}
  }
  if ($rows.Count -gt 0) { $rows | Sort-Object CpuS -Descending | Select-Object -First 8 | Format-Table -AutoSize | Out-String | Write-Output }
  Write-Output ("[{0}] WS={1:F1}MB Private={2:F1}MB Threads={3} Handles={4}" -f $Label, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.Threads.Count, $p.HandleCount)
  if ($MaxPercent -gt 0 -and $pct -gt $MaxPercent) {
    Write-Output ("[{0}] FAIL: idle {1:F1}% > limit {2:F1}%" -f $Label, $pct, $MaxPercent)
    $exitCode = 1
  }
} finally {
  if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
}
exit $exitCode
