<#
.SYNOPSIS
    Build & package TinyTube on Windows with automatic dependency checks.

.DESCRIPTION
    Checks required build tools (Rust 1.92+, MSVC Build Tools / Windows SDK,
    libmpv-2.dll, and optional packaging tools), then compiles TinyTube.

.PARAMETER Profile
    Build profile: "release" (default) or "debug".

.PARAMETER NoVoiceSearch
    Build with --no-default-features (omits on-device voice search: tinyasr / cpal).

.PARAMETER Test
    Run `cargo test` after building.

.PARAMETER Package
    Build distributable portable ZIP and Windows installer (.exe via Inno Setup 6) into dist\.

.PARAMETER CheckOnly
    Only run dependency checks without compiling.

.PARAMETER Locked
    Pass --locked to cargo commands.

.EXAMPLE
    .\tools\build-windows.ps1
    .\tools\build-windows.ps1 -CheckOnly
    .\tools\build-windows.ps1 -Profile release -Test -Package
    .\tools\build-windows.ps1 -NoVoiceSearch
#>
[CmdletBinding()]
param(
    [ValidateSet("release", "debug")]
    [string]$Profile = "release",
    [switch]$NoVoiceSearch,
    [switch]$Test,
    [switch]$Package,
    [switch]$CheckOnly,
    [switch]$Locked
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$MinRustMajor = 1
$MinRustMinor = 92
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

$script:MissingRequired = [System.Collections.Generic.List[string]]::new()
$script:Warnings = [System.Collections.Generic.List[string]]::new()

function Write-Header([string]$Title) {
    Write-Host ""
    Write-Host "=== $Title ===" -ForegroundColor Cyan
}

function Write-Ok([string]$Name, [string]$Detail) {
    Write-Host ("  [OK]      {0,-24} {1}" -f $Name, $Detail) -ForegroundColor Green
}

function Write-WarnItem([string]$Name, [string]$Detail) {
    Write-Host ("  [WARN]    {0,-24} {1}" -f $Name, $Detail) -ForegroundColor Yellow
    $script:Warnings.Add("${Name}: ${Detail}")
}

function Write-Miss([string]$Name, [string]$Detail, [string]$Hint) {
    Write-Host ("  [MISSING] {0,-24} {1}" -f $Name, $Detail) -ForegroundColor Red
    if ($Hint) {
        Write-Host ("            -> {0}" -f $Hint) -ForegroundColor DarkYellow
    }
    $script:MissingRequired.Add($Name)
}

function Find-VsWhere {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe",
        "${env:ProgramFiles}\Microsoft Visual Studio\Installer\vswhere.exe"
    )
    foreach ($p in $candidates) {
        if ($p -and (Test-Path $p)) { return $p }
    }
    $cmd = Get-Command vswhere.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

function Find-InnoSetup {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
    )
    foreach ($p in $candidates) {
        if ($p -and (Test-Path $p)) { return $p }
    }
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

function Check-RustToolchain {
    $rustc = Get-Command rustc -ErrorAction SilentlyContinue
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue

    if (-not $rustc -or -not $cargo) {
        Write-Miss "Rust / Cargo" "rustc or cargo not found in PATH" "Install from https://rustup.rs/ (winget install Rustlang.Rustup)"
        return
    }

    $verOut = (& rustc --version 2>&1) -join ""
    if ($verOut -match 'rustc\s+(\d+)\.(\d+)\.(\d+)') {
        $maj = [int]$Matches[1]
        $min = [int]$Matches[2]
        $pat = [int]$Matches[3]
        if (($maj -gt $MinRustMajor) -or ($maj -eq $MinRustMajor -and $min -ge $MinRustMinor)) {
            Write-Ok "Rust toolchain" "rustc $maj.$min.$pat (requires >= $MinRustMajor.$MinRustMinor)"
        } else {
            Write-Miss "Rust toolchain" "rustc $maj.$min.$pat is older than required $MinRustMajor.$MinRustMinor+" "Run: rustup update stable"
        }
    } else {
        Write-WarnItem "Rust toolchain" "Could not parse version from: $verOut"
    }

    $cargoVer = (& cargo --version 2>&1) -join ""
    Write-Ok "Cargo" $cargoVer.Trim()
}

function Check-MsvcAndSdk {
    $vswhere = Find-VsWhere
    $vsPath = $null
    if ($vswhere) {
        $vsPath = (& $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1)
    }

    $linkInPath = Get-Command link.exe -ErrorAction SilentlyContinue
    $clInPath = Get-Command cl.exe -ErrorAction SilentlyContinue

    if ($vsPath) {
        Write-Ok "MSVC Build Tools" $vsPath
    } elseif ($linkInPath -and $clInPath) {
        Write-Ok "MSVC Build Tools" $clInPath.Source
    } else {
        Write-Miss "MSVC Build Tools" "Visual Studio C++ x64 build tools not detected" "Install 'Desktop development with C++' via Visual Studio Build Tools (winget install Microsoft.VisualStudio.2022.BuildTools)"
    }

    # Check Windows SDK (rc.exe is needed by embed-resource for assets/tinytube.rc)
    $rcInPath = Get-Command rc.exe -ErrorAction SilentlyContinue
    $sdkRoot = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $sdkRc = $null
    if (Test-Path $sdkRoot) {
        $sdkRc = Get-ChildItem -Path $sdkRoot -Filter "rc.exe" -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\rc\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
    }
    if ($rcInPath) {
        Write-Ok "Windows SDK (rc.exe)" $rcInPath.Source
    } elseif ($sdkRc) {
        Write-Ok "Windows SDK (rc.exe)" $sdkRc.FullName
    } else {
        Write-Miss "Windows SDK" "Windows 10/11 SDK (rc.exe) not found" "Install the Windows 10/11 SDK component in Visual Studio Installer"
    }
}

function Check-LibMpv {
    $bundled = Join-Path $RepoRoot "third_party\mpv\libmpv-2.dll"
    if (Test-Path $bundled) {
        $sizeMb = [math]::Round((Get-Item $bundled).Length / 1MB, 2)
        Write-Ok "libmpv-2.dll" "$bundled ($sizeMb MiB)"
        return
    }

    $localCandidates = @(
        "C:\Program Files\mpv\libmpv-2.dll",
        "C:\mpv\libmpv-2.dll",
        (Join-Path $env:LOCALAPPDATA "Programs\mpv\libmpv-2.dll")
    )
    $inPath = Get-Command libmpv-2.dll -ErrorAction SilentlyContinue
    if ($inPath) {
        Write-Ok "libmpv-2.dll" "$($inPath.Source) (will be copied by build.rs)"
        return
    }
    foreach ($c in $localCandidates) {
        if ($c -and (Test-Path $c)) {
            Write-Ok "libmpv-2.dll" "$c (will be copied by build.rs)"
            return
        }
    }

    $sevenZip = Get-Command 7z.exe -ErrorAction SilentlyContinue
    $tar = Get-Command tar.exe -ErrorAction SilentlyContinue
    if ($sevenZip -or $tar) {
        Write-WarnItem "libmpv-2.dll" "Not in third_party\mpv\; build.rs will auto-download and extract it (or run tools/mpv-minimal/build-libmpv-windows.sh)"
    } else {
        Write-WarnItem "libmpv-2.dll" "Not found and neither 7z.exe nor tar.exe found to auto-extract; place libmpv-2.dll in third_party\mpv\"
    }
}

function Check-OptionalTools {
    $git = Get-Command git -ErrorAction SilentlyContinue
    if ($git) {
        Write-Ok "git" ((& git --version 2>&1) -join "").Trim()
    } else {
        Write-WarnItem "git" "Not found in PATH (optional for local builds)"
    }

    if ($Package) {
        $iscc = Find-InnoSetup
        if ($iscc) {
            Write-Ok "Inno Setup 6 (ISCC)" $iscc
        } else {
            Write-WarnItem "Inno Setup 6 (ISCC)" "Not found — will build portable ZIP only (install via: winget install JRSoftware.InnoSetup)"
        }
    }

    foreach ($tool in @("yt-dlp", "ffmpeg", "deno")) {
        $cmd = Get-Command $tool -ErrorAction SilentlyContinue
        if ($cmd) {
            Write-Ok "$tool (runtime)" $cmd.Source
        } else {
            Write-Host ("  [INFO]    {0,-24} Not in PATH (optional; TinyTube can download or use QuickJS fallback)" -f "$tool (runtime)") -ForegroundColor DarkGray
        }
    }
}

function Get-AppVersion {
    $cargoToml = Join-Path $RepoRoot "Cargo.toml"
    $m = Select-String -Path $cargoToml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $m) { throw "Could not determine version from Cargo.toml" }
    return $m.Matches.Groups[1].Value
}

