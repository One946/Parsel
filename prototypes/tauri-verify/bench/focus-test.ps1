# Focus test: a scratch target window (WinForms TextBox in its own process, standing in for the
# app the user is typing into) receives typed text while the prototype shows/hides the Indicatore
# N times. Checks (a) the prototype's own fg_before/fg_after log, (b) the foreground window on
# every typing tick, (c) that every character typed landed in the target.
# Usage: .\focus-test.ps1 -Exe <tauri-verify.exe> [-Cycles 20]
param([Parameter(Mandatory)][string]$Exe, [int]$Cycles = 20)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Title(IntPtr h){ var s=new StringBuilder(256); GetWindowText(h,s,256); return s.ToString(); }
}
'@
$wd = Split-Path $Exe
$dump = Join-Path $env:TEMP 'tauri-verify-target.txt'
Remove-Item (Join-Path $wd 'tauri-verify.log'), $dump -ErrorAction SilentlyContinue

$targetScript = @"
Add-Type -AssemblyName System.Windows.Forms
`$f = New-Object Windows.Forms.Form; `$f.Text = 'focus-target'; `$f.Width = 600; `$f.Height = 300; `$f.TopMost = `$false
`$t = New-Object Windows.Forms.TextBox; `$t.Multiline = `$true; `$t.Dock = 'Fill'; `$f.Controls.Add(`$t)
`$tm = New-Object Windows.Forms.Timer; `$tm.Interval = 200; `$tm.add_Tick({ [IO.File]::WriteAllText('$dump', `$t.Text) }); `$tm.Start()
`$f.add_Shown({ `$f.Activate(); `$t.Focus() })
[Windows.Forms.Application]::Run(`$f)
"@
$target = Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', $targetScript -PassThru
$tHwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 50 -and $tHwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $target.Refresh(); $tHwnd = $target.MainWindowHandle }
[void][W]::SetForegroundWindow($tHwnd); Start-Sleep -Milliseconds 500
"target: {0:x} '{1}'  foreground now: '{2}'" -f [int64]$tHwnd, [W]::Title($tHwnd), [W]::Title([W]::GetForegroundWindow())

if ([W]::GetForegroundWindow() -ne $tHwnd) { Stop-Process -Id $target.Id -Force; throw "target is not foreground; aborting before launching anything" }

$app = Start-Process -FilePath $Exe -ArgumentList '--cycle', $Cycles -WorkingDirectory $wd -PassThru
Start-Sleep -Milliseconds 3000             # cycles start ~3 s after setup; no typing yet
$fg0 = [W]::GetForegroundWindow()
if ($fg0 -ne $tHwnd) { "launch: foreground moved to {0:x} '{1}'" -f [int64]$fg0, [W]::Title($fg0) }

# SAFETY: keys are sent only while the scratch target is the foreground window. The first time it
# is not, typing stops for good, so no keystroke can reach any other window.
$typed = ''; $ticks = 0; $lost = 0; $aborted = $false
$deadline = (Get-Date).AddSeconds($Cycles * 1.1 + 3)
while ((Get-Date) -lt $deadline -and -not $app.HasExited) {
    $fg = [W]::GetForegroundWindow()
    if ($fg -ne $tHwnd) {
        $lost++; $aborted = $true
        "tick ${ticks}: foreground is {0:x} '{1}', typing stopped" -f [int64]$fg, [W]::Title($fg)
        break
    }
    $ch = [string]($ticks % 10)
    [System.Windows.Forms.SendKeys]::SendWait($ch); $typed += $ch
    $ticks++
    Start-Sleep -Milliseconds 100
}
if ($aborted) { $app.WaitForExit(($Cycles * 1100) + 5000) | Out-Null }
$app.WaitForExit(10000) | Out-Null
Start-Sleep -Milliseconds 600
$text = (Get-Content $dump -Raw) -replace '\s', ''
Stop-Process -Id $target.Id -Force

$log = Get-Content (Join-Path $wd 'tauri-verify.log')
"`n--- prototype log ---"; $log
$pass = ($log | Select-String -SimpleMatch '-> PASS').Count; $fail = ($log | Select-String -SimpleMatch '-> FAIL').Count
"`nSUMMARY show/hide checks: PASS=$pass FAIL=$fail | typing ticks=$ticks foreground-lost ticks=$lost | typed=$($typed.Length) chars, in target=$($text.Length) chars, match=$($text -eq $typed)"
