# RustOcr の実行に必要なファイル（OCR モデル・ONNX Runtime・PDFium）を取得する。
#
# すべて PyPI で公開されている wheel（zip 形式）から必要なファイルだけを取り出す。
#   - rapidocr        : PP-OCR の ONNX モデル（Apache-2.0）
#   - rapid-orientation : ページの向き（0/90/180/270°）の推定モデル（Apache-2.0）
#   - onnxruntime     : onnxruntime.dll（MIT）
#   - onnxruntime-directml : GPU（DirectML）版の onnxruntime.dll と DirectML.dll（MIT / Microsoft DirectML ライセンス）
#                       CPU 版とは別の runtime\directml に置き、GPU を使うときだけ読み込む
#   - pypdfium2       : pdfium.dll（BSD-3 / Apache-2.0）
# ダウンロードした wheel は PyPI が公開する SHA256 と照合してから使う。
# 2 回目以降は、そろっているファイルはそのまま使う（-Force で取り直す）。
#
# 使い方: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\fetch-deps.ps1 [-Force]
# Windows PowerShell 5.1 以降で動作する。

[CmdletBinding()]
param(
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # 進捗表示があると Invoke-WebRequest が極端に遅くなるため
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression.FileSystem

$Root = Split-Path -Parent $PSScriptRoot
$CacheDir = Join-Path $Root '.cache'
$ModelsDir = Join-Path $Root 'models'
$RuntimeDir = Join-Path $Root 'runtime'
$DirectMLDir = Join-Path $RuntimeDir 'directml'

# 取得する wheel と、その中から取り出すファイル（zip 内のパス => 保存先）
$Packages = @(
    @{
        Name    = 'rapidocr'
        Version = '3.10.1'
        Match   = 'py3-none-any.whl'
        Files   = [ordered]@{
            'rapidocr/models/PP-OCRv6_det_small.onnx'              = (Join-Path $ModelsDir 'PP-OCRv6_det_small.onnx')
            'rapidocr/models/PP-OCRv6_rec_small.onnx'              = (Join-Path $ModelsDir 'PP-OCRv6_rec_small.onnx')
            'rapidocr/models/ch_ppocr_mobile_v2.0_cls_mobile.onnx' = (Join-Path $ModelsDir 'ch_ppocr_mobile_v2.0_cls_mobile.onnx')
        }
    },
    @{
        Name    = 'rapid-orientation'
        Version = '0.0.11'
        Match   = 'py3-none-any.whl'
        Files   = [ordered]@{
            'rapid_orientation/models/rapid_orientation.onnx' = (Join-Path $ModelsDir 'rapid_orientation.onnx')
        }
    },
    @{
        Name    = 'onnxruntime'
        Version = '1.29.0'
        Match   = 'cp312-cp312-win_amd64.whl'
        Files   = [ordered]@{
            'onnxruntime/capi/onnxruntime.dll'                  = (Join-Path $RuntimeDir 'onnxruntime.dll')
            'onnxruntime/capi/onnxruntime_providers_shared.dll' = (Join-Path $RuntimeDir 'onnxruntime_providers_shared.dll')
        }
    },
    @{
        Name    = 'onnxruntime-directml'
        Version = '1.24.4'
        Match   = 'cp312-cp312-win_amd64.whl'
        Files   = [ordered]@{
            'onnxruntime/capi/onnxruntime.dll'                  = (Join-Path $DirectMLDir 'onnxruntime.dll')
            'onnxruntime/capi/onnxruntime_providers_shared.dll' = (Join-Path $DirectMLDir 'onnxruntime_providers_shared.dll')
            'onnxruntime/capi/DirectML.dll'                     = (Join-Path $DirectMLDir 'DirectML.dll')
        }
    },
    @{
        Name    = 'pypdfium2'
        Version = '5.15.2'
        Match   = 'py3-none-win_amd64.whl'
        Files   = [ordered]@{
            'pypdfium2_raw/pdfium.dll' = (Join-Path $RuntimeDir 'pdfium.dll')
        }
    }
)

function Write-Step([string]$Message) {
    Write-Host "  - $Message"
}

function Test-AllPresent($Package) {
    foreach ($dest in $Package.Files.Values) {
        if (-not (Test-Path -LiteralPath $dest)) { return $false }
    }
    return $true
}

function Get-WheelInfo($Package) {
    $url = "https://pypi.org/pypi/$($Package.Name)/$($Package.Version)/json"
    $meta = Invoke-RestMethod -Uri $url -UseBasicParsing
    $file = $meta.urls | Where-Object { $_.filename -like "*$($Package.Match)" } | Select-Object -First 1
    if (-not $file) {
        throw "$($Package.Name) $($Package.Version) の配布ファイル（*$($Package.Match)）が PyPI に見つかりません。"
    }
    return $file
}

function Get-VerifiedWheel($Package) {
    $info = Get-WheelInfo $Package
    $path = Join-Path $CacheDir $info.filename
    $expected = $info.digests.sha256.ToLowerInvariant()

    if ((Test-Path -LiteralPath $path) -and -not $Force) {
        $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -eq $expected) {
            Write-Step "ダウンロード済みのファイルを使います: $($info.filename)"
            return $path
        }
    }

    $mb = [math]::Round($info.size / 1MB, 1)
    Write-Step "ダウンロード中: $($info.filename)（$mb MB）"
    $tmp = "$path.part"
    Invoke-WebRequest -Uri $info.url -OutFile $tmp -UseBasicParsing
    $actual = (Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        Remove-Item -LiteralPath $tmp -Force
        throw "$($info.filename) の内容が公開されているもの（SHA256）と一致しません。通信経路を確認してから再実行してください。"
    }
    Move-Item -LiteralPath $tmp -Destination $path -Force
    return $path
}

function Expand-Entries([string]$WheelPath, $Files) {
    $zip = [IO.Compression.ZipFile]::OpenRead($WheelPath)
    try {
        foreach ($entryName in $Files.Keys) {
            $entry = $zip.GetEntry($entryName)
            if (-not $entry) { throw "$([IO.Path]::GetFileName($WheelPath)) に $entryName が含まれていません。" }
            $dest = $Files[$entryName]
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dest, $true)
            Write-Step "配置しました: $(Resolve-Path -LiteralPath $dest -Relative)"
        }
    }
    finally {
        $zip.Dispose()
    }
}

Push-Location $Root
try {
    foreach ($dir in @($CacheDir, $ModelsDir, $RuntimeDir, $DirectMLDir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }

    foreach ($pkg in $Packages) {
        Write-Host "[$($pkg.Name) $($pkg.Version)]"
        if ((Test-AllPresent $pkg) -and -not $Force) {
            Write-Step 'そろっています（取り直すときは -Force）'
            continue
        }
        $wheel = Get-VerifiedWheel $pkg
        Expand-Entries $wheel $pkg.Files
    }

    Write-Host ''
    Write-Host '必要なファイルがそろいました。'
    exit 0
}
catch {
    Write-Host ''
    Write-Host "取得に失敗しました: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host '・インターネットに接続できるか（社内プロキシの場合は pypi.org と files.pythonhosted.org への接続許可）を確認してください。'
    Write-Host '・解決しない場合は、README の「手動でそろえる」の手順でファイルを置くこともできます。'
    exit 1
}
finally {
    Pop-Location
}