function Invoke-Packaging([string]$Version) {
    Write-Header "Packaging TinyTube $Version (Windows x64)"
    $exePath = Join-Path $RepoRoot "target\$Profile\tinytube.exe"
    $mpvPath = Join-Path $RepoRoot "third_party\mpv\libmpv-2.dll"
    if (-not (Test-Path $mpvPath)) {
        $targetMpv = Join-Path $RepoRoot "target\$Profile\libmpv-2.dll"
        if (Test-Path $targetMpv) {
            $mpvPath = $targetMpv
        } else {
            throw "Cannot package without libmpv-2.dll in third_party\mpv\ or target\$Profile\"
        }
    }

    $distDir = Join-Path $RepoRoot "dist"
    New-Item -ItemType Directory -Force -Path $distDir | Out-Null

    # 1. Portable ZIP
    $pkgName = "TinyTube-$Version-windows-x64"
    $stageDir = Join-Path $distDir $pkgName
    $zipPath = Join-Path $distDir "$pkgName.zip"
    if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
    if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Copy-Item $exePath $stageDir
    Copy-Item $mpvPath (Join-Path $stageDir "libmpv-2.dll")
    Copy-Item (Join-Path $RepoRoot "README.md") $stageDir
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $stageDir "LICENSE.txt")
    New-Item -ItemType File -Path (Join-Path $stageDir "tinytube.portable") | Out-Null
    foreach ($lic in @("libmpv-LICENSE.txt", "tinyasr-LICENSE.txt", "THIRD_PARTY_LICENSES.md", "UPSTREAM-MIT-LICENSE.txt")) {
        $src = Join-Path $RepoRoot "assets\licenses\$lic"
        if (Test-Path $src) { Copy-Item $src $stageDir }
    }

    Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
    Remove-Item -Recurse -Force $stageDir
    $zipMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 2)
    Write-Ok "Portable ZIP" "$zipPath ($zipMb MiB)"

    # 2. Inno Setup installer (requires release build + third_party\mpv\libmpv-2.dll)
    $iscc = Find-InnoSetup
    if ($iscc -and $Profile -eq "release") {
        $issFile = Join-Path $RepoRoot "installer\tinytube.iss"
        & $iscc /Q "/DAppVersion=$Version" $issFile
        if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }
        $setupPath = Join-Path $distDir "TinyTube-$Version-setup.exe"
        if (Test-Path $setupPath) {
            $setupMb = [math]::Round((Get-Item $setupPath).Length / 1MB, 2)
            Write-Ok "Windows Installer" "$setupPath ($setupMb MiB)"
        }
    } elseif (-not $iscc) {
        Write-Host "  [SKIP]    Windows Installer       Inno Setup 6 (ISCC.exe) not installed" -ForegroundColor Yellow
    } else {
        Write-Host "  [SKIP]    Windows Installer       Only generated for -Profile release" -ForegroundColor Yellow
    }
}

