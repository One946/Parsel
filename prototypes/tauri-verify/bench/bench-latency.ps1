# Warm-model latency of whisper.cpp: starts whisper-server (model loaded once, as in the app),
# then POSTs the clip N times and times each request end to end.
# Usage: .\bench-latency.ps1 -Server <whisper-server.exe> -Model <ggml-*.bin> -Clip <wav> [-Runs 6] [-Lang auto]
param([Parameter(Mandatory)][string]$Server, [Parameter(Mandatory)][string]$Model,
      [Parameter(Mandatory)][string]$Clip, [int]$Runs = 6, [string]$Lang = 'auto', [int]$Port = 18080)

$log = Join-Path $env:TEMP "whisper-server-$Port.log"
$p = Start-Process -FilePath $Server -ArgumentList @('-m', $Model, '--port', $Port, '-l', $Lang, '-t', '8') `
     -RedirectStandardError $log -RedirectStandardOutput "$log.out" -PassThru -WindowStyle Hidden
$deadline = (Get-Date).AddMinutes(3)
while ((Get-Date) -lt $deadline) {
    try { Invoke-WebRequest "http://127.0.0.1:$Port/" -UseBasicParsing -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep -Milliseconds 500 }
}
$times = @()
for ($i = 0; $i -le $Runs; $i++) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $out = & curl.exe -s -F "file=@$Clip" -F "response_format=json" -F "language=$Lang" "http://127.0.0.1:$Port/inference"
    $ms = $sw.ElapsedMilliseconds
    if ($i -eq 0) { "warm-up: $ms ms" } else { $times += $ms; "run ${i}: $ms ms" }
    if ($i -eq $Runs) { "text: $out" }
}
$s = $times | Sort-Object
"SUMMARY runs={0} min={1} median={2} max={3} ms" -f $s.Count, $s[0], $s[[int][math]::Floor($s.Count / 2)], $s[-1]
"backend lines from server log:"
Get-Content $log, "$log.out" -ErrorAction SilentlyContinue | Select-String -Pattern 'ggml_vulkan|ggml_cuda|CUDA|Vulkan|device|using' | Select-Object -First 8 | ForEach-Object { "  $_" }
Stop-Process -Id $p.Id -Force
