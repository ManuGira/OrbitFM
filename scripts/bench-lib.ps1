# Pure statistics, comparison, CSV, and history helpers for scripts/bench.ps1.
# Dot-sourced by bench.ps1 and test-bench-scripts.ps1. No external modules.
# All numeric formatting/parsing uses InvariantCulture so French or other
# comma-decimal locales cannot corrupt CSV values or Markdown tables.

function Resolve-BenchTargetRoot {
    param(
        [string]$TargetDirParam,
        [string]$EnvCargoTargetDir,
        [string]$RepoRoot
    )
    $root = $TargetDirParam
    if ([string]::IsNullOrWhiteSpace($root)) {
        if (-not [string]::IsNullOrWhiteSpace($EnvCargoTargetDir)) {
            $root = Join-Path $EnvCargoTargetDir 'bench-targets'
        } else {
            $root = Join-Path $RepoRoot 'target\bench-targets'
        }
    }
    return [System.IO.Path]::GetFullPath($root)
}

function Get-BenchSideTargetDir {
    param([string]$TargetRoot, [string]$Side)
    if ($Side -ne 'base' -and $Side -ne 'candidate') {
        throw "Invalid benchmark target side '$Side'; expected 'base' or 'candidate'."
    }
    return [System.IO.Path]::GetFullPath((Join-Path $TargetRoot $Side))
}

function Test-BenchPathUnderRoot {
    param([string]$Path, [string]$Root)
    if ([string]::IsNullOrWhiteSpace($Path) -or [string]::IsNullOrWhiteSpace($Root)) {
        return $false
    }
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    $fullRoot = [System.IO.Path]::GetFullPath($Root)
    if ($fullPath.Equals($fullRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        return $false
    }
    $rootTrimmed = $fullRoot.TrimEnd([char[]]@(
        [System.IO.Path]::DirectorySeparatorChar,
        [System.IO.Path]::AltDirectorySeparatorChar
    ))
    if ($rootTrimmed.Length -eq 0) {
        $rootTrimmed = [string][System.IO.Path]::DirectorySeparatorChar
    }
    $rootPrefix = $rootTrimmed + [System.IO.Path]::DirectorySeparatorChar
    return $fullPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)
}

# Decides whether the plain (non-git-worktree) base source snapshot must be
# re-extracted. Skipping extraction when nothing changed preserves source
# mtimes so Cargo treats the snapshot as unchanged.
function Test-BenchSnapshotNeedsExtract {
    param([string]$StoredKey, [string]$DesiredKey, [bool]$CargoTomlExists)
    if (-not $CargoTomlExists) { return $true }
    if ([string]::IsNullOrEmpty($StoredKey)) { return $true }
    return ($StoredKey -ne $DesiredKey)
}

function Format-BenchNumber {
    param(
        [double]$Value,
        [string]$Format = '0.##'
    )
    return $Value.ToString($Format, [System.Globalization.CultureInfo]::InvariantCulture)
}

function Get-BenchPercentile {
    param(
        [double[]]$Values,
        [ValidateRange(0.0, 1.0)][double]$P
    )
    if ($null -eq $Values -or $Values.Count -eq 0) { return [double]0.0 }
    $sorted = [double[]]$Values.Clone()
    [Array]::Sort($sorted)
    if ($sorted.Length -eq 1) { return [double]$sorted[0] }
    $position = $P * ($sorted.Length - 1)
    $lower = [int][Math]::Floor($position)
    $upper = [Math]::Min($lower + 1, $sorted.Length - 1)
    $fraction = $position - $lower
    return [double]($sorted[$lower] + ($sorted[$upper] - $sorted[$lower]) * $fraction)
}

function Get-BenchMedian {
    param([double[]]$Values)
    return (Get-BenchPercentile -Values $Values -P 0.5)
}

function Get-BenchStats {
    param([double[]]$Values)
    if ($null -eq $Values -or $Values.Count -eq 0) {
        return [pscustomobject]@{ Count = 0; Min = 0.0; Max = 0.0; Mean = 0.0; Median = 0.0; Q1 = 0.0; Q3 = 0.0; Iqr = 0.0 }
    }
    $sorted = [double[]]$Values.Clone()
    [Array]::Sort($sorted)
    $sum = 0.0
    foreach ($v in $sorted) { $sum += $v }
    $q1 = Get-BenchPercentile -Values $sorted -P 0.25
    $q3 = Get-BenchPercentile -Values $sorted -P 0.75
    return [pscustomobject]@{
        Count  = $sorted.Length
        Min    = $sorted[0]
        Max    = $sorted[$sorted.Length - 1]
        Mean   = $sum / $sorted.Length
        Median = Get-BenchPercentile -Values $sorted -P 0.5
        Q1     = $q1
        Q3     = $q3
        Iqr    = ($q3 - $q1)
    }
}

