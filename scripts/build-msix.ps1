#Requires -Version 7

<#
.SYNOPSIS
    x64 の Release ビルドから MSIX パッケージを作る。

.DESCRIPTION
    exe、アイコン、マニフェストを target/msix/layout に並べ、winapp CLI で target/msix に MSIX を作る。
    版は Cargo.toml、アイコンは assets/icon.png、winapp CLI の版は package.json を正本とする。

.PARAMETER Sign
    その場で作る自己署名の証明書で署名する。WACK と手元の確認用で、配布には使えない
    （Store に出すパッケージは、Partner Center が署名し直す）。

.EXAMPLE
    ./scripts/build-msix.ps1 -Sign
#>

[CmdletBinding()]
param(
    [switch]$Sign
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$rustTarget = 'x86_64-pc-windows-msvc'
$env:WINAPP_CLI_TELEMETRY_OPTOUT = '1'

# Node.js 経由のラッパーは使わず、同梱の実行ファイルを直接呼ぶ。
$winapp = Join-Path $repoRoot 'node_modules/@microsoft/winappcli/bin/win-x64/winapp.exe'
if (-not (Test-Path $winapp)) {
    throw "winapp CLI が見つかりません: $winapp。'bun install --frozen-lockfile' を実行してください。"
}
$packageJson = Get-Content (Join-Path $repoRoot 'package.json') -Raw | ConvertFrom-Json
$requiredWinapp = $packageJson.devDependencies.'@microsoft/winappcli'
# 初回起動の案内が出力に混ざるため、版は最終行から取る。
$actualWinapp = ((& $winapp --version 2>&1 | Out-String).Trim() -split '\r?\n')[-1].Trim()
if ($actualWinapp -ne $requiredWinapp) {
    throw "winapp CLI の版が package.json と一致しません。期待 '$requiredWinapp'、実際 '$actualWinapp'。"
}

function New-Logo([System.Drawing.Image]$Source, [int]$Size, [string]$Path) {
    $bitmap = [System.Drawing.Bitmap]::new($Size, $Size)
    try {
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $graphics.DrawImage($Source, 0, 0, $Size, $Size)
        }
        finally { $graphics.Dispose() }
        $bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    finally { $bitmap.Dispose() }
}

Push-Location $repoRoot
try {
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata が失敗しました (exit $LASTEXITCODE)" }
    # 第 4 要素は Store の予約により常に 0 とする。
    $version = "$($metadata.packages[0].version).0"

    Write-Host "==> Release ビルド ($version)"
    cargo build --release --locked --target $rustTarget
    if ($LASTEXITCODE -ne 0) { throw "cargo build が失敗しました (exit $LASTEXITCODE)" }

    # CARGO_TARGET_DIR は他のプロジェクトと共有されることがあるため、出力先はリポジトリの中に固定し、
    # 前回の生成物だけを消す。
    $msixRoot = Join-Path $repoRoot 'target/msix'
    $layout = Join-Path $msixRoot 'layout'
    foreach ($name in 'layout', 'card-template-studio_*_x64.msix', 'devcert.pfx', 'wack-report.xml', 'SHA256SUMS.txt') {
        Get-Item (Join-Path $msixRoot $name) -ErrorAction Ignore | Remove-Item -Recurse -Force
    }
    $images = Join-Path $layout 'Images'
    New-Item -ItemType Directory -Path $images | Out-Null

    Copy-Item (Join-Path $metadata.target_directory "$rustTarget/release/card-template-studio.exe") $layout

    Add-Type -AssemblyName System.Drawing
    $icon = [System.Drawing.Image]::FromFile((Join-Path $repoRoot 'assets/icon.png'))
    try {
        New-Logo $icon 50 (Join-Path $images 'StoreLogo.png')
        New-Logo $icon 44 (Join-Path $images 'Square44x44Logo.png')
        New-Logo $icon 150 (Join-Path $images 'Square150x150Logo.png')
    }
    finally { $icon.Dispose() }

    $manifestPath = Join-Path $layout 'Package.appxmanifest'
    (Get-Content 'packaging/Package.appxmanifest.template' -Raw).Replace('__PACKAGE_VERSION__', $version) |
        Set-Content $manifestPath -Encoding utf8NoBOM -NoNewline

    Write-Host '==> MSIX の生成'
    $output = Join-Path $msixRoot "card-template-studio_${version}_x64.msix"
    $packageArgs = @($layout, '--manifest', $manifestPath, '--output', $output)
    if ($Sign) {
        $certPath = Join-Path $msixRoot 'devcert.pfx'
        & $winapp cert generate --manifest $manifestPath --output $certPath --password 'password'
        if ($LASTEXITCODE -ne 0) { throw "証明書の生成が失敗しました (exit $LASTEXITCODE)" }
        $packageArgs += @('--cert', $certPath, '--cert-password', 'password')
    }
    & $winapp package @packageArgs
    if ($LASTEXITCODE -ne 0) { throw "winapp package が失敗しました (exit $LASTEXITCODE)" }
    Write-Host "==> 完了: $output"
}
finally { Pop-Location }
