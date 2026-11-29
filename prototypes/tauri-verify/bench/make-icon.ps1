# Generates src-tauri/icons/icon.png and icon.ico (PNG-in-ICO) for the prototype.
param([string]$Out = "$PSScriptRoot\..\src-tauri\icons")
Add-Type -AssemblyName System.Drawing
$Out = (Resolve-Path $Out).Path
$b = New-Object System.Drawing.Bitmap 256, 256
$g = [System.Drawing.Graphics]::FromImage($b)
$g.SmoothingMode = 'AntiAlias'
$g.Clear([System.Drawing.Color]::Transparent)
$g.FillEllipse([System.Drawing.Brushes]::OrangeRed, 16, 16, 224, 224)
$g.Dispose()
$pngPath = Join-Path $Out 'icon.png'
$b.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)
$png = [IO.File]::ReadAllBytes($pngPath)
$ms = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $ms
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]1)
$w.Write([byte]0); $w.Write([byte]0); $w.Write([byte]0); $w.Write([byte]0)
$w.Write([UInt16]1); $w.Write([UInt16]32); $w.Write([UInt32]$png.Length); $w.Write([UInt32]22)
$w.Write($png); $w.Flush()
[IO.File]::WriteAllBytes((Join-Path $Out 'icon.ico'), $ms.ToArray())
