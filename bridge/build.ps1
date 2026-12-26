param([string]$OutputPath='Aspa.Sensors.exe',[string]$LibraryDir='')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (!$LibraryDir) {
        $LibraryDir = 'release\hardware'
        if (!(Test-Path -LiteralPath $LibraryDir)) { $LibraryDir = 'C:\Program Files (x86)\FanControl' }
    }
    $out = [IO.Path]::GetFullPath($OutputPath)
    $dest = Join-Path ([IO.Path]::GetDirectoryName($out)) 'hardware'
    $sources = foreach ($line in Get-Content -LiteralPath bridge\hardware.sha256) {
        $hash,$name = $line.Split(' ')
        $file = Join-Path $LibraryDir $name
        if ((Get-FileHash -LiteralPath $file).Hash -ne $hash) { throw "Unverified hardware dependency: $name" }
        [PSCustomObject]@{Source=$file;Name=$name;Hash=$hash}
    }
    if (!(Test-Path -LiteralPath $dest)){ New-Item -ItemType Directory -Path $dest | Out-Null }
    foreach ($entry in $sources){
        $target=Join-Path $dest $entry.Name
        if (!(Test-Path -LiteralPath $target)){ Copy-Item -LiteralPath $entry.Source -Destination $target }
        if ((Get-FileHash -LiteralPath $target).Hash -ne $entry.Hash){throw "Hardware file mismatch: $target"}
    }
    & "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ "/out:$out" "/reference:$dest\LibreHardwareMonitorLib.dll" '/resource:bridge\hardware.sha256,hardware.sha256' /reference:System.Management.dll bridge\Observe.cs bridge\Sensors.cs bridge\ControllerCheck.cs bridge\Feedback.cs bridge\Calibration.cs
    if ($LASTEXITCODE -ne 0) { throw 'Sensor host build failed' }
} finally {
    Pop-Location
}