function Read-BenchCsvMap {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        throw "Benchmark CSV not found: $Path"
    }
    $rows = @(Import-Csv -LiteralPath $Path -Delimiter ',')
    $table = [ordered]@{}
    foreach ($row in $rows) {
        if ($null -eq $row.PSObject.Properties['scenario'] -or $null -eq $row.PSObject.Properties['metric'] -or $null -eq $row.PSObject.Properties['value']) {
            throw "CSV $Path is missing required scenario,metric,value columns"
        }
        $s = [string]$row.scenario
        $m = [string]$row.metric
        if (-not $table.Contains($s)) { $table[$s] = @{} }
        $table[$s][$m] = [string]$row.value
    }
    return $table
}

function Get-BenchNumeric {
    param($Table, [string]$Scenario, [string]$Metric)
    if (-not $Table.Contains($Scenario)) { return $null }
    $inner = $Table[$Scenario]
    if (-not $inner.ContainsKey($Metric)) { return $null }
    $raw = [string]$inner[$Metric]
    $num = [double]0
    $ok = [double]::TryParse($raw, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$num)
    if (-not $ok) { return $null }
    return $num
}

function Get-BenchText {
    param($Table, [string]$Scenario, [string]$Metric)
    if (-not $Table.Contains($Scenario)) { return $null }
    if (-not $Table[$Scenario].ContainsKey($Metric)) { return $null }
    return [string]$Table[$Scenario][$Metric]
}

function Get-BenchScenarioNames {
    param($Table)
    $names = @()
    foreach ($key in $Table.Keys) {
        if ($key -ne 'meta' -and $key -ne 'global') { $names += [string]$key }
    }
    return $names
}

# Compares paired runs (BaseValues[i] and HeadValues[i] measured as a pair).
# Verdicts:
#   Improved     median paired delta < -limit
#   Regressed    median paired delta > +limit
#   Inconclusive |median paired delta| > ThresholdPct, but within noise band
#   Unchanged    within relative threshold
function Compare-BenchPairs {
    param(
        [double[]]$BaseValues,
        [double[]]$HeadValues,
        [double]$ThresholdPct = 5.0,
        [double]$NoiseFloorPct = 2.0
    )
    if ($null -eq $BaseValues -or $null -eq $HeadValues) { throw 'BaseValues and HeadValues must be provided' }
    if ($BaseValues.Count -ne $HeadValues.Count) { throw "Pair count mismatch: base $($BaseValues.Count), head $($HeadValues.Count)" }
    if ($BaseValues.Count -eq 0) { throw 'Cannot compare zero pairs' }

    $deltas = [System.Collections.Generic.List[double]]::new()
    for ($i = 0; $i -lt $BaseValues.Count; $i++) {
        $b = [double]$BaseValues[$i]
        $h = [double]$HeadValues[$i]
        if ([Math]::Abs($b) -lt 1e-9) {
            if ([Math]::Abs($h) -lt 1e-9) { continue }
            # Non-zero head vs near-zero base: treat direction via large sentinel delta.
            $sign = 1.0
            if ($h -lt 0) { $sign = -1.0 }
            $deltas.Add($sign * 1000.0)
        } else {
            $deltas.Add(($h - $b) / $b * 100.0)
        }
    }

    $baseMedian = Get-BenchMedian $BaseValues
    $headMedian = Get-BenchMedian $HeadValues
    $overallDelta = 0.0
    if ([Math]::Abs($baseMedian) -gt 1e-9) { $overallDelta = ($headMedian - $baseMedian) / $baseMedian * 100.0 }

    if ($deltas.Count -eq 0) {
        return [pscustomobject]@{
            BaseMedian            = $baseMedian
            HeadMedian            = $headMedian
            MedianPairedDeltaPct  = 0.0
            OverallDeltaPct       = 0.0
            NoiseBandPct          = $NoiseFloorPct
            EffectiveThresholdPct = $ThresholdPct
            Verdict               = 'Unchanged'
        }
    }

    $d = $deltas.ToArray()
    $stats = Get-BenchStats $d
    $medianDelta = $stats.Median
    $noiseBand = [Math]::Max($NoiseFloorPct, ($stats.Iqr / 2.0))
    $limit = [Math]::Max($ThresholdPct, $noiseBand)

    if ($medianDelta -gt $limit) {
        $verdict = 'Regressed'
    } elseif ($medianDelta -lt -$limit) {
        $verdict = 'Improved'
    } elseif ([Math]::Abs($medianDelta) -gt $ThresholdPct) {
        $verdict = 'Inconclusive'
    } else {
        $verdict = 'Unchanged'
    }

    return [pscustomobject]@{
        BaseMedian            = $baseMedian
        HeadMedian            = $headMedian
        MedianPairedDeltaPct  = $medianDelta
        OverallDeltaPct       = $overallDelta
        NoiseBandPct          = $noiseBand
        EffectiveThresholdPct = $limit
        Verdict               = $verdict
    }
}

