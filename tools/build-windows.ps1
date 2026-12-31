<#
.SYNOPSIS
    Build & package TinyTube on Windows with automatic dependency checks.

.DESCRIPTION
    Checks required build tools (Rust 1.92+, MSVC Build Tools / Windows SDK,
    libmpv-2.dll, and optional packaging tools), then compiles TinyTube.

.PARAMETER Profile
    Build profile: "release" (default), "release-min", or "debug".

.PARAMETER MinSize
    Build minimal-size binary using `--profile release-min`, pinned nightly
    (`tools/rust-nightly-toolchain.txt`), `-Z build-std=std,panic_abort`,
    explicit `--target`, and `--locked`.

.PARAMETER Target
    Explicit Rust target triple (defaults to host triple when -MinSize is used).

.PARAMETER NoVoiceSearch
    Build with --no-default-features (omits on-device voice search: tinyasr / cpal).

.PARAMETER Test
    Run `cargo test` after building.

.PARAMETER Package
    Build distributable `.7z` archive (falls back to `.zip` if 7-Zip is missing) into dist\.

.PARAMETER Installer
    Also build Windows setup `.exe` via Inno Setup 6 when -Package is specified.

.PARAMETER CheckOnly
    Only run dependency checks without compiling.

.PARAMETER Locked
    Pass --locked to cargo commands (default: enabled). Use -Locked:$false to allow lockfile updates.

.EXAMPLE
    .\tools\build-windows.ps1
    .\tools\build-windows.ps1 -CheckOnly
    .\tools\build-windows.ps1 -MinSize -Package
    .\tools\build-windows.ps1 -Profile release -Test -Package
    .\tools\build-windows.ps1 -NoVoiceSearch
