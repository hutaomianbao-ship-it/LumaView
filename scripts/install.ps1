[CmdletBinding()]
param([string]$Folder=(Join-Path $env:LOCALAPPDATA 'Programs\LumaView'),[switch]$SetDefaults)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$manifest=Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
$version=[regex]::Match($manifest,'(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"').Groups[1].Value
if (-not $version) { throw 'Missing Cargo version.' }
$package=Join-Path $root "dist\LumaView-$version-windows-x64"
$files=@('LumaView.exe','libmpv-2.dll','README.md','NOTICE-PORTABLE.txt','THIRD-PARTY-NOTICES.txt','RUST-LICENSES.txt','LICENSE')
$items=foreach($name in $files) {Get-Item -LiteralPath (Join-Path $package $name) -ErrorAction Stop}
if ($items[0].VersionInfo.FileVersion -ne $version) {throw 'Incorrect release version.'}
if ((Get-FileHash -LiteralPath $items[1].FullName).Hash -ne '0CDEA144D82472C0FA7B74E6184D30CBEA123D2BCAD9F4F8DEC9BDED4FCCB62A') {
    throw 'Incorrect libmpv build.'
}
if (Test-Path -LiteralPath $Folder) {
    $dir=Get-Item -LiteralPath $Folder
    if (-not $dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Invalid destination.'}
    $existing=Join-Path $Folder 'LumaView.exe'
    if ((Get-ChildItem -LiteralPath $Folder -Force) -and
        (-not (Test-Path -LiteralPath $existing) -or ((Get-Item -LiteralPath $existing).VersionInfo.ProductName -notlike '*LumaView*'))) {
        throw 'The destination contains unrelated files. No changes made.'
    }
} else {
    $dir=New-Item -ItemType Directory -Path $Folder -Force
}
foreach ($item in $items) {
    $dst=Join-Path $dir.FullName $item.Name
    $expected=(Get-FileHash -LiteralPath $item.FullName).Hash
    if ((Test-Path -LiteralPath $dst) -and (Get-FileHash -LiteralPath $dst).Hash -eq $expected) {continue}
    Copy-Item -LiteralPath $item.FullName -Destination $dst -Force
    if ((Get-FileHash -LiteralPath $dst).Hash -ne $expected){throw "Copy verification failed: $dst"}
}
$action=if ($SetDefaults) {'Apply'} else {'Register'}
& (Join-Path $PSScriptRoot 'associations.ps1') -Mode $action -Folder $dir.FullName
Write-Output ("Installed LumaView {0} in {1}" -f $version,$dir.FullName)