# Zero-allocation budget on the audio thread (values < 0 mean "not measured").
function Compare-BenchAllocations {
    param([double[]]$BaseValues, [double[]]$HeadValues)
    $baseNums = @($BaseValues | Where-Object { $_ -ge 0 })
    $headNums = @($HeadValues | Where-Object { $_ -ge 0 })
    if ($baseNums.Count -eq 0 -or $headNums.Count -eq 0) {
        return [pscustomobject]@{ BaseMax = -1.0; HeadMax = -1.0; Verdict = 'NotMeasured' }
    }
    $baseMax = [double](($baseNums | Measure-Object -Maximum).Maximum)
    $headMax = [double](($headNums | Measure-Object -Maximum).Maximum)
    if ($headMax -gt 0 -and $baseMax -le 0) { $verdict = 'Regressed' }
    elseif ($headMax -gt 0 -and $headMax -gt $baseMax) { $verdict = 'Regressed' }
    elseif ($headMax -eq 0 -and $baseMax -gt 0) { $verdict = 'Improved' }
    else { $verdict = 'Unchanged' }
    return [pscustomobject]@{ BaseMax = $baseMax; HeadMax = $headMax; Verdict = $verdict }
}

function Compare-BenchMemory {
    param([double[]]$BaseValues, [double[]]$HeadValues, [double]$ToleranceBytes = 256.0)
    $baseMedian = Get-BenchMedian $BaseValues
    $headMedian = Get-BenchMedian $HeadValues
    if ($baseMedian -lt 0 -or $headMedian -lt 0) {
        return [pscustomobject]@{ BaseMedian = -1.0; HeadMedian = -1.0; DeltaBytes = 0.0; DeltaPct = 0.0; Verdict = 'NotMeasured' }
    }
    $deltaBytes = $headMedian - $baseMedian
    $deltaPct = 0.0
    if ($baseMedian -gt 0) { $deltaPct = $deltaBytes / $baseMedian * 100.0 }
    if ($deltaBytes -gt $ToleranceBytes) { $verdict = 'MemoryIncreased' }
    elseif ($deltaBytes -lt -$ToleranceBytes) { $verdict = 'MemoryDecreased' }
    else { $verdict = 'Unchanged' }
    return [pscustomobject]@{
        BaseMedian = $baseMedian
        HeadMedian = $headMedian
        DeltaBytes = $deltaBytes
        DeltaPct   = $deltaPct
        Verdict    = $verdict
    }
}

function Get-BenchNumbersForMetric {
    param([array]$Tables, [string]$Scenario, [string]$Metric)
    $list = [System.Collections.Generic.List[double]]::new()
    foreach ($t in $Tables) {
        $v = Get-BenchNumeric $t $Scenario $Metric
        if ($null -eq $v) { throw "Missing numeric metric $Metric for scenario $Scenario" }
        $list.Add([double]$v)
    }
    return $list.ToArray()
}

