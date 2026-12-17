[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$file = [System.IO.Path]::GetTempFileName()
function Assert-Capture([string]$Body, [string]$Expected) {
    Set-Content -LiteralPath $file -Value $Body -Encoding UTF8
    try {
        $actual = & "$PSScriptRoot/check-beta-capture.ps1" -Path $file -ExpectedLabel 'Send' -ExpectedUrl 'https://example.test/a?x=1&y=2' -ExpectedFilename 'qa.txt'
    } catch { $actual = $_.Exception.Message }
    if ($actual -cne $Expected) { throw "Expected $Expected, observed $actual" }
}
try {
    $sample = @'
<hierarchy>
  <node text="Send" bounds="[10,10][90,50]"/>
  <node class="android.widget.EditText" content-desc="Download URL" text="https://example.test/a?x=1&amp;y=2" bounds="[0,0][90,10]"/>
  <node class="android.widget.EditText" content-desc="Download filename" text="qa.txt" bounds="[0,10][90,20]"/>
</hierarchy>
'@
    Assert-Capture $sample 'Matched'
    Assert-Capture '' 'Empty hierarchy'
    Assert-Capture '<hierarchy>' 'Malformed hierarchy'
    Assert-Capture '<hierarchy/>' 'No UI nodes'
    Assert-Capture ($sample.Replace('Send','Queued')) 'Expected UI label absent'
    Assert-Capture ($sample.Replace('[90,50]', '[10,10]')) 'Expected UI label absent'
    Assert-Capture ($sample.Replace('y=2','y=2qa.txt')) 'Download URL mismatch'
    Assert-Capture ($sample.Replace('qa.txt','')) 'Download filename mismatch'
    '8 capture checks passed'
} finally {
    Remove-Item -LiteralPath $file
}
