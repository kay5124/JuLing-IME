. "$PSScriptRoot\..\installer\ci-package.ps1"
if ([Console]::OutputEncoding.CodePage -ne 65001) { throw 'gh JSON requires UTF-8' }
$sample = [Convert]::FromBase64String('90hLqkPEeWg0vJglmoFNfoO0y+ETatvpiMJLncX8sQ3PvvXsEfIah5h+LZ0bRDDKxwqw0lVhNB0uJc1sIrlhwg==')
$digest = '19b085955d6f31be244de7320f2f11fb99de77e35b46cf2556d5ee26aa967cc3'
Assert-JuLingSignature v0.5.0 $digest $sample
foreach ($case in @(@('v0.6.0',$digest), @('v0.5.0',('0' * 64)))) {
    try {
        Assert-JuLingSignature $case[0] $case[1] $sample
        throw 'Accepted a different version or digest'
    } catch {
        if ($_.Exception.Message -ne 'Update signature rejected') { throw }
    }
}
function gh {
    if ($args[1] -like '*/git/ref/heads/master') { '{"object":{"sha":"test"}}' }
    elseif ($args[1] -like '*/git/matching-refs/tags/*') { '[]' }
    else { throw 'Unexpected API request' }
    $global:LASTEXITCODE = 0
}
Assert-JuLingTarget test v0.6.0
Write-Output 'Public signature, changed release, UTF-8 and empty tags OK'