# Compares arrays of per-run CSV maps (one map per pair index).
function Build-BenchComparisonSummary {
    param(
        [array]$BaseTables,
        [array]$HeadTables,
        [double]$ThresholdPct = 5.0,
        [double]$NoiseFloorPct = 2.0,
        [double]$MemoryToleranceBytes = 256.0
    )
    if ($BaseTables.Count -ne $HeadTables.Count -or $BaseTables.Count -eq 0) {
        throw "Base and Head table counts must match and be non-zero (got $($BaseTables.Count) and $($HeadTables.Count))"
    }

    $baseScenarios = @(Get-BenchScenarioNames $BaseTables[0])
    $headScenarios = @(Get-BenchScenarioNames $HeadTables[0])
    $skipped = [System.Collections.Generic.List[string]]::new()
    $comparable = [System.Collections.Generic.List[string]]::new()
    foreach ($s in $baseScenarios) {
        $presentEverywhere = $true
        foreach ($t in @($BaseTables + $HeadTables)) {
            if (-not $t.Contains($s)) { $presentEverywhere = $false; break }
        }
        if ($presentEverywhere) { $comparable.Add($s) } else { $skipped.Add($s) }
    }
    foreach ($s in $headScenarios) {
        if (-not $baseScenarios.Contains($s)) { $skipped.Add($s) }
    }

    $scenarioRows = [System.Collections.Generic.List[object]]::new()
    $anyAllocRegression = $false
    $anyCpuRegression = $false
    foreach ($s in $comparable) {
        $cpu = Compare-BenchPairs `
            -BaseValues (Get-BenchNumbersForMetric $BaseTables $s 'core_pct_median') `
            -HeadValues (Get-BenchNumbersForMetric $HeadTables $s 'core_pct_median') `
            -ThresholdPct $ThresholdPct -NoiseFloorPct $NoiseFloorPct
        $p99 = Compare-BenchPairs `
            -BaseValues (Get-BenchNumbersForMetric $BaseTables $s 'block_us_p99') `
            -HeadValues (Get-BenchNumbersForMetric $HeadTables $s 'block_us_p99') `
            -ThresholdPct $ThresholdPct -NoiseFloorPct $NoiseFloorPct
        $allocCount = Compare-BenchAllocations `
            -BaseValues (Get-BenchNumbersForMetric $BaseTables $s 'process_alloc_count') `
            -HeadValues (Get-BenchNumbersForMetric $HeadTables $s 'process_alloc_count')
        $allocBytes = Compare-BenchAllocations `
            -BaseValues (Get-BenchNumbersForMetric $BaseTables $s 'process_alloc_bytes') `
            -HeadValues (Get-BenchNumbersForMetric $HeadTables $s 'process_alloc_bytes')

        $verdict = $cpu.Verdict
        if ($allocCount.Verdict -eq 'Regressed' -or $allocBytes.Verdict -eq 'Regressed') {
            $verdict = 'Regressed'
        }
        if ($verdict -eq 'Regressed') { $anyCpuRegression = $true }
        if ($allocCount.Verdict -eq 'Regressed' -or $allocBytes.Verdict -eq 'Regressed') { $anyAllocRegression = $true }

        $allocText = 'n/a'
        if ($allocCount.Verdict -ne 'NotMeasured') {
            $allocText = "$(Format-BenchNumber $allocCount.HeadMax '0') calls"
        }

        $scenarioRows.Add([pscustomobject]@{
            Scenario           = $s
            BaseCorePct        = $cpu.BaseMedian
            HeadCorePct        = $cpu.HeadMedian
            PairedDeltaPct     = $cpu.MedianPairedDeltaPct
            BaseP99Us          = $p99.BaseMedian
            HeadP99Us          = $p99.HeadMedian
            BaseAllocMax       = $allocCount.BaseMax
            HeadAllocMax       = $allocCount.HeadMax
            HeadAllocText      = $allocText
            CpuVerdict         = $cpu.Verdict
            Verdict            = $verdict
        })
    }

    $memoryRows = [System.Collections.Generic.List[object]]::new()
    $anyMemoryChange = $false
    foreach ($metric in @('heap_bytes_per_instance', 'size_of_params_bytes', 'size_of_engine_bytes', 'size_of_plugin_struct_bytes')) {
        $baseValues = [System.Collections.Generic.List[double]]::new()
        $headValues = [System.Collections.Generic.List[double]]::new()
        $haveValues = $true
        foreach ($t in $BaseTables) {
            $v = Get-BenchNumeric $t 'global' $metric
            if ($null -eq $v) { $haveValues = $false; break }
            $baseValues.Add([double]$v)
        }
        foreach ($t in $HeadTables) {
            $v = Get-BenchNumeric $t 'global' $metric
            if ($null -eq $v) { $haveValues = $false; break }
            $headValues.Add([double]$v)
        }
        if (-not $haveValues) { continue }
        $m = Compare-BenchMemory -BaseValues $baseValues.ToArray() -HeadValues $headValues.ToArray() -ToleranceBytes $MemoryToleranceBytes
        if ($m.Verdict -ne 'Unchanged' -and $m.Verdict -ne 'NotMeasured') { $anyMemoryChange = $true }
        $memoryRows.Add([pscustomobject]@{
            Metric     = $metric
            BaseValue  = $m.BaseMedian
            HeadValue  = $m.HeadMedian
            DeltaBytes = $m.DeltaBytes
            Verdict    = $m.Verdict
        })
    }

    return [pscustomobject]@{
        Scenarios         = $scenarioRows.ToArray()
        Memory            = $memoryRows.ToArray()
        SkippedScenarios  = $skipped.ToArray()
        AnyCpuRegression  = $anyCpuRegression
        AnyAllocRegression = $anyAllocRegression
        AnyMemoryChange   = $anyMemoryChange
    }
}

