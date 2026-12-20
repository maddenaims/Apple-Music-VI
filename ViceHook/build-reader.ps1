$framework="C:/Windows/Microsoft.NET/Framework64/v4.0.30319"
& "$framework/csc.exe" /nologo /reference:System.Web.Extensions.dll /optimize+ /target:exe /out:LibraryReader.exe "/reference:$framework/WPF/UIAutomationClient.dll" "/reference:$framework/WPF/UIAutomationTypes.dll" "/reference:$framework/WPF/WindowsBase.dll" LibraryReader.cs