# ── Main ─────────────────────────────────────────────────────────────────────
Push-Location $RepoRoot
try {
    $version = Get-AppVersion
    Write-Host "TinyTube v$version — Windows Build Script" -ForegroundColor White

    Write-Header "Checking Dependencies"
    Check-RustToolchain
    Check-MsvcAndSdk
    Check-LibMpv
    Check-OptionalTools

    if ($script:MissingRequired.Count -gt 0) {
        Write-Host ""
        Write-Host "Dependency check FAILED. Missing required items: $($script:MissingRequired -join ', ')" -ForegroundColor Red
        exit 1
    }

    Write-Host ""
    Write-Host "All required dependencies are satisfied." -ForegroundColor Green
    if ($CheckOnly) {
        exit 0
    }

    Write-Header "Building TinyTube ($Profile)"
    $cargoArgs = [System.Collections.Generic.List[string]]::new()
    $cargoArgs.Add("build")
    if ($Profile -eq "release") { $cargoArgs.Add("--release") }
    if ($NoVoiceSearch) { $cargoArgs.Add("--no-default-features") }
    if ($Locked) { $cargoArgs.Add("--locked") }

    Write-Host ("  Running: cargo " + ($cargoArgs -join " ")) -ForegroundColor DarkCyan
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
    $sw.Stop()

    $outExe = Join-Path $RepoRoot "target\$Profile\tinytube.exe"
    $exeMb = [math]::Round((Get-Item $outExe).Length / 1MB, 2)
    Write-Ok "Built binary" ("$outExe ($exeMb MiB, {0:n1}s)" -f $sw.Elapsed.TotalSeconds)

    $outMpv = Join-Path $RepoRoot "target\$Profile\libmpv-2.dll"
    if (Test-Path $outMpv) {
        $mpvMb = [math]::Round((Get-Item $outMpv).Length / 1MB, 2)
        Write-Ok "Runtime libmpv" "$outMpv ($mpvMb MiB)"
    } else {
        Write-WarnItem "Runtime libmpv" "libmpv-2.dll not next to tinytube.exe — place it beside the executable before running"
    }

    if ($Test) {
        Write-Header "Running Tests"
        $testArgs = [System.Collections.Generic.List[string]]::new()
        $testArgs.Add("test")
        if ($Profile -eq "release") { $testArgs.Add("--release") }
        if ($NoVoiceSearch) { $testArgs.Add("--no-default-features") }
        if ($Locked) { $testArgs.Add("--locked") }
        Write-Host ("  Running: cargo " + ($testArgs -join " ")) -ForegroundColor DarkCyan
        & cargo @testArgs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
        }
    }

    if ($Package) {
        Invoke-Packaging -Version $version
    }

    Write-Host ""
    Write-Host "Build completed successfully!" -ForegroundColor Green
} finally {
    Pop-Location
}