function Format-BenchQuickMarkdown {
    param(
        $Table,
        [string]$Label,
        [string]$RustcVersion,
        [string]$TargetCpu
    )
    $sb = [System.Text.StringBuilder]::new()
    [void]$sb.AppendLine('### perf-bench quick report')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("- Run: $Label")
    [void]$sb.AppendLine("- Environment: $RustcVersion, target-cpu $TargetCpu (48 kHz stereo)")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Scenario | Core % (med) | ns/sample (med) | Block p50 us | Block p99 us (budget) | Deadline miss % | Process alloc | Pitch span st |')
    [void]$sb.AppendLine('|---|---:|---:|---:|---:|---:|---:|---:|')
    foreach ($s in (Get-BenchScenarioNames $Table)) {
        $allocText = 'n/a'
        $ac = Get-BenchNumeric $Table $s 'process_alloc_count'
        $ab = Get-BenchNumeric $Table $s 'process_alloc_bytes'
        if ($null -ne $ac -and $ac -ge 0) {
            $allocText = "$(Format-BenchNumber $ac '0') / $(Format-BenchNumber $ab '0') B"
        }
        $budget = Get-BenchNumeric $Table $s 'block_budget_us'
        $line = '| {0} | {1}% | {2} | {3} | {4} ({5}) | {6}% | {7} | {8} |' -f `
            $s,
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'core_pct_median') '0.###'),
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'ns_per_sample_median') '0.#'),
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'block_us_p50') '0.##'),
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'block_us_p99') '0.##'),
            (Format-BenchNumber $budget '0'),
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'deadline_miss_pct') '0.##'),
            $allocText,
            (Format-BenchNumber (Get-BenchNumeric $Table $s 'pitch_span_st') '0.##')
        [void]$sb.AppendLine($line)
    }
    $heap = Get-BenchNumeric $Table 'global' 'heap_bytes_per_instance'
    $heapText = 'n/a (rt-paranoid)'
    if ($null -ne $heap -and $heap -ge 0) { $heapText = "$(Format-BenchNumber $heap '0') B ($(Format-BenchNumber ($heap / 1024.0) '0.0') KiB)" }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("Heap per instance: $heapText. Struct sizes (params / engine / wrapper): $(Format-BenchNumber (Get-BenchNumeric $Table 'global' 'size_of_params_bytes') '0') / $(Format-BenchNumber (Get-BenchNumeric $Table 'global' 'size_of_engine_bytes') '0') / $(Format-BenchNumber (Get-BenchNumeric $Table 'global' 'size_of_plugin_struct_bytes') '0') B.")
    return $sb.ToString()
}

function ConvertTo-ProcessArgument {
    param([string]$Arg)
    if ($Arg.Contains('"')) { throw "Argument contains unsupported quote character: $Arg" }
    if ($Arg -match '\s') { return '"' + $Arg + '"' }
    return $Arg
}

# Built-in Windows high-performance power plan and power-mode overlay GUIDs.
# GUID matching works across localized Windows display names.
$script:BenchHighPerformancePowerPlanGuids = @(
    '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c', # High performance
    'e9a42b02-d5df-448d-aa00-03f14749eb61'  # Ultimate Performance
)
$script:BenchHighPerformancePowerOverlayGuids = @(
    'ded574b5-45a0-4f42-8737-46345c09c238', # Best performance (Max Performance Overlay)
    '3af9b8d9-7c97-431d-ad78-34a8bfea439f'  # High Performance Overlay
)

function Test-BenchHighPerformancePowerMode {
    param(
        [string]$PowerScheme,
        [string]$OverlayGuid
    )
    if ([string]::IsNullOrWhiteSpace($PowerScheme) -and [string]::IsNullOrWhiteSpace($OverlayGuid)) {
        return $false
    }
    if ($PowerScheme -match '(?i)high performance|ultimate|best performance') { return $true }
    $schemeGuidPattern = ($script:BenchHighPerformancePowerPlanGuids | ForEach-Object { [regex]::Escape($_) }) -join '|'
    if ($PowerScheme -match "(?i)$schemeGuidPattern") { return $true }
    $normalizedOverlay = $OverlayGuid.Trim().ToLowerInvariant()
    return ($script:BenchHighPerformancePowerOverlayGuids -contains $normalizedOverlay)
}

function Get-BenchPowerOverlayLabel {
    param([string]$OverlayGuid)
    switch ($OverlayGuid.Trim().ToLowerInvariant()) {
        'ded574b5-45a0-4f42-8737-46345c09c238' { return 'Best performance' }
        '3af9b8d9-7c97-431d-ad78-34a8bfea439f' { return 'High performance' }
        '961cc777-2547-4f9d-8174-7d86181b8a7a' { return 'Best power efficiency' }
        '00000000-0000-0000-0000-000000000000' { return 'Balanced' }
        default { return '' }
    }
}

# Runs a native executable with no console window and drains stdout/stderr
# asynchronously (so full pipes never deadlock). Returns exit code and text
# without throwing on non-zero exit, avoiding PS 5.1 stderr->ErrorRecord traps.
function Invoke-NativeProcess {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory = (Get-Location).Path,
        [hashtable]$EnvironmentOverrides = @{},
        [Nullable[long]]$AffinityMask = $null,
        [bool]$HighPriority = $false,
        [int]$TimeoutSeconds = 600
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    if ($Arguments.Count -gt 0) {
        $quoted = foreach ($a in $Arguments) { ConvertTo-ProcessArgument $a }
        $psi.Arguments = ($quoted -join ' ')
    }
    foreach ($key in $EnvironmentOverrides.Keys) {
        $psi.EnvironmentVariables[[string]$key] = [string]$EnvironmentOverrides[$key]
    }

    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $psi
    try {
        [void]$p.Start()
        try {
            if ($null -ne $AffinityMask) { $p.ProcessorAffinity = [IntPtr]$AffinityMask }
            if ($HighPriority) { $p.PriorityClass = [System.Diagnostics.ProcessPriorityClass]::High }
        } catch {
            Write-Warning "Could not apply affinity/priority to ${FilePath}: $($_.Exception.Message)"
        }

        $stdoutTask = $p.StandardOutput.ReadToEndAsync()
        $stderrTask = $p.StandardError.ReadToEndAsync()
        $exited = $p.WaitForExit($TimeoutSeconds * 1000)
        if (-not $exited) {
            try { $p.Kill() } catch { }
            $p.WaitForExit()
            throw "Process $FilePath timed out after $TimeoutSeconds seconds and was killed"
        }
        $stdout = $stdoutTask.GetAwaiter().GetResult()
        $stderr = $stderrTask.GetAwaiter().GetResult()
        $code = $p.ExitCode
        return [pscustomobject]@{ ExitCode = $code; StdOut = $stdout; StdErr = $stderr }
    } finally {
        $p.Dispose()
    }
}

function Format-BenchComparisonMarkdown {
    param(
        $Summary,
        [string]$BaseLabel,
        [string]$HeadLabel,
        [string]$RustcVersion,
        [string]$TargetCpu,
        [int]$CoreIndex,
        [int]$Pairs,
        [double]$ThresholdPct
    )
    $sb = [System.Text.StringBuilder]::new()
    [void]$sb.AppendLine('### Benchmark A/B comparison (interleaved, same machine & pinned core)')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("- Base: $BaseLabel")
    [void]$sb.AppendLine("- Candidate: $HeadLabel")
    [void]$sb.AppendLine("- Environment: $RustcVersion, target-cpu $TargetCpu, logical core $CoreIndex, $Pairs interleaved pairs (AB/BA counterbalanced)")
    [void]$sb.AppendLine("- Threshold: $(Format-BenchNumber $ThresholdPct '0.#')% relative paired-median threshold on core %, also compared against the noise band")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Scenario | Core % base | Core % cand | Paired Delta % | p99 us base | p99 us cand | Verdict |')
    [void]$sb.AppendLine('|---|---:|---:|---:|---:|---:|---|')
    foreach ($row in $Summary.Scenarios) {
        $deltaText = Format-BenchNumber $row.PairedDeltaPct '+0.##;-0.##;0.00'
        $line = '| {0} | {1} | {2} | {3}% | {4} | {5} | {6} |' -f `
            $row.Scenario,
            (Format-BenchNumber $row.BaseCorePct '0.###'),
            (Format-BenchNumber $row.HeadCorePct '0.###'),
            $deltaText,
            (Format-BenchNumber $row.BaseP99Us '0.##'),
            (Format-BenchNumber $row.HeadP99Us '0.##'),
            $row.Verdict
        [void]$sb.AppendLine($line)
    }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Memory comparison (median across runs):')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Metric | Base | Candidate | Delta (bytes) | Verdict |')
    [void]$sb.AppendLine('|---|---:|---:|---:|---|')
    foreach ($m in $Summary.Memory) {
        $deltaText = Format-BenchNumber $m.DeltaBytes '+0;-0;0'
        $line = '| {0} | {1} | {2} | {3} | {4} |' -f `
            $m.Metric,
            (Format-BenchNumber $m.BaseValue '0'),
            (Format-BenchNumber $m.HeadValue '0'),
            $deltaText,
            $m.Verdict
        [void]$sb.AppendLine($line)
    }
    if ($Summary.SkippedScenarios.Count -gt 0) {
        [void]$sb.AppendLine('')
        [void]$sb.AppendLine('Scenarios skipped because they were absent from some runs: ' + ($Summary.SkippedScenarios -join ', '))
    }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Verdicts: `Improved` / `Regressed` exceed both the relative threshold and the paired noise band; `Inconclusive` exceeds the relative threshold but is within the noise band; `Unchanged` is within the relative threshold. Note: CPU numbers from different rustc versions or machines are not comparable.')

    return $sb.ToString()
}

$script:BenchHistoryColumns = @(
    'recorded_at_utc', 'commit_sha', 'short_sha', 'branch', 'rustc',
    'target_cpu', 'core_index', 'scenario', 'metric', 'value'
)

# Converts one benchmark CSV map into ordered history rows ready for CSV append.
function New-BenchHistoryRows {
    param(
        $Table,
        [string]$RecordedAtUtc,
        [string]$CommitSha,
        [string]$Branch,
        [string]$Rustc,
        [string]$TargetCpu,
        [int]$CoreIndex
    )
    $shortSha = $CommitSha
    if ($shortSha.Length -gt 7) { $shortSha = $shortSha.Substring(0, 7) }
    $perScenarioMetrics = @('core_pct_median', 'ns_per_sample_median', 'block_us_p99', 'deadline_miss_pct', 'process_alloc_count')
    $globalMetrics = @('heap_bytes_per_instance', 'size_of_params_bytes', 'size_of_engine_bytes', 'size_of_plugin_struct_bytes')

    $rows = [System.Collections.Generic.List[object]]::new()
    foreach ($s in @((Get-BenchScenarioNames $Table) + @('global'))) {
        $metrics = $perScenarioMetrics
        if ($s -eq 'global') { $metrics = $globalMetrics }
        foreach ($m in $metrics) {
            $v = Get-BenchNumeric $Table $s $m
            if ($null -eq $v) { continue }
            $rows.Add([pscustomobject][ordered]@{
                recorded_at_utc = $RecordedAtUtc
                commit_sha      = $CommitSha
                short_sha       = $shortSha
                branch          = $Branch
                rustc           = $Rustc
                target_cpu      = $TargetCpu
                core_index      = [string]$CoreIndex
                scenario        = $s
                metric          = $m
                value           = (Format-BenchNumber ([double]$v) '0.######')
            })
        }
    }
    return $rows.ToArray()
}

function Add-BenchHistoryRecords {
    param(
        [Parameter(Mandatory = $true)][string]$HistoryFile,
        [Parameter(Mandatory = $true)][object[]]$Rows
    )
    if ($Rows.Count -eq 0) { return }
    $dir = Split-Path -Parent $HistoryFile
    if ($dir -and -not (Test-Path -LiteralPath $dir)) {
        [void](New-Item -ItemType Directory -Path $dir -Force)
    }
    if (Test-Path -LiteralPath $HistoryFile) {
        $existingLength = (Get-Item -LiteralPath $HistoryFile).Length
        if ($existingLength -gt 0) {
            # Inspect parsed property names/order rather than raw header text so
            # PS 5.1 all-quoted and PS 7 minimal-quoted headers both validate.
            $existing = @(Import-Csv -LiteralPath $HistoryFile -Delimiter ',')
            if ($existing.Count -gt 0) {
                $actualColumns = @($existing[0].PSObject.Properties.Name) -join ','
                $expectedColumns = $script:BenchHistoryColumns -join ','
                if ($actualColumns -ne $expectedColumns) {
                    throw "History CSV column mismatch in $HistoryFile (expected '$expectedColumns', found '$actualColumns')"
                }
            }
        }
    }
    Export-BenchCsv -Rows $Rows -Path $HistoryFile -Append
}

# PS 5.1 needs -NoTypeInformation to omit #TYPE header lines; PS 7.7+ warns that
# -NoTypeInformation is obsolete (no type info is already the default there).
function Export-BenchCsv {
    param(
        [object[]]$Rows,
        [string]$Path,
        [switch]$Append
    )
    if ($PSVersionTable.PSVersion.Major -ge 7) {
        if ($Append) { $Rows | Export-Csv -LiteralPath $Path -Delimiter ',' -Append -Encoding UTF8 }
        else { $Rows | Export-Csv -LiteralPath $Path -Delimiter ',' -Encoding UTF8 }
    } else {
        if ($Append) { $Rows | Export-Csv -LiteralPath $Path -Delimiter ',' -NoTypeInformation -Append -Encoding UTF8 }
        else { $Rows | Export-Csv -LiteralPath $Path -Delimiter ',' -NoTypeInformation -Encoding UTF8 }
    }
}

# Computes per-scenario step changes between consecutive recorded commits,
# filtered to the environment signature (rustc, target_cpu, core_index) of the
# latest row so toolchain/hardware changes are never reported as regressions.
function Get-BenchHistorySteps {
    param(
        [object[]]$Rows,
        [string]$Metric = 'core_pct_median',
        [double]$ThresholdPct = 5.0
    )
    if ($null -eq $Rows -or $Rows.Count -eq 0) { return @() }
    $metricRows = @($Rows | Where-Object { [string]$_.metric -eq $Metric })
    if ($metricRows.Count -eq 0) { return @() }

    $last = $metricRows[$metricRows.Count - 1]
    $envRustc = [string]$last.rustc
    $envCpu = [string]$last.target_cpu
    $envCore = [string]$last.core_index

    $filtered = @($metricRows | Where-Object {
        [string]$_.rustc -eq $envRustc -and [string]$_.target_cpu -eq $envCpu -and [string]$_.core_index -eq $envCore
    })

    $commitOrder = [System.Collections.Generic.List[string]]::new()
    $commitShort = @{}
    $commitValues = @{}
    foreach ($r in $filtered) {
        $sha = [string]$r.commit_sha
        if (-not $commitValues.ContainsKey($sha)) {
            $commitOrder.Add($sha)
            $commitShort[$sha] = [string]$r.short_sha
            $commitValues[$sha] = @{}
        }
        $val = [double]0
        if ([double]::TryParse([string]$r.value, [System.Globalization.NumberStyles]::Float, [System.Globalization.CultureInfo]::InvariantCulture, [ref]$val)) {
            $commitValues[$sha][[string]$r.scenario] = $val
        }
    }

    $scenarioOrder = [System.Collections.Generic.List[string]]::new()
    foreach ($r in $filtered) {
        $s = [string]$r.scenario
        if (-not $scenarioOrder.Contains($s)) { $scenarioOrder.Add($s) }
    }

    $steps = [System.Collections.Generic.List[object]]::new()
    foreach ($s in $scenarioOrder) {
        $series = [System.Collections.Generic.List[object]]::new()
        foreach ($sha in $commitOrder) {
            if ($commitValues[$sha].ContainsKey($s)) {
                $series.Add([pscustomobject]@{ Sha = $sha; Value = [double]$commitValues[$sha][$s] })
            }
        }
        for ($i = 1; $i -lt $series.Count; $i++) {
            $prev = $series[$i - 1]
            $curr = $series[$i]
            if ([Math]::Abs($prev.Value) -lt 1e-9) { continue }
            $deltaPct = ($curr.Value - $prev.Value) / $prev.Value * 100.0
            $steps.Add([pscustomobject]@{
                CommitSha       = $curr.Sha
                ShortSha        = $commitShort[$curr.Sha]
                PreviousShortSha = $commitShort[$prev.Sha]
                Scenario        = $s
                PreviousValue   = $prev.Value
                Value           = $curr.Value
                DeltaPct        = $deltaPct
                Jump            = ($deltaPct -gt $ThresholdPct)
            })
        }
    }
    return $steps.ToArray()
}

function Format-BenchHistoryMarkdown {
    param(
        [object[]]$Steps,
        [int]$CommitCount,
        [int]$ExcludedEnvironmentCount,
        [string]$Rustc,
        [string]$TargetCpu,
        [string]$CoreIndex,
        [double]$ThresholdPct
    )
    $sb = [System.Text.StringBuilder]::new()
    [void]$sb.AppendLine('### develop performance reference history')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("- Environment filter (matching latest recorded run): $Rustc, target-cpu $TargetCpu, logical core $CoreIndex")
    [void]$sb.AppendLine("- Matching commits in history window: $CommitCount ($ExcludedEnvironmentCount rows excluded due to differing toolchain/target-cpu/core)")
    [void]$sb.AppendLine("- Step-up threshold: > $(Format-BenchNumber $ThresholdPct '0.#')% between consecutive recorded runs of a scenario")
    [void]$sb.AppendLine('')

    if ($Steps.Count -eq 0) {
        [void]$sb.AppendLine('No step changes to compare yet (record at least two reference runs of the same environment).')
        return $sb.ToString()
    }

    [void]$sb.AppendLine('Step increases above threshold:')
    [void]$sb.AppendLine('')
    $jumps = @($Steps | Where-Object { $_.Jump } | Sort-Object -Property DeltaPct -Descending)
    if ($jumps.Count -eq 0) {
        [void]$sb.AppendLine('None in the recorded window.')
    } else {
        [void]$sb.AppendLine('| Commit | Previous | Scenario | Previous core % | Core % | Delta % |')
        [void]$sb.AppendLine('|---|---|---|---:|---:|---:|')
        foreach ($j in $jumps) {
            $line = '| {0} | {1} | {2} | {3} | {4} | {5}% |' -f `
                $j.ShortSha, $j.PreviousShortSha, $j.Scenario,
                (Format-BenchNumber $j.PreviousValue '0.###'),
                (Format-BenchNumber $j.Value '0.###'),
                (Format-BenchNumber $j.DeltaPct '+0.##;-0.##;0')
            [void]$sb.AppendLine($line)
        }
    }

    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Largest upward steps overall (top 10):')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Commit | Previous | Scenario | Delta % |')
    [void]$sb.AppendLine('|---|---|---|---:|')
    $top = @($Steps | Sort-Object -Property DeltaPct -Descending | Select-Object -First 10)
    foreach ($t in $top) {
        $line = '| {0} | {1} | {2} | {3}% |' -f `
            $t.ShortSha, $t.PreviousShortSha, $t.Scenario, (Format-BenchNumber $t.DeltaPct '+0.##;-0.##;0')
        [void]$sb.AppendLine($line)
    }
    return $sb.ToString()
}
