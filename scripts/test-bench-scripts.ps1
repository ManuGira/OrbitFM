# Self-contained tests for scripts/bench-lib.ps1 (no Pester module required).
# Runs in both Windows PowerShell 5.1 and PowerShell 7 (`pwsh`), and is invoked
# automatically by tests/bench_scripts.rs during cargo test on Windows.
# Exits with code 1 on any failed assertion, 0 when all pass.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'bench-lib.ps1')

$script:PassCount = 0

function Assert-True([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "Assertion failed: $Message" }
    $script:PassCount++
}

function Assert-Equal($Expected, $Actual, [string]$Message) {
    if ($Expected -ne $Actual) {
        throw "Assertion failed: $Message (expected '$Expected', got '$Actual')"
    }
    $script:PassCount++
}

function Assert-Near([double]$Expected, [double]$Actual, [double]$Tolerance, [string]$Message) {
    if ([Math]::Abs($Expected - $Actual) -gt $Tolerance) {
        throw "Assertion failed: $Message (expected ~$Expected +/- $Tolerance, got $Actual)"
    }
    $script:PassCount++
}

function New-FakeBenchTable {
    param(
        [double]$CoreA,
        [double]$CoreB,
        [double]$AllocA,
        [double]$HeapBytes
    )
    $t = [ordered]@{}
    foreach ($pair in @(@('scen_a', $CoreA, $AllocA), @('scen_b', $CoreB, 0.0))) {
        $s = $pair[0]
        $core = [double]$pair[1]
        $alloc = [double]$pair[2]
        $t[$s] = @{
            core_pct_median     = (Format-BenchNumber $core '0.######')
            ns_per_sample_median = (Format-BenchNumber ($core * 208.333) '0.######')
            block_us_p99        = (Format-BenchNumber ($core * 12.5) '0.######')
            process_alloc_count = (Format-BenchNumber $alloc '0')
            process_alloc_bytes = (Format-BenchNumber ($alloc * 64) '0')
            deadline_miss_pct   = '0'
        }
    }
    $t['global'] = @{
        heap_bytes_per_instance     = (Format-BenchNumber $HeapBytes '0')
        size_of_params_bytes        = '35696'
        size_of_engine_bytes        = '6832'
        size_of_plugin_struct_bytes = '6904'
    }
    $t['meta'] = @{ git_sha = 'fake'; target_cpu = 'x86-64-v3'; rustc = 'test' }
    return $t
}

