# Only when the source is newer: every build gives different bytes, which would look like a change.
$exe = "$PSScriptRoot\LibraryReader.exe"; $cs = "$PSScriptRoot\LibraryReader.cs"
if ((Test-Path $exe) -and (Get-Item $exe).LastWriteTime -ge (Get-Item $cs).LastWriteTime) { $global:LASTEXITCODE = 0; return }
$framework = "C:/Windows/Microsoft.NET/Framework64/v4.0.30319"
& "$framework/csc.exe" /nologo /reference:System.Web.Extensions.dll /optimize+ /target:exe "/out:$exe" "/reference:$framework/WPF/UIAutomationClient.dll" "/reference:$framework/WPF/UIAutomationTypes.dll" "/reference:$framework/WPF/WindowsBase.dll" $cs
