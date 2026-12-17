[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][string]$ExpectedLabel,
    [string]$ExpectedUrl,
    [string]$ExpectedFilename,
    [switch]$Live
)

# Offline checks never rename evidence. Live checks create a new directory.
$ErrorActionPreference = 'Stop'
function Test-Hierarchy([string]$XmlText) {
    if ([string]::IsNullOrWhiteSpace($XmlText)) { return 'Empty hierarchy' }
    try { $tree = [xml]$XmlText } catch { return 'Malformed hierarchy' }
    $nodes = $tree.SelectNodes('/hierarchy//node')
    if (!$nodes.Count) { return 'No UI nodes' }
    $visible = foreach ($node in $nodes) {
        if ($node.GetAttribute('bounds') -notmatch '^\[(\d+),(\d+)\]\[(\d+),(\d+)\]$') { continue }
        if ([int]$Matches[3] -le [int]$Matches[1] -or [int]$Matches[4] -le [int]$Matches[2]) { continue }
        $node
    }
    $labels = foreach ($node in $visible) {
        $node.GetAttribute('text')
        $node.GetAttribute('content-desc')
    }
    if ($ExpectedLabel -cnotin $labels) { return 'Expected UI label absent' }
    foreach ($field in @('Download URL', 'Download filename')) {
        $expected = if ($field -eq 'Download URL') { $ExpectedUrl } else { $ExpectedFilename }
        if (!$expected) { continue }
        $matchesFound = @($visible | Where-Object {
            $_.GetAttribute('class') -eq 'android.widget.EditText' -and $_.GetAttribute('content-desc') -ceq $field
        })
        if ($matchesFound.Count -ne 1 -or $matchesFound[0].GetAttribute('text') -cne $expected) {
            return "$field mismatch"
        }
    }
    return 'Matched'
}

if (!$Live) {
    $result = Test-Hierarchy (Get-Content -LiteralPath $Path -Raw -Encoding UTF8)
    if ($result -ne 'Matched') { throw $result }
    return $result
}

$folder = New-Item -ItemType Directory -Path $Path
$remote = '/data/local/tmp/meldhop-' + [guid]::NewGuid().ToString('N')
$result = 'No capture'
$record = [ordered]@{ revision = git rev-parse --short HEAD; device = adb shell getprop ro.product.model
    started = (Get-Date).ToString('o'); appPid = adb shell pidof dev.nexrelay.sender
    expected = $ExpectedLabel; observed = 'Unverified' }
try {
    for ($i = 1; $i -le 3; $i++) {
        Start-Sleep -Milliseconds 700
        $xml = Join-Path $folder.FullName "attempt-$i.xml"
        $result = 'Dump failed'
        adb shell uiautomator dump "$remote-$i.xml" *> (Join-Path $folder.FullName "automation-$i.log")
        if ($LASTEXITCODE) { continue }
        adb pull "$remote-$i.xml" $xml *> $null
        if ($LASTEXITCODE) { continue }
        $result = Test-Hierarchy (Get-Content -LiteralPath $xml -Raw -Encoding UTF8)
        if ($result -ne 'Matched') { continue }
        adb shell screencap -p "$remote.png"
        if ($LASTEXITCODE) { $result = 'Screenshot failed'; continue }
        $png = Join-Path $folder.FullName "attempt-$i.png"
        adb pull "$remote.png" $png *> $null
        if ($LASTEXITCODE -or !(Test-Path $png) -or (Get-Item $png).Length -lt 8) {
            $result = 'Screenshot pull failed'
            continue
        }
        $result = 'Could not confirm UI state after screenshot'
        adb shell uiautomator dump "$remote-after-$i.xml" *>> (Join-Path $folder.FullName "automation-$i.log")
        if ($LASTEXITCODE) { continue }
        $after = Join-Path $folder.FullName "after-$i.xml"
        adb pull "$remote-after-$i.xml" $after *> $null
        if ($LASTEXITCODE) { continue }
        $result = Test-Hierarchy (Get-Content -LiteralPath $after -Raw -Encoding UTF8)
        if ($result -eq 'Matched') {
            $record['screenshot'] = "attempt-$i.png"
            break
        }
    }
} finally {
    $record.observed = $result
    $record.ended = (Get-Date).ToString('o')
    $record | ConvertTo-Json | Set-Content (Join-Path $folder.FullName 'result.json')
    adb shell rm -f "$remote-1.xml" "$remote-2.xml" "$remote-3.xml" "$remote-after-1.xml" "$remote-after-2.xml" "$remote-after-3.xml" "$remote.png" *> $null
}
if ($result -ne 'Matched') { throw $result }
