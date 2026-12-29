[CmdletBinding()]
param([switch] $Offline)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
    if (Test-Path -LiteralPath '.tools\cargo\bin\cargo.exe') {
        $env:CARGO_HOME = Join-Path $root '.tools\cargo'
        $env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
        $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
    }
    $flags = @('--locked')
    if ($Offline) { $flags += '--offline' }
    $manifest = Get-Content -LiteralPath Cargo.toml -Raw
    $version = [regex]::Match($manifest, '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"').Groups[1].Value
    if (-not $version) { throw 'Missing package version in Cargo.toml' }
    $dist = Join-Path $root 'dist'
    $name = "LumaView-$version-windows-x64"
    $source = "LumaView-$version-source"
    $pkg = Join-Path $dist $name
    $runtime = Join-Path $root 'runtime'
    $dll = Join-Path $runtime 'libmpv-2.dll'
    $dllHash = '0CDEA144D82472C0FA7B74E6184D30CBEA123D2BCAD9F4F8DEC9BDED4FCCB62A'
    $archiveHash = '9F7CB0C52E4E1297AA5AB2E33FE59273B81646A8D93B9361042D8D4C875D3AF5'
    if (-not (Test-Path -LiteralPath $dll)) {
        New-Item -ItemType Directory -Path $runtime -Force | Out-Null
        $sibling = Join-Path (Split-Path -Parent $root) "$name\libmpv-2.dll"
        $archive = Join-Path $runtime 'libmpv-dev.7z'
        if (Test-Path -LiteralPath $sibling) {
            Copy-Item -LiteralPath $sibling -Destination $dll
        } else {
            if (-not (Test-Path -LiteralPath $archive)) {
                if ($Offline) { throw 'Offline build needs runtime\libmpv-2.dll from the portable package.' }
                $url = 'https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z'
                curl.exe --fail --location --retry 3 --output "$archive.part" $url
                if ($LASTEXITCODE -ne 0) { throw 'Could not download libmpv. Copy the DLL from the portable package.' }
                if ((Get-FileHash -LiteralPath "$archive.part").Hash -ne $archiveHash) { throw 'libmpv archive checksum mismatch' }
                Move-Item -LiteralPath "$archive.part" -Destination $archive
            }
            if ((Get-FileHash -LiteralPath $archive).Hash -ne $archiveHash) { throw 'libmpv archive checksum mismatch' }
            tar.exe -xf $archive -C $runtime libmpv-2.dll
            if ($LASTEXITCODE -ne 0) { throw 'Could not extract libmpv-2.dll' }
        }
    }
    if ((Get-FileHash -LiteralPath $dll).Hash -ne $dllHash) { throw 'Unexpected libmpv-2.dll (SHA-256 mismatch)' }

    cargo test @flags
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    cargo build --release @flags
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $exe = Get-Item -LiteralPath (Join-Path $target 'release\lumaview.exe')
    if ($exe.VersionInfo.FileVersion -ne $version) { throw 'Update assets/app.rc to match Cargo.toml.' }
    New-Item -ItemType Directory -Path $pkg -Force | Out-Null
    Copy-Item -LiteralPath $exe.FullName -Destination (Join-Path $pkg 'LumaView.exe') -Force
    Copy-Item -LiteralPath $dll -Destination $pkg -Force
    $docs = @('README.md','NOTICE-PORTABLE.txt','THIRD-PARTY-NOTICES.txt','RUST-LICENSES.txt','LICENSE')
    Copy-Item -LiteralPath $docs -Destination $pkg -Force

    # Use explicit inputs so an older distribution, traces or user files
    # in the output directory can never become part of the next archive.
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    function Write-LumaArchive([string]$Prefix, [string]$Base, [string[]]$Files) {
        $dest = Join-Path $dist "$Prefix.zip"
        $temp = Join-Path $dist ("{0}-{1}.zip" -f $Prefix,[guid]::NewGuid().ToString('N'))
        $zip = [System.IO.Compression.ZipFile]::Open($temp, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($rel in $Files) {
                $entry = "$Prefix/" + $rel.Replace('\','/')
                $null = [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $zip, (Join-Path $Base $rel), $entry, [System.IO.Compression.CompressionLevel]::Optimal)
            }
        } finally {
            $zip.Dispose()
        }
        Move-Item -LiteralPath $temp -Destination $dest -Force
        Write-Host "Created $dest"
    }
    $code = @('build.rs','Cargo.lock','Cargo.toml','.gitignore') + $docs
    foreach ($dir in @('src','assets','scripts')) {
        $code += Get-ChildItem -LiteralPath $dir -File | Where-Object {
            $_.Extension -in @('.rs','.rc','.manifest','.cur','.ico','.jpg','.png','.cjs','.py','.ps1')
        } | ForEach-Object { "$dir/$($_.Name)" }
    }
    if (Test-Path -LiteralPath 'docs/screenshots') {
        $code += Get-ChildItem -LiteralPath 'docs/screenshots' -File -Filter '*.png' | ForEach-Object { "docs/screenshots/$($_.Name)" }
    }
    Write-LumaArchive $source $root $code
    Write-LumaArchive $name $pkg (@('LumaView.exe','libmpv-2.dll') + $docs)
    Get-FileHash -LiteralPath @("$dist\$name.zip", "$dist\$source.zip") |
        ForEach-Object { "$($_.Hash)  $(Split-Path -Leaf $_.Path)" } |
        Set-Content -LiteralPath "$dist\LumaView-$version-SHA256.txt" -Encoding ascii
} finally {
    Pop-Location
}
