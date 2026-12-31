<#
.SYNOPSIS
    Measures TinyTube binary/DLL size budget, PE section breakdown,
    and optional live runtime RAM/CPU/startup timings (Windows PowerShell 5.1 compatible).
#>
[CmdletBinding()]
param(
    [switch]$RunApp,
    [int]$DurationSec = 10,
    [string]$ExePath = "target/release/tinytube.exe",
    [string]$MpvDllPath = "third_party/mpv/libmpv-2.dll",
    [string]$VulkanDllPath = "third_party/vulkan/vulkan-1.dll",
    [int64]$BudgetBytes = 20971520
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot

function Resolve-RepoPath {
    param([string]$RelativeOrAbsolute)
    if ([System.IO.Path]::IsPathRooted($RelativeOrAbsolute)) {
        return $RelativeOrAbsolute
    }
    return Join-Path $RepoRoot $RelativeOrAbsolute
}

function Format-MB {
    param([int64]$Bytes)
    return [math]::Round($Bytes / 1048576.0, 3)
}

function Get-PeSections {
    param([string]$FilePath)

    $targetSections = @(".text", ".rdata", ".xdata", ".pdata", ".rsrc")
    $result = [ordered]@{}
    foreach ($name in $targetSections) {
        $result[$name] = [ordered]@{
            raw_bytes     = [int64]0
            raw_mb        = [double]0.0
            virtual_bytes = [int64]0
            present       = $false
        }
    }
    $allSections = @()
    $otherRawBytes = [int64]0

    if (-not (Test-Path -LiteralPath $FilePath)) {
        return [ordered]@{
            parsed          = $false
            sections        = $result
            other_raw_bytes = [int64]0
            all_sections    = $allSections
        }
    }

    $fs = $null
    $br = $null
    try {
        $fs = [System.IO.File]::OpenRead($FilePath)
        $br = New-Object System.IO.BinaryReader($fs)

        if ($fs.Length -lt 64) {
            throw "File too small to be a valid PE binary."
        }

        $mz = $br.ReadUInt16()
        if ($mz -ne 0x5A4D) {
            throw "Missing MZ signature."
        }

        [void]$fs.Seek(0x3C, [System.IO.SeekOrigin]::Begin)
        $peOffset = $br.ReadUInt32()
        [void]$fs.Seek([int64]$peOffset, [System.IO.SeekOrigin]::Begin)

        $peSig = $br.ReadUInt32()
        if ($peSig -ne 0x00004550) {
            throw "Missing PE signature."
        }

        [void]$br.ReadUInt16() # Machine
        $numSections = $br.ReadUInt16()
        [void]$br.ReadUInt32() # TimeDateStamp
        [void]$br.ReadUInt32() # PointerToSymbolTable
        [void]$br.ReadUInt32() # NumberOfSymbols
        $sizeOfOptionalHeader = $br.ReadUInt16()
        [void]$br.ReadUInt16() # Characteristics

        [void]$fs.Seek([int64]$sizeOfOptionalHeader, [System.IO.SeekOrigin]::Current)

        for ($i = 0; $i -lt $numSections; $i++) {
            $nameBytes = $br.ReadBytes(8)
            $secName = ([System.Text.Encoding]::ASCII.GetString($nameBytes)).TrimEnd([char]0)
            $virtualSize = [int64]$br.ReadUInt32()
            [void]$br.ReadUInt32() # VirtualAddress
            $sizeOfRawData = [int64]$br.ReadUInt32()
            [void]$br.ReadUInt32() # PointerToRawData
            [void]$fs.Seek(16, [System.IO.SeekOrigin]::Current)

            $secInfo = [ordered]@{
                name          = $secName
                raw_bytes     = $sizeOfRawData
                raw_mb        = Format-MB -Bytes $sizeOfRawData
                virtual_bytes = $virtualSize
            }
            $allSections += $secInfo

            if ($result.Contains($secName)) {
                $result[$secName] = [ordered]@{
                    raw_bytes     = $sizeOfRawData
                    raw_mb        = Format-MB -Bytes $sizeOfRawData
                    virtual_bytes = $virtualSize
                    present       = $true
                }
            } else {
                $otherRawBytes += $sizeOfRawData
            }
        }

        return [ordered]@{
            parsed          = $true
            sections        = $result
            other_raw_bytes = $otherRawBytes
            all_sections    = $allSections
        }
    }
    finally {
        if ($null -ne $br) { $br.Dispose() }
        if ($null -ne $fs) { $fs.Dispose() }
    }
}

function Get-FileEntry {
    param(
        [string]$Label,
        [string]$Path
    )
    $full = Resolve-RepoPath -RelativeOrAbsolute $Path
    if (Test-Path -LiteralPath $full) {
        $item = Get-Item -LiteralPath $full
        $len = [int64]$item.Length
        return [ordered]@{
            label  = $Label
            path   = $Path
            exists = $true
            bytes  = $len
            mb     = Format-MB -Bytes $len
        }
    }
    return [ordered]@{
        label  = $Label
        path   = $Path
        exists = $false
        bytes  = [int64]0
        mb     = [double]0.0
    }
}

function Invoke-LiveAppSample {
    param(
        [string]$ExeFullPath,
        [int]$SampleDurationSec
    )

    if (-not (Test-Path -LiteralPath $ExeFullPath)) {
        return [ordered]@{
            ran     = $false
            error   = "Executable not found: $ExeFullPath"
        }
    }

    if ($SampleDurationSec -lt 1) {
        $SampleDurationSec = 1
    }

    $outTemp = [System.IO.Path]::GetTempFileName()
    $errTemp = [System.IO.Path]::GetTempFileName()

    $hadPerf = Test-Path Env:TINYTUBE_PERF
    $oldPerf = $env:TINYTUBE_PERF
    $hadTiming = Test-Path Env:TINYTUBE_PLAYBACK_TIMING
    $oldTiming = $env:TINYTUBE_PLAYBACK_TIMING

    $proc = $null
    $wsSamplesMb = New-Object System.Collections.Generic.List[double]
    $cpuSamplesPct = New-Object System.Collections.Generic.List[double]
    $cpuCount = [double][Environment]::ProcessorCount

    try {
        $env:TINYTUBE_PERF = "1"
        $env:TINYTUBE_PLAYBACK_TIMING = "1"

        $proc = Start-Process -FilePath $ExeFullPath `
            -WorkingDirectory (Split-Path -Parent $ExeFullPath) `
            -RedirectStandardOutput $outTemp `
            -RedirectStandardError $errTemp `
            -PassThru

        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $prevWallSec = 0.0
        $prevCpuSec = 0.0

        while ($sw.Elapsed.TotalSeconds -lt $SampleDurationSec) {
            Start-Sleep -Milliseconds 500
            if ($proc.HasExited) {
                break
            }
            $proc.Refresh()
            $nowWallSec = $sw.Elapsed.TotalSeconds
            $nowCpuSec = $proc.TotalProcessorTime.TotalSeconds
            $wsMb = [math]::Round($proc.WorkingSet64 / 1048576.0, 2)
            $wsSamplesMb.Add($wsMb)

            $dtWall = $nowWallSec - $prevWallSec
            if ($dtWall -gt 0.05) {
                $dtCpu = $nowCpuSec - $prevCpuSec
                $pct = ($dtCpu / ($dtWall * $cpuCount)) * 100.0
                if ($pct -lt 0.0) { $pct = 0.0 }
                $cpuSamplesPct.Add([math]::Round($pct, 2))
            }
            $prevWallSec = $nowWallSec
            $prevCpuSec = $nowCpuSec
        }

        if (-not $proc.HasExited) {
            [void]$proc.CloseMainWindow()
            if (-not $proc.WaitForExit(1500)) {
                $proc.Kill()
                $proc.WaitForExit()
            }
        }
    }
    finally {
        if ($hadPerf) { $env:TINYTUBE_PERF = $oldPerf } else { Remove-Item Env:TINYTUBE_PERF -ErrorAction SilentlyContinue }
        if ($hadTiming) { $env:TINYTUBE_PLAYBACK_TIMING = $oldTiming } else { Remove-Item Env:TINYTUBE_PLAYBACK_TIMING -ErrorAction SilentlyContinue }
    }

    $stderrLines = @()
    if (Test-Path -LiteralPath $errTemp) {
        $stderrLines = [System.IO.File]::ReadAllLines($errTemp)
    }

    Remove-Item -LiteralPath $outTemp -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $errTemp -Force -ErrorAction SilentlyContinue

    $startupLines = [string[]]@($stderrLines | Where-Object { $_ -match '^\[startup\]' })
    $metricLines = [string[]]@($stderrLines | Where-Object { $_ -match '^\[metric\]' })
    $perfLines = [string[]]@($stderrLines | Where-Object { $_ -match '^\[perf\]' })

    $wsAvg = 0.0
    $wsMax = 0.0
    if ($wsSamplesMb.Count -gt 0) {
        $wsStats = $wsSamplesMb | Measure-Object -Average -Maximum
        $wsAvg = [math]::Round($wsStats.Average, 2)
        $wsMax = [math]::Round($wsStats.Maximum, 2)
    }

    $cpuAvg = 0.0
    $cpuMax = 0.0
    if ($cpuSamplesPct.Count -gt 0) {
        $cpuStats = $cpuSamplesPct | Measure-Object -Average -Maximum
        $cpuAvg = [math]::Round($cpuStats.Average, 2)
        $cpuMax = [math]::Round($cpuStats.Maximum, 2)
    }

    return [ordered]@{
        ran            = $true
        duration_sec   = $SampleDurationSec
        sample_count   = $wsSamplesMb.Count
        working_set_mb = [ordered]@{
            avg = $wsAvg
            max = $wsMax
        }
        cpu_percent    = [ordered]@{
            avg = $cpuAvg
            max = $cpuMax
        }
        startup_logs   = $startupLines
        metric_logs    = $metricLines
        perf_logs      = $perfLines
    }
}

$exeEntry = Get-FileEntry -Label "tinytube.exe" -Path $ExePath
$mpvEntry = Get-FileEntry -Label "libmpv-2.dll" -Path $MpvDllPath
$vulkanEntry = Get-FileEntry -Label "vulkan-1.dll" -Path $VulkanDllPath

$exeFullPath = Resolve-RepoPath -RelativeOrAbsolute $ExePath
$peInfo = Get-PeSections -FilePath $exeFullPath

$packageFiles = @($exeEntry, $mpvEntry)
if ($vulkanEntry.exists) {
    $packageFiles += $vulkanEntry
}

$totalBytes = [int64]0
foreach ($f in $packageFiles) {
    $totalBytes += [int64]$f.bytes
}

$totalMb = Format-MB -Bytes $totalBytes
$budgetMb = Format-MB -Bytes $BudgetBytes
$deltaBytes = $totalBytes - $BudgetBytes
$status = if ($totalBytes -lt $BudgetBytes) { "PASS" } else { "OVER BUDGET" }

$runtimeReport = $null
if ($RunApp) {
    $runtimeReport = Invoke-LiveAppSample -ExeFullPath $exeFullPath -SampleDurationSec $DurationSec
}

$report = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    budget_bytes  = $BudgetBytes
    budget_mb     = $budgetMb
    total_bytes   = $totalBytes
    total_mb      = $totalMb
    delta_bytes   = $deltaBytes
    status        = $status
    files         = $packageFiles
    pe_sections   = $peInfo.sections
    other_pe_raw_bytes = $peInfo.other_raw_bytes
    runtime       = $runtimeReport
}

