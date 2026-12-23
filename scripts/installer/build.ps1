param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $OutputDirectory
)

$ErrorActionPreference = "Stop"

function Find-InnoCompiler {
    $fromPath = Get-Command ISCC.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($fromPath -and (Test-Path -LiteralPath $fromPath.Source -PathType Leaf)) {
        return $fromPath.Source
    }

    $registeredCompilers = @()
    $uninstallRoots = @(
        "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKCU:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*",
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*"
    )
    foreach ($root in $uninstallRoots) {
        $entries = Get-ItemProperty -Path $root -ErrorAction SilentlyContinue | Where-Object {
            $_.DisplayName -match '^Inno Setup(?: version)?\s+(?:6|7)\.'
        }
        foreach ($entry in $entries) {
            if ($entry.InstallLocation) {
                $registeredCompilers += Join-Path $entry.InstallLocation "ISCC.exe"
            }
            if ($entry.UninstallString -match '^\s*"([^"]+\.exe)"') {
                $registeredCompilers += Join-Path (Split-Path $Matches[1] -Parent) "ISCC.exe"
            }
        }
    }

    $localPrograms = Join-Path $env:LOCALAPPDATA "Programs"
    $programFiles = [Environment]::GetEnvironmentVariable("ProgramFiles")
    $programFilesX86 = [Environment]::GetEnvironmentVariable("ProgramFiles(x86)")
    $baseDirectories = @($localPrograms, $programFiles, $programFilesX86) | Where-Object { $_ }
    $commonCompilers = foreach ($base in $baseDirectories) {
        foreach ($version in @(7, 6)) {
            Join-Path $base "Inno Setup $version\ISCC.exe"
        }
    }

    foreach ($candidate in @($registeredCompilers + $commonCompilers) | Select-Object -Unique) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }

    throw "Inno Setup 6 or 7 command-line compiler ISCC.exe was not found on PATH, in uninstall registry entries, or in standard install directories."
}

$compiler = Find-InnoCompiler
$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$previousErrorActionPreference = $ErrorActionPreference
try {
    $ErrorActionPreference = "Continue"
    $helpText = (& $compiler "/?" 2>&1 | Out-String)
} finally {
    $ErrorActionPreference = $previousErrorActionPreference
}
if ($helpText -match 'Inno Setup 7 Command-Line Compiler') {
    $outputOption = "--output-dir=$outputPath"
} elseif ($helpText -match 'Inno Setup 6 Command-Line Compiler') {
    $outputOption = "/O$outputPath"
} else {
    throw "Found ISCC.exe but could not identify Inno Setup major version 6 or 7: $compiler"
}

New-Item -ItemType Directory -Force -Path $outputPath | Out-Null
Write-Host "Using Inno Setup compiler $compiler"
& $compiler $outputOption (Join-Path $PSScriptRoot "antheia.iss")
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