#>
[CmdletBinding()]
param(
    [ValidateSet("release", "release-min", "debug")]
    [string]$Profile = "release",
    [switch]$MinSize,
    [string]$Target = "",
    [switch]$NoVoiceSearch,
    [switch]$Test,
    [switch]$Package,
    [switch]$Installer,
    [switch]$CheckOnly,
    [switch]$Locked = $true
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$MinRustMajor = 1
$MinRustMinor = 92
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$PinnedNightly = (Get-Content -Raw (Join-Path $PSScriptRoot "rust-nightly-toolchain.txt")).Trim()
if ($MinSize) {
    $Profile = "release-min"
    $Locked = $true
}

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

function Find-SevenZip {
    $cmd = Get-Command 7z.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        "${env:ProgramFiles}\7-Zip\7z.exe",
        "${env:ProgramFiles(x86)}\7-Zip\7z.exe"
    )
    foreach ($p in $candidates) {
        if ($p -and (Test-Path $p)) { return $p }
    }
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

    if ($MinSize) {
        $rustup = Get-Command rustup -ErrorAction SilentlyContinue
        if (-not $rustup) {
            Write-Miss "rustup" "rustup not found in PATH" "Required for pinned nightly '$PinnedNightly' (-Z build-std)"
            return
        }
        $toolchains = (& rustup toolchain list 2>&1) -join "`n"
        if ($toolchains -match [regex]::Escape($PinnedNightly)) {
            $nVer = (& rustc "+$PinnedNightly" --version 2>&1) -join ""
            Write-Ok "Pinned nightly" "$PinnedNightly ($($nVer.Trim()))"
        } else {
            Write-Miss "Pinned nightly" "Toolchain '$PinnedNightly' not installed" "Run: rustup toolchain install $PinnedNightly --component rust-src"
            return
        }
        $components = (& rustup component list --toolchain $PinnedNightly --installed 2>&1) -join "`n"
        if ($components -match '(?m)^rust-src') {
            Write-Ok "rust-src" "installed for $PinnedNightly"
        } else {
            Write-Miss "rust-src" "Missing for $PinnedNightly" "Run: rustup component add rust-src --toolchain $PinnedNightly"
        }
    }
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
        $sevenZip = Find-SevenZip
        if ($sevenZip) {
            Write-Ok "7-Zip (7z.exe)" $sevenZip
        } else {
            Write-WarnItem "7-Zip (7z.exe)" "Not found — will fall back to .zip (install via: winget install 7zip.7zip)"
        }
        if ($Installer) {
            $iscc = Find-InnoSetup
            if ($iscc) {
                Write-Ok "Inno Setup 6 (ISCC)" $iscc
            } else {
                Write-WarnItem "Inno Setup 6 (ISCC)" "Not found — skipping setup.exe (install via: winget install JRSoftware.InnoSetup)"
            }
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

function Invoke-Packaging([string]$Version, [string]$ExePath, [string]$OutDir) {
    Write-Header "Packaging TinyTube $Version (Windows x64)"
    $mpvPath = Join-Path $RepoRoot "third_party\mpv\libmpv-2.dll"
    if (-not (Test-Path $mpvPath)) {
        $targetMpv = Join-Path $OutDir "libmpv-2.dll"
        if (Test-Path $targetMpv) {
            $mpvPath = $targetMpv
        } else {
            throw "Cannot package without libmpv-2.dll in third_party\mpv\ or $OutDir"
        }
    }

    $distDir = Join-Path $RepoRoot "dist"
    New-Item -ItemType Directory -Force -Path $distDir | Out-Null

    $pkgName = "TinyTube-$Version-windows-x64"
    $stageDir = Join-Path $distDir $pkgName
    $archive7z = Join-Path $distDir "$pkgName.7z"
    $archiveZip = Join-Path $distDir "$pkgName.zip"
    if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Copy-Item $ExePath $stageDir
    Copy-Item $mpvPath (Join-Path $stageDir "libmpv-2.dll")
    Copy-Item (Join-Path $RepoRoot "README.md") $stageDir
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $stageDir "LICENSE.txt")
    foreach ($lic in @("libmpv-LICENSE.txt", "tinyasr-LICENSE.txt", "THIRD_PARTY_LICENSES.md", "UPSTREAM-MIT-LICENSE.txt")) {
        $src = Join-Path $RepoRoot "assets\licenses\$lic"
        if (Test-Path $src) { Copy-Item $src $stageDir }
    }

    $sevenZip = Find-SevenZip
    if ($sevenZip) {
        if (Test-Path $archive7z) { Remove-Item -Force $archive7z }
        & $sevenZip a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on $archive7z $stageDir | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "7z.exe failed with exit code $LASTEXITCODE" }
        Remove-Item -Recurse -Force $stageDir
        $mb = [math]::Round((Get-Item $archive7z).Length / 1MB, 2)
        Write-Ok "7z Archive" "$archive7z ($mb MiB)"
    } else {
        if (Test-Path $archiveZip) { Remove-Item -Force $archiveZip }
        Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $archiveZip -CompressionLevel Optimal
        Remove-Item -Recurse -Force $stageDir
        $mb = [math]::Round((Get-Item $archiveZip).Length / 1MB, 2)
        Write-Ok "ZIP Archive (fallback)" "$archiveZip ($mb MiB)"
    }

    if ($Installer) {
        $iscc = Find-InnoSetup
        if ($iscc -and $Profile -eq "release" -and -not $Target) {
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
            Write-Host "  [SKIP]    Windows Installer       Only generated for default -Profile release without -Target" -ForegroundColor Yellow
        }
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

    if ($MinSize -and -not $Target) {
        $hostLine = (& rustc "+$PinnedNightly" -vV 2>&1) | Where-Object { $_ -match '^host:\s*(.+)$' } | Select-Object -First 1
        if ($hostLine -match '^host:\s*(.+)$') {
            $Target = $Matches[1].Trim()
        } else {
            throw "Could not detect host target triple from rustc +$PinnedNightly -vV"
        }
    }

    $headerSuffix = if ($Target) { "$Profile, $Target" } else { $Profile }
    Write-Header "Building TinyTube ($headerSuffix)"

    $cargoArgs = [System.Collections.Generic.List[string]]::new()
    if ($MinSize) {
        $cargoArgs.Add("+$PinnedNightly")
        $cargoArgs.Add("build")
        $cargoArgs.Add("--profile")
        $cargoArgs.Add("release-min")
        $cargoArgs.Add("--target")
        $cargoArgs.Add($Target)
        $cargoArgs.Add("--locked")
        $cargoArgs.Add("-Z")
        $cargoArgs.Add("build-std=std,panic_abort")
        $cargoArgs.Add("-Z")
        $cargoArgs.Add("build-std-features=optimize_for_size")
    } else {
        $cargoArgs.Add("build")
        if ($Profile -eq "release") {
            $cargoArgs.Add("--release")
        } elseif ($Profile -eq "release-min") {
            $cargoArgs.Add("--profile")
            $cargoArgs.Add("release-min")
        }
        if ($Target) {
            $cargoArgs.Add("--target")
            $cargoArgs.Add($Target)
        }
        if ($Locked) { $cargoArgs.Add("--locked") }
    }
    if ($NoVoiceSearch) { $cargoArgs.Add("--no-default-features") }

    $prevRustFlags = $env:RUSTFLAGS
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        if ($MinSize) {
            $minFlags = "-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none"
            $env:RUSTFLAGS = if ($prevRustFlags) { "$prevRustFlags $minFlags" } else { $minFlags }
            Write-Host ("  Running: RUSTFLAGS=`"$($env:RUSTFLAGS)`" cargo " + ($cargoArgs -join " ")) -ForegroundColor DarkCyan
        } else {
            Write-Host ("  Running: cargo " + ($cargoArgs -join " ")) -ForegroundColor DarkCyan
        }
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }
    } finally {
        $env:RUSTFLAGS = $prevRustFlags
    }
    $sw.Stop()

    $outDir = if ($Target) {
        Join-Path $RepoRoot "target\$Target\$Profile"
    } else {
        Join-Path $RepoRoot "target\$Profile"
    }
    $outExe = Join-Path $outDir "tinytube.exe"
    $exeMb = [math]::Round((Get-Item $outExe).Length / 1MB, 2)
    Write-Ok "Built binary" ("$outExe ($exeMb MiB, {0:n1}s)" -f $sw.Elapsed.TotalSeconds)

    $outMpv = Join-Path $outDir "libmpv-2.dll"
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
        if ($Profile -eq "release" -or $Profile -eq "release-min") { $testArgs.Add("--release") }
        if ($Target) {
            $testArgs.Add("--target")
            $testArgs.Add($Target)
        }
        if ($NoVoiceSearch) { $testArgs.Add("--no-default-features") }
        if ($Locked) { $testArgs.Add("--locked") }
        Write-Host ("  Running: cargo " + ($testArgs -join " ")) -ForegroundColor DarkCyan
        & cargo @testArgs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
        }
    }

    if ($Package) {
        Invoke-Packaging -Version $version -ExePath $outExe -OutDir $outDir
    }

    Write-Host ""
    Write-Host "Build completed successfully!" -ForegroundColor Green
} finally {
    Pop-Location
}