Write-Output "## TinyTube Size & Performance Budget Report"
Write-Output ""
Write-Output "| Artifact | Path | Exists | Size (bytes) | Size (MB) |"
Write-Output "| :--- | :--- | :---: | ---: | ---: |"
foreach ($f in @($exeEntry, $mpvEntry, $vulkanEntry)) {
    $exStr = if ($f.exists) { "yes" } else { "no" }
    Write-Output ("| {0} | ``{1}`` | {2} | {3:N0} | {4:N3} |" -f $f.label, $f.path, $exStr, $f.bytes, $f.mb)
}
Write-Output ("| **Total Package** | — | — | **{0:N0}** | **{1:N3}** |" -f $totalBytes, $totalMb)
Write-Output ("| **Budget Limit** | — | — | **{0:N0}** | **{1:N3}** |" -f $BudgetBytes, $budgetMb)
Write-Output ("| **Status** | **{0}** | — | **{1:+#,0;-#,0;0}** | **{2:+0.000;-0.000;0.000}** |" -f $status, $deltaBytes, (Format-MB -Bytes $deltaBytes))

Write-Output ""
Write-Output "### PE Section Breakdown (``tinytube.exe``)"
Write-Output ""
Write-Output "| Section | Raw Size (bytes) | Raw Size (MB) | Virtual Size (bytes) |"
Write-Output "| :--- | ---: | ---: | ---: |"
foreach ($secKey in $peInfo.sections.Keys) {
    $s = $peInfo.sections[$secKey]
    Write-Output ("| ``{0}`` | {1:N0} | {2:N3} | {3:N0} |" -f $secKey, $s.raw_bytes, $s.raw_mb, $s.virtual_bytes)
}
Write-Output ("| ``other sections`` | {0:N0} | {1:N3} | — |" -f $peInfo.other_raw_bytes, (Format-MB -Bytes $peInfo.other_raw_bytes))

