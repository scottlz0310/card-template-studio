#Requires -Version 7

<#
.SYNOPSIS
    WACK（Windows App Certification Kit）の報告書を読み、合格でなければ失敗する。

.DESCRIPTION
    appcert の終了コードは合否を表さないため、報告書の OVERALL_RESULT で判定する。
    一部のテストだけの実行と、別の版の報告書も、合格として扱わない。
#>

[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ReportPath,

    [Parameter(Mandatory)][string]$ExpectedVersion
)

$ErrorActionPreference = 'Stop'

$xml = [xml](Get-Content -LiteralPath $ReportPath -Raw)
$report = $xml.DocumentElement
if ($report.Name -ne 'REPORT') { throw "WACK の報告書ではありません: $ReportPath" }

# 任意のテストの失敗は OVERALL_RESULT に影響しないが、気づけるように表示する。
$tests = @($xml.SelectNodes('//REQUIREMENT/TEST'))
foreach ($test in $tests) {
    $result = $test.SelectSingleNode('RESULT').InnerText.Trim()
    if ($result -eq 'PASS') { continue }
    $kind = if ($test.GetAttribute('OPTIONAL') -eq 'TRUE') { '任意' } else { '必須' }
    Write-Host "[$result] $($test.GetAttribute('NAME'))（$kind）"
    foreach ($message in $test.SelectNodes('MESSAGES/MESSAGE')) { Write-Host "    $($message.GetAttribute('TEXT'))" }
}

$overall = $report.GetAttribute('OVERALL_RESULT')
$partial = $report.GetAttribute('PARTIAL_RUN')
$version = $report.GetAttribute('APP_VERSION')
Write-Host "OVERALL_RESULT=$overall PARTIAL_RUN=$partial APP_VERSION=$version テスト数=$($tests.Count)"

$problems = @()
if ($overall -ne 'PASS') { $problems += "OVERALL_RESULT が PASS ではありません: '$overall'" }
if ($partial -ne 'FALSE') { $problems += "すべてのテストを実行していません: PARTIAL_RUN='$partial'" }
if ($version -ne $ExpectedVersion) { $problems += "報告書の版 '$version' が、パッケージの版 '$ExpectedVersion' と一致しません" }
if ($problems) { throw "WACK に合格していません。`n$($problems -join "`n")" }
