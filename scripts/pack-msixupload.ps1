#Requires -Version 7

<#
.SYNOPSIS
    target/msix の MSIX を、シンボル（PDB）と一緒に、Partner Center へ出す .msixupload に包む。

.DESCRIPTION
    .msixupload は、MSIX と .appxsym（PDB を 1 つ含む ZIP）を入れた ZIP。シンボルは、Partner Center の
    クラッシュ分析が、アドレスを関数名と行番号に直すために使う。
    WACK を通した MSIX には手を加えず、包んだ後に、中の MSIX が元のファイルと同じであることを確かめる。
#>

[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Add-Type -AssemblyName System.IO.Compression.FileSystem

Push-Location $repoRoot
try {
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata が失敗しました (exit $LASTEXITCODE)" }
}
finally { Pop-Location }

$msixRoot = Join-Path $repoRoot 'target/msix'
$baseName = "card-template-studio_$($metadata.packages[0].version).0_x64"
$msix = Join-Path $msixRoot "$baseName.msix"
$pdb = Join-Path $metadata.target_directory 'x86_64-pc-windows-msvc/release/card_template_studio.pdb'
$upload = Join-Path $msixRoot "$baseName.msixupload"
$staging = Join-Path ([System.IO.Path]::GetTempPath()) "card-template-studio-symbols-$([guid]::NewGuid())"

function New-Zip([string]$Path, [string[]]$Files) {
    $zip = [System.IO.Compression.ZipFile]::Open($Path, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in $Files) {
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file, (Split-Path $file -Leaf))
        }
    }
    finally { $zip.Dispose() }
}

function Expand-ZipEntry([string]$ZipPath, [string]$Name, [string]$Destination) {
    $zip = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        $entry = $zip.GetEntry($Name)
        if (-not $entry) { throw "$(Split-Path $ZipPath -Leaf) に $Name がありません" }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $Destination)
    }
    finally { $zip.Dispose() }
}

New-Item -ItemType Directory -Path $staging | Out-Null
try {
    # ビルドの出力ではなく、実際に配る MSIX の中の exe と突き合わせる。
    $exe = Join-Path $staging 'card-template-studio.exe'
    Expand-ZipEntry $msix 'card-template-studio.exe' $exe
    & (Join-Path $PSScriptRoot 'check-symbols.ps1') -ExePath $exe -PdbPath $pdb

    $symbols = Join-Path $staging "$baseName.appxsym"
    New-Zip $symbols $pdb
    if (Test-Path $upload) { Remove-Item $upload }
    New-Zip $upload $msix, $symbols

    $packed = Join-Path $staging 'packed.msix'
    Expand-ZipEntry $upload "$baseName.msix" $packed
    if ((Get-FileHash $packed).Hash -ne (Get-FileHash $msix).Hash) {
        throw '.msixupload の中の MSIX が、元のファイルと一致しません'
    }
}
finally { Remove-Item $staging -Recurse -Force }

Write-Host "==> 完了: $upload"