if ($null -ne $runtimeReport) {
    Write-Output ""
    Write-Output "### Live Runtime Sample (-RunApp, ${DurationSec}s)"
    Write-Output ""
    if ($runtimeReport.ran) {
        Write-Output "| Metric | Average | Max | Samples |"
        Write-Output "| :--- | ---: | ---: | ---: |"
        Write-Output ("| Working Set RAM (MB) | {0:N2} | {1:N2} | {2} |" -f $runtimeReport.working_set_mb.avg, $runtimeReport.working_set_mb.max, $runtimeReport.sample_count)
        Write-Output ("| CPU Usage (%) | {0:N2} | {1:N2} | {2} |" -f $runtimeReport.cpu_percent.avg, $runtimeReport.cpu_percent.max, $runtimeReport.sample_count)
        if ($runtimeReport.startup_logs.Count -gt 0) {
            Write-Output ""
            Write-Output "**Startup timings:**"
            foreach ($line in $runtimeReport.startup_logs) {
                Write-Output "  $line"
            }
        }
        if ($runtimeReport.metric_logs.Count -gt 0) {
            Write-Output ""
            Write-Output "**Metric timings:**"
            foreach ($line in $runtimeReport.metric_logs) {
                Write-Output "  $line"
            }
        }
    } else {
        Write-Output ("Runtime sample failed: {0}" -f $runtimeReport.error)
    }
}

Write-Output ""
Write-Output "### JSON"
Write-Output '```json'
Write-Output ($report | ConvertTo-Json -Depth 6)
Write-Output '```'
