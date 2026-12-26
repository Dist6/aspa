param([string]$OutputDir='target\bridge-tests')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $out = [IO.Path]::GetFullPath($OutputDir)
    New-Item -ItemType Directory -Force -Path $out | Out-Null
    $compiler = "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    function Invoke-AspaBridgeTest([string]$Name, [string[]]$Sources) {
        $exe = Join-Path $out "$Name.exe"
        & $compiler /nologo /platform:x64 /optimize+ "/out:$exe" @Sources
        if ($LASTEXITCODE -ne 0) { throw "Cannot compile $Name" }
        & $exe
        if ($LASTEXITCODE -ne 0) { throw "$Name failed" }
    }
    Invoke-AspaBridgeTest FeedbackTests @(
        'bridge\FeedbackTests.cs','bridge\Calibration.cs','bridge\Feedback.cs'
    )
    Invoke-AspaBridgeTest ControllerCheckTests @(
        'bridge\ControllerCheck.cs','bridge\ControllerCheckTests.cs'
    )
    # Only the test doubles in BoardTests.cs supply sensors. No driver or LHM reference.
    Invoke-AspaBridgeTest BoardTests @(
        '/main:Board','/reference:System.Management.dll','bridge\BoardTests.cs',
        'bridge\Sensors.cs','bridge\Observe.cs','bridge\Calibration.cs','bridge\Feedback.cs'
    )
} finally {
    Pop-Location
}
