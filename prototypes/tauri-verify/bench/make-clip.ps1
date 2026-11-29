# Synthesises a ~15 s mixed Italian/English technical dictation as 16 kHz mono 16-bit WAV (Windows SAPI).
param([string]$Out = "$PSScriptRoot\clip-it-en-15s.wav")
Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
$s.SelectVoice('Microsoft Elsa Desktop')
$s.Rate = 2
$fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo 16000, ([System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen), ([System.Speech.AudioFormat.AudioChannel]::Mono)
$s.SetOutputToWaveFile($Out, $fmt)
$s.Speak('Allora, nel componente di login devo sistemare il refresh del token: quando la request torna con status quattrocentouno, faccio il retry una sola volta, poi mostro un toast di errore. Ricordami di aggiornare il README e di aprire una pull request su GitHub entro domani.')
$s.Dispose()
$len = (Get-Item $Out).Length
"{0}: {1:N1} s" -f $Out, (($len - 44) / 32000)