$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('orbitfm-bench-script-tests-' + [Guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $tempRoot -Force)

try {
    # 0. Scripts must stay pure ASCII: Windows PowerShell 5.1 reads BOM-less .ps1
    # files as ANSI and would mangle UTF-8 symbols.
    foreach ($psFile in @('bench-lib.ps1', 'bench.ps1', 'test-bench-scripts.ps1')) {
        $bytes = [System.IO.File]::ReadAllBytes((Join-Path $PSScriptRoot $psFile))
        $nonAscii = @($bytes | Where-Object { $_ -gt 127 }).Count
        Assert-Equal 0 $nonAscii "$psFile must contain only ASCII characters for PS 5.1 compatibility"
    }

    # Snapshot extraction decision helper (prevents unnecessary source touches / rebuilds).
    Assert-True (Test-BenchSnapshotNeedsExtract '' 'k1' $false) 'missing Cargo.toml forces snapshot extract'
    Assert-True (Test-BenchSnapshotNeedsExtract '' 'k1' $true) 'empty stored key forces snapshot extract'
    Assert-True (-not (Test-BenchSnapshotNeedsExtract 'k1' 'k1' $true)) 'unchanged snapshot key skips extract'
    Assert-True (Test-BenchSnapshotNeedsExtract 'k1' 'k2' $true) 'changed base key forces snapshot extract'

    # Per-side Cargo target root resolution and path containment.
    $repoPath = Join-Path $tempRoot 'repo'
    $explicitTarget = Join-Path $tempRoot 'explicit-target'
    $envTarget = Join-Path $tempRoot 'cargo-target'
    $expectedExplicit = [System.IO.Path]::GetFullPath($explicitTarget)
    Assert-Equal $expectedExplicit (Resolve-BenchTargetRoot $explicitTarget $envTarget $repoPath) 'explicit target root wins'
    Assert-Equal ([System.IO.Path]::GetFullPath((Join-Path $envTarget 'bench-targets'))) `
        (Resolve-BenchTargetRoot '' $envTarget $repoPath) 'environment target uses bench-targets subfolder'
    Assert-Equal ([System.IO.Path]::GetFullPath((Join-Path $repoPath 'target\bench-targets'))) `
        (Resolve-BenchTargetRoot '' '' $repoPath) 'default target root uses worktree target/bench-targets'
    Assert-Equal ([System.IO.Path]::GetFullPath((Join-Path $envTarget 'bench-targets'))) `
        (Resolve-BenchTargetRoot '   ' $envTarget $repoPath) 'whitespace target root is unset'

    $targetRoot = Join-Path $tempRoot 'target-root'
    $baseDir = Get-BenchSideTargetDir -TargetRoot $targetRoot -Side 'base'
    $candDir = Get-BenchSideTargetDir -TargetRoot $targetRoot -Side 'candidate'
    Assert-True ($baseDir -ne $candDir) 'base and candidate target directories differ'
    Assert-True (Test-BenchPathUnderRoot -Path $baseDir -Root $targetRoot) 'base target directory is under target root'
    Assert-True (Test-BenchPathUnderRoot -Path $candDir -Root $targetRoot) 'candidate target directory is under target root'
    $badSideThrew = $false
    try { $null = Get-BenchSideTargetDir -TargetRoot $targetRoot -Side 'head' } catch { $badSideThrew = $true }
    Assert-True $badSideThrew 'invalid benchmark target side throws'

    $pathRoot = Join-Path $tempRoot 'path-root'
    $caseRoot = $pathRoot.ToUpperInvariant()
    Assert-True (Test-BenchPathUnderRoot -Path (Join-Path $pathRoot 'x.exe') -Root $pathRoot) 'file directly under root is inside'
    Assert-True (Test-BenchPathUnderRoot -Path (Join-Path $pathRoot 'nested\x.exe') -Root $pathRoot) 'nested file is inside root'
    Assert-True (-not (Test-BenchPathUnderRoot -Path $pathRoot -Root $pathRoot)) 'root itself is not inside root'
    Assert-True (-not (Test-BenchPathUnderRoot -Path ($pathRoot + '2\x.exe') -Root $pathRoot)) 'sibling prefix directory is not inside root'
    Assert-True (Test-BenchPathUnderRoot -Path (Join-Path $caseRoot 'x.exe') -Root $pathRoot) 'path containment ignores case'
    Assert-True (-not (Test-BenchPathUnderRoot -Path $null -Root $pathRoot)) 'null path is not inside root'
    Assert-True (-not (Test-BenchPathUnderRoot -Path '' -Root $pathRoot)) 'empty path is not inside root'
    Assert-True (-not (Test-BenchPathUnderRoot -Path (Join-Path $pathRoot 'x.exe') -Root '')) 'empty root matches no path'

    # 1. Percentile, median, and stats math.
    Assert-Near 0.0 (Get-BenchPercentile @() 0.5) 1e-12 'empty percentile returns 0'
    Assert-Near 5.0 (Get-BenchPercentile @(5.0) 0.99) 1e-12 'single element percentile'
    $inputArr = [double[]]@(40, 10, 30, 20)
    Assert-Near 25.0 (Get-BenchMedian $inputArr) 1e-12 'median of even unsorted array'
    Assert-Equal 40 $inputArr[0] 'input array not mutated by median sort'
    Assert-Near 17.5 (Get-BenchPercentile $inputArr 0.25) 1e-12 'p25 linear interpolation'
    $st = Get-BenchStats $inputArr
    Assert-Near 15.0 $st.Iqr 1e-12 'IQR of [10,20,30,40]'
    Assert-Near 25.0 $st.Mean 1e-12 'mean of [10,20,30,40]'

    # 2. Paired comparison verdicts.
    Assert-Equal 'Unchanged' (Compare-BenchPairs @(100, 110) @(100, 110) 5 2).Verdict 'identical runs unchanged'
    Assert-Equal 'Regressed' (Compare-BenchPairs @(100, 100, 100) @(120, 120, 120) 5 2).Verdict '+20% clear regression'
    Assert-Equal 'Improved' (Compare-BenchPairs @(100, 100, 100) @(80, 80, 80) 5 2).Verdict '-20% clear improvement'
    Assert-Equal 'Unchanged' (Compare-BenchPairs @(100, 100, 100, 100) @(102, 103, 101, 102) 5 2).Verdict '+2% small delta unchanged'
    $inconclusive = Compare-BenchPairs @(100, 100, 100, 100, 100, 100, 100, 100) @(60, 70, 108, 108, 108, 108, 140, 150) 5 2
    Assert-Equal 'Inconclusive' $inconclusive.Verdict 'above threshold but inside wide noise band is Inconclusive'

    $threwMismatch = $false
    try { $null = Compare-BenchPairs @(1, 2) @(1) } catch { $threwMismatch = $true }
    Assert-True $threwMismatch 'mismatched pair counts throw'

    # 3. Allocation and memory budget comparisons.
    Assert-Equal 'Unchanged' (Compare-BenchAllocations @(0, 0) @(0, 0)).Verdict 'zero alloc stays zero'
    Assert-Equal 'Regressed' (Compare-BenchAllocations @(0, 0) @(0, 1)).Verdict 'single run allocation flagged'
    Assert-Equal 'Improved' (Compare-BenchAllocations @(2, 3) @(0, 0)).Verdict 'alloc removed is improvement'
    Assert-Equal 'NotMeasured' (Compare-BenchAllocations @(-1, -1) @(-1, -1)).Verdict '-1 not-measured handled'

    Assert-Equal 'Unchanged' (Compare-BenchMemory @(1000) @(1100) 256).Verdict 'memory within tolerance'
    Assert-Equal 'MemoryIncreased' (Compare-BenchMemory @(1000) @(2000) 256).Verdict 'memory increase detected'

    # 4. Summary builder separates base and head arrays and prioritizes allocation regressions.
    $baseTables = @((New-FakeBenchTable 10.0 4.0 0 100000), (New-FakeBenchTable 10.1 4.1 0 100000))
    $headTables = @((New-FakeBenchTable 10.0 4.0 1 200000), (New-FakeBenchTable 10.1 4.0 0 200000))
    $summary = Build-BenchComparisonSummary -BaseTables $baseTables -HeadTables $headTables -ThresholdPct 5 -NoiseFloorPct 2
    $rowA = @($summary.Scenarios | Where-Object { $_.Scenario -eq 'scen_a' })[0]
    Assert-Equal 'Regressed' $rowA.Verdict 'allocation regression overrides unchanged CPU verdict'
    Assert-True $summary.AnyAllocRegression 'summary flags allocation regression'
    Assert-True $summary.AnyMemoryChange 'summary flags memory change'
    $heapRow = @($summary.Memory | Where-Object { $_.Metric -eq 'heap_bytes_per_instance' })[0]
    Assert-Near 100000 $heapRow.DeltaBytes 1e-6 'memory delta is head minus base (separate arrays)'

    # Skipped scenarios reported when missing from some runs.
    $partialHead = @((New-FakeBenchTable 10.0 4.0 0 100000))
    $partialHead[0].Remove('scen_b')
    $partialSummary = Build-BenchComparisonSummary -BaseTables $baseTables -HeadTables @($partialHead[0], $partialHead[0]) -ThresholdPct 5 -NoiseFloorPct 2
    Assert-True ($partialSummary.SkippedScenarios -contains 'scen_b') 'missing head scenario listed in SkippedScenarios'

    # 5. Invariant culture under French locale (comma decimal separator).
    $origCulture = [System.Threading.Thread]::CurrentThread.CurrentCulture
    try {
        [System.Threading.Thread]::CurrentThread.CurrentCulture = [System.Globalization.CultureInfo]::GetCultureInfo('fr-FR')
        Assert-Equal '3.25' (Format-BenchNumber 3.25 '0.00') 'invariant number formatting under fr-FR'
        $md = Format-BenchComparisonMarkdown -Summary $summary -BaseLabel 'base123' -HeadLabel 'head456 (dirty=1)' `
            -RustcVersion 'rustc 1.92.0 (test)' -TargetCpu 'x86-64-v3' -CoreIndex 4 -Pairs 8 -ThresholdPct 5
        Assert-True ($md.Contains('base123') -and $md.Contains('head456 (dirty=1)')) 'markdown interpolates base/head labels'
        Assert-True (-not $md.Contains('rustc rustc')) 'comparison markdown does not duplicate rustc label'
        Assert-True ($md.Contains('Scenario')) 'markdown has scenario table header'

        $quickTable = New-FakeBenchTable 10.0 4.0 0 119488
        $quickMd = Format-BenchQuickMarkdown -Table $quickTable -Label 'quick' -RustcVersion 'rustc test' -TargetCpu 'x86-64-v3'
        Assert-True ($quickMd.Contains('scen_a')) 'quick markdown lists scenarios'
        Assert-True ($quickMd.Contains('116.7 KiB')) 'quick markdown formats KiB with one decimal place (no literal 1 format char)'
        Assert-True (-not $quickMd.Contains('rustc rustc')) 'quick markdown does not duplicate rustc label'

        $rowsFr = @(New-BenchHistoryRows -Table $baseTables[0] -RecordedAtUtc '2026-12-27T12:00:00Z' -CommitSha 'abcdef1234567' `
            -Branch 'develop' -Rustc 'rustc 1.100.1 (abc)' -TargetCpu 'x86-64-v3' -CoreIndex 2)
        foreach ($r in $rowsFr) {
            Assert-True ($r.value -notmatch ',') "history value '$($r.value)' has no locale comma under fr-FR"
        }

        # 6. History CSV append, header compatibility, and round-trip.
        $histFile = Join-Path $tempRoot 'history.csv'
        Add-BenchHistoryRecords -HistoryFile $histFile -Rows $rowsFr
        $linesAfterFirst = @(Get-Content -LiteralPath $histFile)
        Assert-True ($linesAfterFirst[0].Contains(',')) 'history CSV uses comma delimiter under fr-FR'
        Assert-True (-not $linesAfterFirst[0].Contains(';')) 'history CSV not semicolon-delimited under fr-FR'

        $rowsFr2 = @(New-BenchHistoryRows -Table $baseTables[1] -RecordedAtUtc '2026-12-27T12:05:00Z' -CommitSha '123456789abcd' `
            -Branch 'develop' -Rustc 'rustc 1.100.1 (abc)' -TargetCpu 'x86-64-v3' -CoreIndex 2)
        Add-BenchHistoryRecords -HistoryFile $histFile -Rows $rowsFr2
        $readBack = @(Import-Csv -LiteralPath $histFile -Delimiter ',')
        Assert-Equal ($rowsFr.Count * 2) $readBack.Count 'two appends produce double rows without extra headers'
        Assert-Equal $rowsFr2[0].commit_sha $readBack[$rowsFr.Count].commit_sha 'appended first field has no mid-file BOM prefix'

        # Simulate PS 5.1 all-quoted CSV header in an existing file and append.
        $quotedFile = Join-Path $tempRoot 'quoted-history.csv'
        $expectedCols = @('recorded_at_utc', 'commit_sha', 'short_sha', 'branch', 'rustc', 'target_cpu', 'core_index', 'scenario', 'metric', 'value')
        $quotedHeader = ($expectedCols | ForEach-Object { '"' + $_ + '"' }) -join ','
        $r0 = $rowsFr[0]
        $vals = @($r0.recorded_at_utc, $r0.commit_sha, $r0.short_sha, 'develop', 'rustc', 'x86-64-v3', '2', 'scen_a', 'core_pct_median', '10')
        $quotedRow = ($vals | ForEach-Object { '"' + $_ + '"' }) -join ','
        Set-Content -LiteralPath $quotedFile -Value @($quotedHeader, $quotedRow) -Encoding UTF8
        Add-BenchHistoryRecords -HistoryFile $quotedFile -Rows $rowsFr2
        $quotedRead = @(Import-Csv -LiteralPath $quotedFile -Delimiter ',')
        Assert-Equal ($rowsFr2.Count + 1) $quotedRead.Count 'append onto PS 5.1 all-quoted CSV succeeds'
    } finally {
        [System.Threading.Thread]::CurrentThread.CurrentCulture = $origCulture
    }

    # Wrong column order must be rejected rather than corrupting columns.
    $badFile = Join-Path $tempRoot 'bad-columns.csv'
    Set-Content -LiteralPath $badFile -Value @('commit_sha,scenario', 'abc,def') -Encoding UTF8
    $badThrew = $false
    try {
        Add-BenchHistoryRecords -HistoryFile $badFile -Rows @($rowsFr[0])
    } catch { $badThrew = $true }
    Assert-True $badThrew 'incompatible history CSV header rejected'

    # 7. History step detection and environment filtering.
    $mkStepRow = {
        param($Sha, $Rustc, $Scen, $Val)
        [pscustomobject]@{
            commit_sha = $Sha; short_sha = $Sha.Substring(0, 7); rustc = $Rustc; target_cpu = 'v3'; core_index = '2'
            scenario = $Scen; metric = 'core_pct_median'; value = [string]$Val
        }
    }
    $hRows = @(
        (& $mkStepRow 'aaaaaaaaaaa' 'rustc1' 'scen_a' '10'),
        (& $mkStepRow 'aaaaaaaaaaa' 'rustc1' 'scen_b' '20'),
        (& $mkStepRow 'bbbbbbbbbbb' 'rustc1' 'scen_a' '12'),
        (& $mkStepRow 'bbbbbbbbbbb' 'rustc1' 'scen_b' '20.4')
    )
    $steps = @(Get-BenchHistorySteps -Rows $hRows -ThresholdPct 5)
    Assert-Equal 2 $steps.Count 'two scenarios produce two consecutive steps'
    $stepA = @($steps | Where-Object { $_.Scenario -eq 'scen_a' })[0]
    $stepB = @($steps | Where-Object { $_.Scenario -eq 'scen_b' })[0]
    Assert-True $stepA.Jump '20% step flagged as jump'
    Assert-True (-not $stepB.Jump) '2% step not flagged as jump'
    Assert-Equal 'aaaaaaa' $stepA.PreviousShortSha 'previous short sha correct'

    # Appending a row with a different toolchain changes active environment so old rows are excluded.
    $hWithNewEnv = $hRows + @((& $mkStepRow 'ccccccccccc' 'rustc2' 'scen_a' '50'))
    $stepsNewEnv = @(Get-BenchHistorySteps -Rows $hWithNewEnv -ThresholdPct 5)
    Assert-Equal 0 $stepsNewEnv.Count 'only one commit in latest toolchain yields zero steps (no cross-toolchain comparison)'

    $histMd = Format-BenchHistoryMarkdown -Steps $steps -CommitCount 2 -ExcludedEnvironmentCount 0 -Rustc 'rustc1' -TargetCpu 'v3' -CoreIndex '2' -ThresholdPct 5
    Assert-True ($histMd.Contains('scen_a')) 'history markdown lists scenario step increase'

    # 7b. Windows power-plan and power-mode overlay classification.
    Assert-True (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)' '') 'High performance plan GUID detected'
    Assert-True (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: e9a42b02-d5df-448d-aa00-03f14749eb61  (Ultimate Performance)' '') 'Ultimate Performance plan GUID detected'
    Assert-True (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (Localized Name)' '') 'High performance plan GUID detects localized names'
    Assert-True (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)' 'ded574b5-45a0-4f42-8737-46345c09c238') 'Best performance overlay with Balanced base plan detected'
    Assert-True (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)' '3af9b8d9-7c97-431d-ad78-34a8bfea439f') 'High performance overlay with Balanced base plan detected'
    Assert-True (-not (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)' '961cc777-2547-4f9d-8174-7d86181b8a7a')) 'Best power efficiency overlay not treated as high performance'
    Assert-True (-not (Test-BenchHighPerformancePowerMode 'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)' '')) 'Balanced base plan without overlay is not high performance'
    Assert-Equal 'Best performance' (Get-BenchPowerOverlayLabel 'ded574b5-45a0-4f42-8737-46345c09c238') 'Max performance overlay label'
    Assert-Equal '' (Get-BenchPowerOverlayLabel '11111111-2222-3333-4444-555555555555') 'Unknown overlay GUID has no label'

    # 8. CSV file reader helpers.
    $csvFile = Join-Path $tempRoot 'sample.csv'
    Set-Content -LiteralPath $csvFile -Value @('scenario,metric,value', 's1,core_pct_median,3.25', 'meta,git_sha,abc123') -Encoding ASCII
    $tRead = Read-BenchCsvMap -Path $csvFile
    Assert-Near 3.25 (Get-BenchNumeric $tRead 's1' 'core_pct_median') 1e-12 'Read-BenchCsvMap parses numeric values invariantly'
    Assert-Equal 'abc123' (Get-BenchText $tRead 'meta' 'git_sha') 'Read-BenchCsvMap reads text metadata'

    # 9. Native process runner: non-zero exit without exception, no stderr ErrorRecord trap, pipe draining, affinity.
    $rExit = Invoke-NativeProcess -FilePath 'cmd.exe' -Arguments @('/c', 'echo hello& exit 7') -TimeoutSeconds 20
    Assert-Equal 7 $rExit.ExitCode 'non-zero native exit code captured without throwing under Stop preference'
    Assert-True ($rExit.StdOut.Contains('hello')) 'native stdout captured'

    $batPath = Join-Path $tempRoot 'noisy.cmd'
    Set-Content -LiteralPath $batPath -Value @('@echo off', 'for /L %%i in (1,1,2500) do (echo out%%i & echo err%%i 1>&2)', 'exit /b 0') -Encoding ASCII
    $rNoisy = Invoke-NativeProcess -FilePath 'cmd.exe' -Arguments @('/c', $batPath) -TimeoutSeconds 30 -AffinityMask ([long]1) -HighPriority $true
    Assert-Equal 0 $rNoisy.ExitCode 'large stdout+stderr process completes without pipe deadlock'
    $stdoutLines = @($rNoisy.StdOut -split "`r?`n" | Where-Object { $_.Trim().Length -gt 0 })
    Assert-Equal 2500 $stdoutLines.Count 'all 2500 stdout lines drained from pipe'

    Write-Host "All $script:PassCount benchmark script self-tests passed." -ForegroundColor Green
    exit 0
} catch {
    Write-Host "BENCHMARK SCRIPT SELF-TESTS FAILED: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host $_.ScriptStackTrace
    exit 1
} finally {
    if (Test-Path -LiteralPath $tempRoot) {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
