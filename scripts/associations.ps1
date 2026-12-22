# Current-user file type registration. Windows' protected user choices are
# never written, deleted, read for hashes or reset by this script.
[CmdletBinding()]
param(
    [ValidateSet('Inspect','Register','Apply','RestoreFallbacks')][string]$Mode='Inspect',
    [string]$Folder=(Join-Path $env:LOCALAPPDATA 'Programs\LumaView'),
    [string]$Backup='',
    [ValidateSet('Image','Video','Music','Text','Code')][string[]]$Groups=@('Image','Video','Music','Text','Code')
)
$ErrorActionPreference='Stop'
$exe=Join-Path $Folder 'LumaView.exe'
if (-not $Backup) { $Backup=Join-Path $Folder 'previous-associations.json' }
$types=[ordered]@{
    Image='jpg jpeg jpe jfif jfi png bmp dib webp tif tiff avif heic heif hif jxl jp2 j2k jpf jpx svg ico gif apng tga exr hdr dds qoi ppm pgm pbm pam pnm pcx xbm xpm wbmp jxr wdp dng cr2 cr3 nef arw orf raf rw2 pef srw'
    Video='mp4 mkv webm mov avi wmv flv m4v mts m2ts m2t mpg mpeg mpe mpv mpegts m2v m1v mxf ogv ogm 3gp 3g2 3gpp rm rmvb asf vob divx f4v hevc h264 264 h265 265 av1 ivf dav dv y4m m4s m2p vro wtv amv bik nut mod tod'
    Music='mp3 wav flac m4a aac ogg oga opus wma ape aif aiff aifc alac amr ac3 eac3 dts mka m4b mp2 mpc wavpack wv tak tta caf au snd dff dsf weba'
    Text='txt md markdown mdown mkd text log rst plist ini cfg conf'
    Code='c h cpp hpp cc hh cxx hxx inl cs csx java kt kts swift go rs dart scala vb fs lua py pyw pyi rb php js mjs cjs jsx ts cts tsx vue svelte html htm xhtml css scss sass less json jsonl jsonc json5 xml xaml yaml yml toml sql sh bash zsh ps1 r gradle glsl hlsl wgsl shader cmake'
}
$groupName=@{Image='图片';Video='视频';Music='音乐';Text='文本文档';Code='源代码'}
$names=[ordered]@{}
foreach ($group in $Groups) {
    foreach ($ext in $types[$group].Split(' ')) {
        $names.Add(".$ext",$group)
    }
}
if (-not ('Luma.ShellAssociations' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
namespace Luma {
    public static class ShellAssociations {
        [DllImport("shlwapi.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern int AssocQueryStringW(uint flags, uint str, string assoc, string extra, StringBuilder output, ref uint size);
        [DllImport("shell32.dll")]
        static extern void SHChangeNotify(int id, uint flags, IntPtr a, IntPtr b);
        public static string Query(string ext, uint kind) {
            uint n=32768;
            var buffer=new StringBuilder((int)n);
            int hr=AssocQueryStringW(0,kind,ext,null,buffer,ref n);
            return hr==0 ? buffer.ToString() : null;
        }
        public static void Refresh() {
            SHChangeNotify(0x08000000,0,IntPtr.Zero,IntPtr.Zero);
        }
    }
}
"@
}
$cu=[Microsoft.Win32.Registry]::CurrentUser
$classes='Software\Classes'
$caps='Software\LumaView\Capabilities'
function Get-LumaHandler([string]$Extension) {
    $key=$cu.OpenSubKey("$classes\$Extension")
    $oldValue=$null
    if ($key) {
        try { $oldValue=$key.GetValue('',$null) } finally { $key.Dispose() }
    }
    $prog=[Luma.ShellAssociations]::Query($Extension,20)
    $program=[Luma.ShellAssociations]::Query($Extension,2)
    [pscustomobject]@{
        Extension=$Extension
        Category=$names[$Extension]
        CurrentUserFallback=$oldValue
        ProgId=$prog
        Executable=$program
        Matches=($program -and ($program.Trim('"') -ieq $exe))
    }
}
function Set-LumaRegistryString([string]$Path,[string]$KeyName,[string]$Data){
    $key=$cu.CreateSubKey($Path)
    try {$key.SetValue($KeyName,$Data,[Microsoft.Win32.RegistryValueKind]::String)}
    finally {$key.Dispose()}
}
if ($Mode -eq 'Inspect') {
    foreach ($ext in $names.Keys){Get-LumaHandler $ext}
    return
}
if ($Mode -eq 'RestoreFallbacks') {
    $old=Get-Content -LiteralPath $Backup -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach ($entry in $old) {
        $ext=$entry.Extension
        if (-not $names.Contains($ext)) {continue}
        $key=$cu.OpenSubKey("$classes\$ext",$true)
        if ($key) {
            try {
                if ($key.GetValue('') -eq "LumaView$ext") {
                    if ($null -eq $entry.CurrentUserFallback) {$key.DeleteValue('',$false)}
                    else {$key.SetValue('',[string]$entry.CurrentUserFallback,[Microsoft.Win32.RegistryValueKind]::String)}
                }
            }finally{$key.Dispose()}
        }
    }
    [Luma.ShellAssociations]::Refresh()
    return
}
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing $exe" }
if (-not (Test-Path -LiteralPath (Join-Path $Folder 'libmpv-2.dll') -PathType Leaf)) {throw "Missing libmpv-2.dll" }
if (-not (Test-Path -LiteralPath $Backup)) {
    $initial=foreach ($ext in $names.Keys){ Get-LumaHandler $ext }
    $initial | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $Backup -Encoding UTF8
}
$command='"'+$exe+'" "%1"'
$icon='"'+$exe+'",0'
$friendly='映格 LumaView'
Set-LumaRegistryString $caps 'ApplicationName' $friendly
Set-LumaRegistryString $caps 'ApplicationDescription' '查看图片，播放视频和音乐，阅读、编辑代码、文本和 Markdown 文档。'
Set-LumaRegistryString $caps 'ApplicationIcon' $icon
Set-LumaRegistryString 'Software\RegisteredApplications' 'LumaView' $caps
$app="$classes\Applications\LumaView.exe"
Set-LumaRegistryString $app 'FriendlyAppName' $friendly
Set-LumaRegistryString "$app\shell\open\command" '' $command
Set-LumaRegistryString "$app\DefaultIcon" '' $icon
foreach ($ext in $names.Keys) {
    $id="LumaView$ext"
    $group=$names[$ext]
    $desc=($ext.Substring(1).ToUpperInvariant()+' '+$groupName[$group])
    Set-LumaRegistryString "$caps\FileAssociations" $ext $id
    Set-LumaRegistryString "$classes\$id" '' $desc
    Set-LumaRegistryString "$classes\$id" 'FriendlyTypeName' $desc
    Set-LumaRegistryString "$classes\$id\Application" 'ApplicationName' $friendly
    Set-LumaRegistryString "$classes\$id\Application" 'ApplicationIcon' $icon
    $extIcon=if ($ext -eq '.ico') {'"%1"'} else {$icon}
    Set-LumaRegistryString "$classes\$id\DefaultIcon" '' $extIcon
    Set-LumaRegistryString "$classes\$id\shell\open\command" '' $command
    Set-LumaRegistryString "$app\SupportedTypes" $ext ''
    $openWith=$cu.CreateSubKey("$classes\$ext\OpenWithProgids")
    try {$openWith.SetValue($id,[byte[]]@(),[Microsoft.Win32.RegistryValueKind]::None)}
    finally {$openWith.Dispose()}
    if ($Mode -eq 'Apply') {
        Set-LumaRegistryString "$classes\$ext" '' $id
    }
}
[Luma.ShellAssociations]::Refresh()
Write-Output ("Registered {0} extensions for {1}" -f $names.Count,$exe)
