# Genera dist\fastclips-<versión>-instalador.exe
# Necesita Inno Setup 6: winget install JRSoftware.InnoSetup
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue' # Con la barra, la descarga va mucho más lenta.
$root = Split-Path $PSScriptRoot
$ffmpegVersion = '9.0.2'
$ffmpegHash = '60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba'

$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Falta Inno Setup 6: winget install JRSoftware.InnoSetup' }

$name = "ffmpeg-$ffmpegVersion-essentials_build"
$ffmpeg = "$root\target\ffmpeg\$name"
if (-not (Test-Path "$ffmpeg\bin\ffprobe.exe")) {
    $zip = "$root\target\ffmpeg\$name.zip"
    New-Item -ItemType Directory -Force "$root\target\ffmpeg" | Out-Null
    if (-not (Test-Path $zip)) {
        [Net.ServicePointManager]::SecurityProtocol = 'Tls12'
        Invoke-WebRequest -UseBasicParsing "https://github.com/GyanD/codexffmpeg/releases/download/$ffmpegVersion/$name.zip" -OutFile $zip
    }
    if ((Get-FileHash $zip).Hash -ne $ffmpegHash) {
        Remove-Item $zip
        throw 'La descarga de FFmpeg no coincide con la esperada'
    }
    Expand-Archive $zip "$root\target\ffmpeg" -Force
}

$version = (Select-String "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cargo build --release --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'No compila (si fastclips está abierto desde target\release, ciérralo)' }
& $iscc /Qp "/DVersion=$version" "/DFFmpeg=$ffmpeg" "$root\installer\fastclips.iss"
if ($LASTEXITCODE) { throw 'Inno Setup ha fallado' }
Get-Item "$root\dist\fastclips-$version-instalador.exe" | ForEach-Object { '{0} ({1:N0} MB)' -f $_.FullName, ($_.Length / 1MB) }
