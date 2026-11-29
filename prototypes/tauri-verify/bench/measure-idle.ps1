# Idle footprint of the prototype: tray + hidden Indicatore, including WebView2 child processes.
# Usage: .\measure-idle.ps1 -Exe <path to tauri-verify.exe> [-Warmup 30] [-Duration 120]
param([Parameter(Mandatory)][string]$Exe, [int]$Warmup = 30, [int]$Duration = 120, [int]$Every = 5)

function Get-Tree([int]$RootId) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = [System.Collections.Generic.HashSet[int]]::new(); [void]$ids.Add($RootId)
    do { $added = $false
        foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)) { $added = $true } }
    } while ($added)
    $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
}

$wd = Split-Path $Exe
$proc = Start-Process -FilePath $Exe -WorkingDirectory $wd -PassThru
Write-Host "started pid $($proc.Id); warmup $Warmup s"
Start-Sleep -Seconds $Warmup

$cores = [Environment]::ProcessorCount
# CPU is tracked per PID: WebView2 may replace child processes during the run, so a tree-wide
# before/after sum is wrong. A PID first seen mid-run counts from 0; a PID that exits keeps its
# last observed value.
$base = @{}; $last = @{}
foreach ($p in (Get-Tree $proc.Id)) { $base[$p.Id] = $p.TotalProcessorTime.TotalSeconds; $last[$p.Id] = $base[$p.Id] }
$sw = [Diagnostics.Stopwatch]::StartNew()
$samples = @()
while ($sw.Elapsed.TotalSeconds -lt $Duration) {
    Start-Sleep -Seconds $Every
    $tree = Get-Tree $proc.Id
    foreach ($p in $tree) { if (-not $base.ContainsKey($p.Id)) { $base[$p.Id] = 0.0 }; $last[$p.Id] = $p.TotalProcessorTime.TotalSeconds }
    $samples += [pscustomobject]@{
        t        = [int]$sw.Elapsed.TotalSeconds
        procs    = $tree.Count
        ws_mb    = [math]::Round((($tree | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 1)
        priv_mb  = [math]::Round((($tree | Measure-Object PrivateMemorySize64 -Sum).Sum) / 1MB, 1)
    }
}
$tree = Get-Tree $proc.Id
foreach ($p in $tree) { if (-not $base.ContainsKey($p.Id)) { $base[$p.Id] = 0.0 }; $last[$p.Id] = $p.TotalProcessorTime.TotalSeconds }
$elapsed = $sw.Elapsed.TotalSeconds
$cpu0 = 0.0; $cpu1 = 0.0
foreach ($k in $base.Keys) { $cpu0 += $base[$k]; $cpu1 += $last[$k] }
"PIDs seen during run: $($base.Count) (at end: $($tree.Count))"

"`nPer-process at end:"
$tree | Sort-Object WorkingSet64 -Descending | Format-Table Id, Name,
    @{n='WS MB'; e={[math]::Round($_.WorkingSet64/1MB,1)}},
    @{n='Private MB'; e={[math]::Round($_.PrivateMemorySize64/1MB,1)}},
    @{n='CPU s'; e={[math]::Round($_.TotalProcessorTime.TotalSeconds,2)}} -AutoSize | Out-String

"Samples:"; $samples | Format-Table -AutoSize | Out-String
$cpuPct = 100 * ($cpu1 - $cpu0) / $elapsed / $cores
"SUMMARY procs={0} ws_mb_avg={1} priv_mb_avg={2} cpu_s={3:N3} over {4:N0}s  cpu_pct_of_machine={5:N3}% ({6} logical cores)  cpu_pct_of_one_core={7:N3}%" -f `
    $tree.Count, [math]::Round(($samples | Measure-Object ws_mb -Average).Average,1),
    [math]::Round(($samples | Measure-Object priv_mb -Average).Average,1), ($cpu1 - $cpu0), $elapsed, $cpuPct, $cores, ($cpuPct * $cores)

Stop-Process -Id $proc.Id -Force
$tree | Where-Object { -not $_.HasExited } | Stop-Process -Force -ErrorAction SilentlyContinue
