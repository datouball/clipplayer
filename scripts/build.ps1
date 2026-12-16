# Run with PowerShell 7 from a Windows x64 development machine.
param([switch]$WithSpeech, [string]$FFmpeg = "ffmpeg.exe", [string]$OutputDir)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Push-Location -LiteralPath $root
try {
    if (Test-Path -LiteralPath ".tools\cargo\bin\cargo.exe") {
        $env:RUSTUP_HOME = "$root\.tools\rustup"
        $env:CARGO_HOME = "$root\.tools\cargo"
        $env:Path = "$env:CARGO_HOME\bin;$env:Path"
    }
    $ff = (Get-Command $FFmpeg -CommandType Application | Select-Object -First 1).Source
    $out = $OutputDir ? $OutputDir : "$root\dist\Clipplayer"
    foreach ($dir in @(".tools\mpv","$out\notices")) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    function Get-VerifiedDependency([string]$Url, [string]$File, [string]$Sha256) {
        if (!(Test-Path -LiteralPath $File) -or (Get-FileHash -LiteralPath $File).Hash -ne $Sha256) {
            curl.exe --fail --location --retry 3 --output $File $Url
            if ($LASTEXITCODE -ne 0) { throw "Download failed for $File" }
        }
        if ((Get-FileHash -LiteralPath $File).Hash -ne $Sha256) { throw "Invalid SHA-256 for $File" }
    }
    Get-VerifiedDependency 'https://github.com/zhongfly/mpv-winbuild/releases/download/2026-12-13-55de5f1627/mpv-dev-lgpl-x86_64-20261213-git-55de5f1627.7z' '.tools\mpv.7z' '75e04f585df219aba663f00121834955e4e838eb9a419f60af2ed27e1865c6d9'
    tar.exe -xf .tools\mpv.7z -C .tools\mpv
    if ($LASTEXITCODE -ne 0) { throw "Cannot extract libmpv" }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed" }
    Copy-Item -LiteralPath 'target\release\clipplayer.exe','.tools\mpv\libmpv-2.dll','sample\Dusk.mkv','README.md','README.en.md','DESIGN.md' -Destination $out -Force
    Copy-Item -LiteralPath 'docs' -Destination $out -Recurse -Force
    New-Item -ItemType Directory -Path "$out\sample" -Force | Out-Null
    Copy-Item -LiteralPath 'sample\Dusk.zh.srt' -Destination "$out\sample" -Force
    Copy-Item -LiteralPath $ff -Destination "$out\ffmpeg.exe" -Force
    Copy-Item -LiteralPath 'ui\LUCIDE-LICENSE.txt' -Destination "$out\notices" -Force
    Copy-Item -Path 'notices\*' -Destination "$out\notices" -Force
    if ($WithSpeech) {
        Get-VerifiedDependency 'https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-x64.zip' '.tools\whisper.zip' '49dcc16de826f20bd53d44f947a1ae49dfa81f86cad67a64d80820cb192d674a'
        Get-VerifiedDependency 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin' '.tools\ggml-base.en-q5_1.bin' '4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f'
        Expand-Archive -LiteralPath '.tools\whisper.zip' -DestinationPath '.tools\whisper' -Force
        New-Item -ItemType Directory -Path "$out\speech" -Force | Out-Null
        Copy-Item -Path '.tools\whisper\Release\ggml*.dll','.tools\whisper\Release\whisper.dll','.tools\whisper\Release\whisper-cli.exe','.tools\ggml-base.en-q5_1.bin' -Destination "$out\speech" -Force
    }
    Write-Output "$out\clipplayer.exe"
} finally {
    Pop-Location
}
