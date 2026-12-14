# PowerShell 7. Build both distributions from the same clean staging directory.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location -LiteralPath $root
try {
    $version = (Get-Content tauri.conf.json -Raw | ConvertFrom-Json).version
    if ($version -notmatch '^\d+\.\d+\.\d+$' -or
        !(Select-String -Path Cargo.toml -SimpleMatch "version = `"$version`"" -Quiet)) { throw "Version mismatch" }
    $name = "Clipplayer-$version-Windows-x64"
    $stage = "$root\.tools\stage-$([guid]::NewGuid())"
    $out = "$stage\Clipplayer"
    New-Item -ItemType Directory -Path $stage,"$root\dist\$version" -Force | Out-Null
    $dist = "$root\dist\$version"
    function Get-PackageTool($Url,$File,$Hash) {
        if (!(Test-Path -LiteralPath $File) -or (Get-FileHash -LiteralPath $File).Hash -ne $Hash) {
            curl.exe -fsSL --retry 3 -o $File $Url
            if ($LASTEXITCODE -ne 0) { throw "Download failed for $File" }
        }
        if ((Get-FileHash -LiteralPath $File).Hash -ne $Hash) { throw "SHA-256 mismatch for $File" }
    }
    Get-PackageTool 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' '.tools\nsis.zip' 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8'
    Get-PackageTool 'https://github.com/GyanD/codexffmpeg/releases/download/7.1/ffmpeg-7.1-essentials_build.7z' '.tools\ffmpeg-7.1.7z' '4d903da24c1c07ee72e08a38689327ab0593da9d8802beae2fc50868c0c04cfe'
    Expand-Archive .tools\nsis.zip "$stage\nsis"
    tar.exe -xf .tools\ffmpeg-7.1.7z -C $stage ffmpeg-7.1-essentials_build/bin/ffmpeg.exe
    if ($LASTEXITCODE -ne 0) { throw 'Cannot extract FFmpeg' }
    & "$PSScriptRoot\build.ps1" -WithSpeech -FFmpeg "$stage\ffmpeg-7.1-essentials_build\bin\ffmpeg.exe" -OutputDir $out

    # Remove only shipped files during uninstall, preserving unrelated files.
    $manifest = foreach ($file in (Get-ChildItem -LiteralPath $out -File -Recurse)) {
        $relative = [IO.Path]::GetRelativePath($out,$file.FullName)
        'Delete "$INSTDIR\' + $relative + '"'
    }
    $manifest += Get-ChildItem -LiteralPath $out -Directory -Recurse | Sort-Object FullName -Descending | ForEach-Object {
        'RMDir "$INSTDIR\' + [IO.Path]::GetRelativePath($out,$_.FullName) + '"'
    }
    Set-Content "$stage\uninstall.nsh" $manifest -Encoding utf8BOM
    $installer = "$dist\$name-Setup.exe"
    $portable = "$dist\$name-Portable.zip"
    & "$stage\nsis\nsis-3.13\Bin\makensis.exe" /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DSTAGE=$stage" "/DOUTPUT=$installer" "$PSScriptRoot\installer.nsi"
    if ($LASTEXITCODE -ne 0) { throw 'Installer compilation failed' }
    Compress-Archive -LiteralPath $out -DestinationPath $portable -CompressionLevel Optimal -Force
    Get-FileHash -LiteralPath $installer,$portable | ForEach-Object {
        $_.Hash.ToLowerInvariant() + '  ' + [IO.Path]::GetFileName($_.Path)
    } | Set-Content -LiteralPath "$dist\SHA256SUMS.txt" -Encoding ascii
    Get-Content "$dist\SHA256SUMS.txt"
    Write-Output "Staging folder: $stage"
} finally {
    Pop-Location
}
