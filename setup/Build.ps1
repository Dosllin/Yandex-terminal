param([Parameter(Mandatory=$true)][string]$Portable, [Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$folder=(Resolve-Path -LiteralPath $Portable).Path
foreach ($file in 'ECHO.exe','runtime\python.exe','ECHO.ico','README.md','ECHO-updates.json','LICENSE','THIRD-PARTY.txt') {
 if (!(Test-Path -LiteralPath (Join-Path $folder $file) -PathType Leaf)){throw "Missing $file"}
}
$bundle=Join-Path $env:TEMP ('echo-setup-'+[Guid]::NewGuid().ToString('N')+'.zip')
$icon=Join-Path $folder 'ECHO.ico'
$source=Join-Path $PSScriptRoot 'Setup.cs'

$manifest=$bundle+'.lst'
$remover=Join-Path $folder 'Uninstall.exe'
$csc="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$core=Join-Path $PSScriptRoot 'Removal.cs'
$form=Join-Path $PSScriptRoot 'Uninstall.cs'
$lines=New-Object 'System.Collections.Generic.List[string]'
$lines.AddRange([IO.File]::ReadAllLines((Join-Path $PSScriptRoot 'legacy-files.txt')))
$sha=[Security.Cryptography.SHA256]::Create()
try{
 $zip = [IO.Compression.ZipFile]::Open($bundle,'Create')
 try {
   foreach ($file in [IO.Directory]::EnumerateFiles($folder,'*','AllDirectories')) {
     $relative = $file.Substring($folder.Length+1).Replace('\','/')
     if ($relative -notin 'ECHO.exe','ECHO.ico','README.md','ECHO-updates.json','LICENSE','THIRD-PARTY.txt' -and !$relative.StartsWith('runtime/')) {continue}
     $lines.Add([Convert]::ToBase64String($sha.ComputeHash([IO.File]::ReadAllBytes($file)))+' '+$relative)
     [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$file,$relative,'Optimal')
   }
   [IO.File]::WriteAllLines($manifest,$lines,[Text.UTF8Encoding]::new($false))
   & $csc /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 /define:REMOVER /r:System.Web.Extensions.dll "/win32icon:$icon" "/resource:$manifest,files.lst" "/out:$remover" $core $form
   if($LASTEXITCODE){throw 'Uninstaller build failed'}
   [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$remover,'Uninstall.exe','Optimal')
   $lines.Add([Convert]::ToBase64String($sha.ComputeHash([IO.File]::ReadAllBytes($remover)))+' Uninstall.exe')
   [IO.File]::WriteAllLines($manifest,$lines,[Text.UTF8Encoding]::new($false))
 } finally { $zip.Dispose() }
 & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 /r:System.IO.Compression.dll /r:System.Web.Extensions.dll "/win32icon:$icon" "/resource:$bundle,payload.zip" "/resource:$manifest,files.lst" "/out:$Output" $core $form $source (Join-Path $PSScriptRoot "Wizard.cs")
 if($LASTEXITCODE){throw 'Installer build failed'}
}finally{
 $sha.Dispose()
 if(Test-Path -LiteralPath $manifest){Remove-Item -LiteralPath $manifest}
 if(Test-Path -LiteralPath $bundle){Remove-Item -LiteralPath $bundle}}
