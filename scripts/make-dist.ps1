# ビルド済みの exe と実行に必要なファイルを dist\RustOcr にまとめる。
# このフォルダごとコピーすれば、別の PC でも（ビルド環境なしで）動かせる。
#
# 使い方: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make-dist.ps1

$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path (Join-Path $Root 'dist') 'RustOcr'
$Exe = [IO.Path]::Combine($Root, 'target', 'release', 'rust-ocr.exe')

try {
    if (-not (Test-Path -LiteralPath $Exe)) {
        throw "target\release\rust-ocr.exe が見つかりません。先に cargo build --release を実行してください。"
    }

    if (Test-Path -LiteralPath $Dist) {
        # 動作中の exe があると上書きできないため、わかりやすく知らせる
        try {
            Remove-Item -LiteralPath $Dist -Recurse -Force
        }
        catch {
            throw "dist\RustOcr を上書きできません。RustOcr が起動中なら、画面右上の「終了」で止めてから再実行してください。"
        }
    }
    New-Item -ItemType Directory -Force -Path $Dist | Out-Null

    Copy-Item -LiteralPath $Exe -Destination $Dist
    foreach ($dir in @('web', 'models', 'runtime')) {
        Copy-Item -LiteralPath (Join-Path $Root $dir) -Destination $Dist -Recurse
    }
    Copy-Item -LiteralPath (Join-Path $Root 'README.md') -Destination $Dist

    # 配布先で使う起動用 bat（exe と同じフォルダで起動するだけ）
    $runBat = @(
        '@echo off',
        'cd /d "%~dp0"',
        'start "" "%~dp0rust-ocr.exe"'
    ) -join "`r`n"
    [IO.File]::WriteAllText((Join-Path $Dist 'RustOcr.bat'), $runBat + "`r`n", [Text.Encoding]::ASCII)

    $size = (Get-ChildItem -LiteralPath $Dist -Recurse -File | Measure-Object -Property Length -Sum).Sum
    Write-Host ("  - dist\RustOcr を作成しました（{0:N0} MB）" -f ($size / 1MB))
    exit 0
}
catch {
    Write-Host "配布フォルダの作成に失敗しました: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
