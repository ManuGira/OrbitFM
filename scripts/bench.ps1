# Performance benchmarking and A/B comparison for OrbitFM (PowerShell).
#
# Modes:
#   Quick     Build current worktree (release, target-cpu parity) and print/run one pinned report.
#   Compare   Interleaved A/B/A/B (AB/BA counterbalanced) base vs candidate on one pinned core.
#   Record    Append a clean reference run on a commit to the local develop history CSV.
#   History   Analyze step changes in the local develop history for the latest environment.
#
# Never run debug builds or rt-paranoid builds for timing (bench.ps1 always uses release without rt-paranoid).

[CmdletBinding()]
param(
    [ValidateSet('Quick', 'Compare', 'Record', 'History')]
    [string]$Mode = 'Quick',

    [string]$BaseRef = 'origin/develop',

    [ValidateRange(1, 100)]
    [int]$Pairs = 8,

    [ValidateRange(0, 63)]
    [int]$CoreIndex = 0,

    [string]$TargetCpu = 'x86-64-v3',

    [ValidateRange(0.1, 100.0)]
    [double]$ThresholdPct = 5.0,

    [ValidateRange(0.0, 100.0)]
    [double]$NoiseFloorPct = 2.0,

    [ValidateRange(1, 200)]
    [int]$HistoryCount = 20,

    [string]$HistoryDir = (Join-Path $env:LOCALAPPDATA 'OrbitFM\bench-history'),

    [string]$WorkDir = (Join-Path $env:LOCALAPPDATA 'OrbitFM\perf-bench-work'),

    # Cargo target root for per-side builds. Side-specific base and candidate
    # subdirectories are created beneath this root.
    [string]$TargetDir = '',

    [switch]$OverlayHarness,

    [switch]$Smoke,

    [switch]$FailOnRegression,

    [switch]$AllowDirtyRecord
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'bench-lib.ps1')

function Invoke-GitChecked {
    param([string[]]$GitArgs, [string]$WorkingDir)
    $r = Invoke-NativeProcess -FilePath 'git' -Arguments $GitArgs -WorkingDirectory $WorkingDir -TimeoutSeconds 120
    if ($r.ExitCode -ne 0) {
        throw "git $($GitArgs -join ' ') failed (exit $($r.ExitCode)): $($r.StdErr.Trim())"
    }
    return $r.StdOut.Trim()
}

function Get-RustcVersionString {
    $r = Invoke-NativeProcess -FilePath 'rustc' -Arguments @('--version') -TimeoutSeconds 60
    if ($r.ExitCode -ne 0) { throw "rustc --version failed: $($r.StdErr)" }
    return $r.StdOut.Trim()
}

function Get-RustFlagsForTargetCpu {
    param([string]$Cpu)
    if ([string]::IsNullOrWhiteSpace($Cpu) -or $Cpu -eq 'baseline') { return '' }
    return "-C target-cpu=$Cpu"
}

function Build-PerfBenchBinary {
    param(
        [string]$ManifestPath,
        [string]$RepoWorkingDir,
        [string]$TargetDir,
        [string]$RustFlags,
        [int]$TimeoutSeconds = 1200
    )
    [void](New-Item -ItemType Directory -Path $TargetDir -Force)
    $cargoArgs = @('build', '--release', '--locked', '--manifest-path', $ManifestPath, '--bin', 'perf-bench', '--message-format=json')
    Write-Host "Building perf-bench: $ManifestPath (target dir: $TargetDir)"
    $buildSw = [System.Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-NativeProcess -FilePath 'cargo' -Arguments $cargoArgs -WorkingDirectory $RepoWorkingDir `
        -EnvironmentOverrides @{ CARGO_TARGET_DIR = $TargetDir; RUSTFLAGS = $RustFlags } -TimeoutSeconds $TimeoutSeconds
    if ($r.ExitCode -ne 0) {
        throw "cargo build failed (exit $($r.ExitCode)) for $ManifestPath`n$($r.StdErr)"
    }

    $exe = $null
    foreach ($line in ($r.StdOut -split "`r?`n")) {
        if ($line -notmatch 'compiler-artifact' -or $line -notmatch 'perf-bench') { continue }
        try { $obj = $line | ConvertFrom-Json } catch { continue }
        if ($obj.reason -eq 'compiler-artifact' -and $obj.target.name -eq 'perf-bench' -and $obj.executable) {
            if (Test-Path -LiteralPath $obj.executable) { $exe = [string]$obj.executable }
        }
    }
    if ([string]::IsNullOrWhiteSpace($exe) -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "cargo build succeeded but perf-bench executable was not found in compiler-artifact messages."
    }
    if (-not (Test-BenchPathUnderRoot -Path $exe -Root $TargetDir)) {
        throw "cargo returned perf-bench executable '$exe' outside its requested target directory '$TargetDir'."
    }
    Write-Host "Built: $exe (build step took $([Math]::Round($buildSw.Elapsed.TotalSeconds, 1))s)"
    return $exe
}

function Invoke-PerfBenchOnce {
    param(
        [string]$ExePath,
        [string]$OutCsv,
        [string]$RepoWorkingDir,
        [string]$GitSha,
        [int]$GitDirty,
        [string]$TargetCpu,
        [string]$RustcVersion,
        [int]$CoreIndex,
        [bool]$SmokeMode
    )
    $modeArg = 'full'
    if ($SmokeMode) { $modeArg = 'smoke' }
    $affinity = [Int64]1 -shl $CoreIndex
    $benchArgs = @(
        '--mode', $modeArg,
        '--out', $OutCsv,
        '--git-sha', $GitSha,
        '--git-dirty', [string]$GitDirty,
        '--target-cpu', $TargetCpu,
        '--rustc-version', $RustcVersion
    )
    $r = Invoke-NativeProcess -FilePath $ExePath -Arguments $benchArgs -WorkingDirectory $RepoWorkingDir `
        -AffinityMask $affinity -HighPriority $true -TimeoutSeconds 300
    if ($r.ExitCode -ne 0) {
        throw "perf-bench failed (exit $($r.ExitCode)) for $ExePath`nSTDERR:`n$($r.StdErr)`nSTDOUT:`n$($r.StdOut)"
    }
    return (Read-BenchCsvMap -Path $OutCsv)
}

function Set-BaseOverlayHarness {
    param([string]$BaseSrc, [string]$HeadRepoRoot)
    $srcDir = Join-Path $BaseSrc 'src\bin\perf_bench'
    [void](New-Item -ItemType Directory -Path $srcDir -Force)
    Copy-Item -Path (Join-Path $HeadRepoRoot 'src\bin\perf_bench\*') -Destination $srcDir -Recurse -Force

    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $cargoPath = Join-Path $BaseSrc 'Cargo.toml'
    $cargoText = [System.IO.File]::ReadAllText($cargoPath)
    if ($cargoText -notmatch '(?m)^name\s*=\s*"perf-bench"') {
        $block = "`r`n[[bin]]`r`nname = `"perf-bench`"`r`npath = `"src/bin/perf_bench/main.rs`"`r`nbench = false`r`n"
        [System.IO.File]::WriteAllText($cargoPath, $cargoText + $block, $utf8NoBom)
    }

    $libPath = Join-Path $BaseSrc 'src\lib.rs'
    $libText = [System.IO.File]::ReadAllText($libPath)
    $pubMatches = [regex]::Matches($libText, '(?s)pub use plugin::\{[^}]*\};')
    $existingUses = ($pubMatches | ForEach-Object { $_.Value }) -join "`n"
    $missing = @()
    foreach ($name in @('OperatorCoordinateMode', 'OperatorPitchReference', 'OrbitFmParamsParamId')) {
        if ($existingUses -notmatch ("\b" + $name + "\b")) { $missing += $name }
    }
    if ($missing.Count -gt 0) {
        $line = 'pub use plugin::{' + ($missing -join ', ') + "};`r`n`r`n"
        $anchor = $libText.IndexOf('truce::plugin!')
        if ($anchor -lt 0) { throw "Could not find truce::plugin! anchor in base src/lib.rs" }
        $libText = $libText.Insert($anchor, $line)
        [System.IO.File]::WriteAllText($libPath, $libText, $utf8NoBom)
    }
}

function Get-HarnessContentHash {
    param([string]$RepoRoot)
    $dir = Join-Path $RepoRoot 'src\bin\perf_bench'
    if (-not (Test-Path -LiteralPath $dir)) { return 'no-harness-dir' }
    $files = @(Get-ChildItem -LiteralPath $dir -File | Sort-Object Name)
    $hashes = @($files | Get-FileHash -Algorithm SHA256 | ForEach-Object { $_.Hash })
    return ($hashes -join '-')
}

# Maintains a plain source snapshot (NOT a git worktree) of the base commit.
# Uses a git archive zip so git worktree list and clean-worktree.ps1 never see it.
function Initialize-BaseSnapshot {
    param(
        [string]$RepoRoot,
        [string]$WorkDir,
        [string]$BaseSha,
        [bool]$UseOverlay
    )
    [void](New-Item -ItemType Directory -Path $WorkDir -Force)
    $marker = Join-Path $WorkDir '.orbitfm-perf-bench-work'
    if (-not (Test-Path -LiteralPath $marker)) {
        Set-Content -LiteralPath $marker -Value 'OrbitFM scripts/bench.ps1 managed directory' -Encoding ASCII
    }

    # Remove legacy Cargo target caches from the older script layout (marker-verified folder only).
    # Current per-side target directories are intentionally persistent across runs
    # so each target dir remains exclusive to one source tree and Cargo stays warm.
    foreach ($legacySub in @('target-base', 'target-head')) {
        $legacyPath = Join-Path $WorkDir $legacySub
        if (Test-Path -LiteralPath $legacyPath -PathType Container) {
            Write-Host "Removing legacy duplicate Cargo cache folder: $legacyPath"
            Remove-Item -LiteralPath $legacyPath -Recurse -Force
        }
    }

    $baseSrc = Join-Path $WorkDir 'base-src'
    $baseMarker = Join-Path $baseSrc '.bench-snapshot'
    $stateFile = Join-Path $WorkDir 'snapshot-state.json'

    # Migrate an old script-owned registered git worktree at base-src to a plain folder if one exists.
    $wtList = Invoke-GitChecked -GitArgs @('worktree', 'list', '--porcelain') -WorkingDir $RepoRoot
    $baseFullLower = [System.IO.Path]::GetFullPath($baseSrc).ToLowerInvariant()
    foreach ($line in ($wtList -split "`r?`n")) {
        if ($line.StartsWith('worktree ')) {
            $p = [System.IO.Path]::GetFullPath($line.Substring(9).Trim()).ToLowerInvariant()
            if ($p -eq $baseFullLower) {
                Write-Host "Removing legacy script-owned git worktree registration at $baseSrc before plain snapshot setup"
                [void](Invoke-GitChecked -GitArgs @('-C', $RepoRoot, 'worktree', 'remove', '--force', $baseSrc) -WorkingDir $RepoRoot)
            }
        }
    }

    $harnessHash = 'none'
    if ($UseOverlay) { $harnessHash = Get-HarnessContentHash -RepoRoot $RepoRoot }
    $desiredKey = "$BaseSha|overlay=$($UseOverlay.ToString().ToLowerInvariant())|harness=$harnessHash"

    $storedKey = ''
    if (Test-Path -LiteralPath $stateFile) {
        try { $storedKey = [string]((Get-Content -LiteralPath $stateFile -Raw | ConvertFrom-Json).key) } catch { $storedKey = '' }
    }
    $cargoTomlExists = Test-Path -LiteralPath (Join-Path $baseSrc 'Cargo.toml')
    $needExtract = Test-BenchSnapshotNeedsExtract -StoredKey $storedKey -DesiredKey $desiredKey -CargoTomlExists $cargoTomlExists

    if (-not $needExtract) {
        Write-Host "Base source snapshot unchanged ($($BaseSha.Substring(0, 7))) - skipping extraction so mtimes stay untouched"
        return $baseSrc
    }

    Write-Host "Extracting plain base source snapshot at $($BaseSha.Substring(0, 7)) into $baseSrc (no git worktree)"
    if (Test-Path -LiteralPath $baseSrc) {
        $existingItems = @(Get-ChildItem -LiteralPath $baseSrc -Force)
        if (-not (Test-Path -LiteralPath $baseMarker) -and $existingItems.Count -gt 0) {
            throw "Refusing to clear unrecognized non-empty folder ${baseSrc}. Use a different -WorkDir or remove it manually."
        }
        foreach ($item in $existingItems) {
            Remove-Item -LiteralPath $item.FullName -Recurse -Force
        }
    } else {
        [void](New-Item -ItemType Directory -Path $baseSrc -Force)
    }

    $zipPath = Join-Path $WorkDir ('base-' + [Guid]::NewGuid().ToString('N') + '.zip')
    try {
        $ar = Invoke-NativeProcess -FilePath 'git' -Arguments @('-C', $RepoRoot, 'archive', '--format=zip', '-o', $zipPath, $BaseSha) `
            -WorkingDirectory $RepoRoot -TimeoutSeconds 120
        if ($ar.ExitCode -ne 0) {
            throw "git archive failed (exit $($ar.ExitCode)): $($ar.StdErr)"
        }
        Expand-Archive -LiteralPath $zipPath -DestinationPath $baseSrc -Force
    } finally {
        if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue }
    }

    if (-not (Test-Path -LiteralPath (Join-Path $baseSrc 'Cargo.toml'))) {
        throw "Snapshot extraction did not produce Cargo.toml in $baseSrc"
    }

    if ($UseOverlay) {
        Write-Host "Overlaying current perf-bench harness onto base source snapshot"
        Set-BaseOverlayHarness -BaseSrc $baseSrc -HeadRepoRoot $RepoRoot
    }

    # Marker identifying this folder as a script-managed plain snapshot (not a git checkout).
    Set-Content -LiteralPath $baseMarker -Value 'OrbitFM bench.ps1 plain source snapshot' -Encoding ASCII
    Set-Content -LiteralPath $stateFile -Value (@{ key = $desiredKey } | ConvertTo-Json -Compress) -Encoding ASCII
    return $baseSrc
}

function Get-ActivePowerOverlayGuid {
    try {
        if (-not ('OrbitFmPowerOverlayProbe' -as [type])) {
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class OrbitFmPowerOverlayProbe {
    [DllImport("powrprof.dll")]
    private static extern uint PowerGetEffectiveOverlayScheme(out Guid scheme);
    public static string GetEffectiveScheme() {
        Guid scheme;
        if (PowerGetEffectiveOverlayScheme(out scheme) != 0) { return string.Empty; }
        if (scheme == Guid.Empty) { return string.Empty; }
        return scheme.ToString();
    }
}
'@
        }
        return [OrbitFmPowerOverlayProbe]::GetEffectiveScheme()
    } catch {
        return ''
    }
}

function Write-EnvironmentNotes {
    param([string]$TargetCpu, [int]$CoreIndex, [bool]$SmokeMode)
    $powerScheme = ''
    try {
        $ps = Invoke-NativeProcess -FilePath 'powercfg' -Arguments @('/getactivescheme') -TimeoutSeconds 15
        if ($ps.ExitCode -eq 0) { $powerScheme = $ps.StdOut.Trim() }
    } catch { }
    $powerOverlayGuid = Get-ActivePowerOverlayGuid
    if ($powerScheme) {
        Write-Host "Active Windows power plan: $powerScheme"
    }
    if ($powerOverlayGuid) {
        $overlayLabel = Get-BenchPowerOverlayLabel $powerOverlayGuid
        if ($overlayLabel) {
            Write-Host "Active Windows power mode overlay: $overlayLabel ($powerOverlayGuid)"
        } else {
            Write-Host "Active Windows power mode overlay: $powerOverlayGuid"
        }
    }
    if ($powerScheme -and -not (Test-BenchHighPerformancePowerMode -PowerScheme $powerScheme -OverlayGuid $powerOverlayGuid)) {
        Write-Warning "Power plan/mode does not look like High/Ultimate Performance or Best performance. Plug into AC power and use a High Performance power plan or the Windows Best performance power mode for cleaner wall-time numbers."
    }
    Write-Host "Target CPU: $TargetCpu | Pinned logical processor: $CoreIndex | Never run DAWs or heavy apps during A/B measurements."
    if ($SmokeMode) {
        Write-Warning "-Smoke uses tiny measurement windows: useful for script verification only, not for PR regression verdicts."
    }
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repoRoot
try {
    $rustFlags = Get-RustFlagsForTargetCpu -Cpu $TargetCpu
    $rustcVersion = Get-RustcVersionString
    $targetRootResolved = Resolve-BenchTargetRoot -TargetDirParam $TargetDir -EnvCargoTargetDir $env:CARGO_TARGET_DIR -RepoRoot $repoRoot
    Write-Host "Cargo target root for per-side benchmark builds: $targetRootResolved"

    if ($Mode -eq 'Quick') {
        Write-EnvironmentNotes -TargetCpu $TargetCpu -CoreIndex $CoreIndex -SmokeMode $Smoke
        $sha = Invoke-GitChecked -GitArgs @('rev-parse', 'HEAD') -WorkingDir $repoRoot
        $dirtyText = Invoke-GitChecked -GitArgs @('status', '--porcelain') -WorkingDir $repoRoot
        $dirty = 0
        if ($dirtyText.Length -gt 0) { $dirty = 1 }

        $exe = Build-PerfBenchBinary -ManifestPath (Join-Path $repoRoot 'Cargo.toml') -RepoWorkingDir $repoRoot `
            -TargetDir (Get-BenchSideTargetDir -TargetRoot $targetRootResolved -Side 'candidate') -RustFlags $rustFlags
        $outDir = Join-Path $repoRoot 'target\bench-results'
        [void](New-Item -ItemType Directory -Path $outDir -Force)
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $csvPath = Join-Path $outDir "quick-$stamp.csv"

        Write-Host "Running pinned perf-bench (mode=$Mode, Smoke=$Smoke)..."
        $table = Invoke-PerfBenchOnce -ExePath $exe -OutCsv $csvPath -RepoWorkingDir $repoRoot -GitSha $sha -GitDirty $dirty `
            -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode ([bool]$Smoke)
        $label = "$($sha.Substring(0, 7)) (dirty=$dirty)"
        Write-Host (Format-BenchQuickMarkdown -Table $table -Label $label -RustcVersion $rustcVersion -TargetCpu $TargetCpu)
        Write-Host "Raw CSV: $csvPath"
        return
    }

    if ($Mode -eq 'Compare') {
        Write-EnvironmentNotes -TargetCpu $TargetCpu -CoreIndex $CoreIndex -SmokeMode $Smoke

        # Verify BaseRef exists and resolve merge-base without touching working tree.
        $baseVerify = Invoke-NativeProcess -FilePath 'git' -Arguments @('rev-parse', '--verify', "$BaseRef^{commit}") -WorkingDirectory $repoRoot -TimeoutSeconds 60
        if ($baseVerify.ExitCode -ne 0) {
            throw "BaseRef '$BaseRef' does not resolve to a commit. Run 'git fetch origin develop' first or pass -BaseRef <ref>."
        }
        $mergeBaseSha = Invoke-GitChecked -GitArgs @('merge-base', 'HEAD', $BaseRef) -WorkingDir $repoRoot
        $shortBase = $mergeBaseSha.Substring(0, 7)

        # Auto-overlay when the base commit predates perf-bench so Compare works out of the box on early PRs.
        $hasBaseHarness = $true
        $checkHarness = Invoke-NativeProcess -FilePath 'git' -Arguments @('cat-file', '-e', "${mergeBaseSha}:src/bin/perf_bench/main.rs") -WorkingDirectory $repoRoot -TimeoutSeconds 60
        if ($checkHarness.ExitCode -ne 0) { $hasBaseHarness = $false }
        $useOverlay = [bool]$OverlayHarness -or -not $hasBaseHarness
        if (-not $hasBaseHarness -and -not $OverlayHarness) {
            Write-Host "Base commit $shortBase predates perf-bench; automatically overlaying the candidate's perf-bench harness onto base source (identical harness on both sides)."
        }

        # Warn when scenario/harness files changed on candidate relative to base (non-overlay) because timing deltas could reflect harness changes.
        if (-not $useOverlay) {
            $diffCheck = Invoke-NativeProcess -FilePath 'git' -Arguments @('diff', '--quiet', $mergeBaseSha, '--', 'src/bin/perf_bench') -WorkingDirectory $repoRoot -TimeoutSeconds 60
            if ($diffCheck.ExitCode -ne 0) {
                Write-Warning "Benchmark harness/scenario files (src/bin/perf_bench) differ between base and candidate; CPU deltas may partly reflect changed benchmark code rather than DSP changes. Use -OverlayHarness for pure DSP A/B with candidate's harness on both sides."
            }
        }

        $headSha = Invoke-GitChecked -GitArgs @('rev-parse', 'HEAD') -WorkingDir $repoRoot
        $headDirtyText = Invoke-GitChecked -GitArgs @('status', '--porcelain') -WorkingDir $repoRoot
        $headDirty = 0
        if ($headDirtyText.Length -gt 0) { $headDirty = 1 }

        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $runDir = Join-Path $repoRoot "target\bench-results\compare-$stamp"
        $runBinDir = Join-Path $runDir 'bin'
        [void](New-Item -ItemType Directory -Path $runBinDir -Force)

        $baseSrc = Initialize-BaseSnapshot -RepoRoot $repoRoot -WorkDir $WorkDir -BaseSha $mergeBaseSha -UseOverlay $useOverlay

        # Build each source tree sequentially in its own persistent Cargo target cache.
        # Only the base snapshot uses the base cache; only the current worktree uses candidate.
        $baseBuilt = Build-PerfBenchBinary -ManifestPath (Join-Path $baseSrc 'Cargo.toml') -RepoWorkingDir $baseSrc `
            -TargetDir (Get-BenchSideTargetDir -TargetRoot $targetRootResolved -Side 'base') -RustFlags $rustFlags
        $baseExe = Join-Path $runBinDir 'base-perf-bench.exe'
        Copy-Item -LiteralPath $baseBuilt -Destination $baseExe -Force

        $headBuilt = Build-PerfBenchBinary -ManifestPath (Join-Path $repoRoot 'Cargo.toml') -RepoWorkingDir $repoRoot `
            -TargetDir (Get-BenchSideTargetDir -TargetRoot $targetRootResolved -Side 'candidate') -RustFlags $rustFlags
        $headExe = Join-Path $runBinDir 'candidate-perf-bench.exe'
        Copy-Item -LiteralPath $headBuilt -Destination $headExe -Force
        $baseHash = (Get-FileHash -LiteralPath $baseExe -Algorithm SHA256).Hash
        $headHash = (Get-FileHash -LiteralPath $headExe -Algorithm SHA256).Hash
        if ($baseHash -eq $headHash) {
            Write-Warning "Base and candidate perf-bench executables are byte-identical. This is expected only when changes since base do not affect Rust code (for example, docs-only changes); otherwise it may indicate a build cache problem."
        }

        # One warm pair (untimed in comparison) to warm page caches, boost clocks, and OS scheduling before measured pairs.
        Write-Host "Running warm-up pair (discarded)..."
        $null = Invoke-PerfBenchOnce -ExePath $baseExe -OutCsv (Join-Path $runDir 'warmup_base.csv') -RepoWorkingDir $repoRoot `
            -GitSha $mergeBaseSha -GitDirty 0 -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode ([bool]$Smoke)
        $null = Invoke-PerfBenchOnce -ExePath $headExe -OutCsv (Join-Path $runDir 'warmup_head.csv') -RepoWorkingDir $repoRoot `
            -GitSha $headSha -GitDirty $headDirty -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode ([bool]$Smoke)

        $baseTables = [System.Collections.Generic.List[object]]::new()
        $headTables = [System.Collections.Generic.List[object]]::new()
        for ($i = 1; $i -le $Pairs; $i++) {
            # AB/BA counterbalancing: odd pairs run base then candidate, even pairs run candidate then base.
            $order = @('base', 'head')
            if ($i % 2 -eq 0) { $order = @('head', 'base') }
            foreach ($which in $order) {
                if ($which -eq 'base') {
                    $csv = Join-Path $runDir "pair${i}_base.csv"
                    $t = Invoke-PerfBenchOnce -ExePath $baseExe -OutCsv $csv -RepoWorkingDir $repoRoot `
                        -GitSha $mergeBaseSha -GitDirty 0 -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode ([bool]$Smoke)
                    $baseTables.Add($t)
                } else {
                    $csv = Join-Path $runDir "pair${i}_head.csv"
                    $t = Invoke-PerfBenchOnce -ExePath $headExe -OutCsv $csv -RepoWorkingDir $repoRoot `
                        -GitSha $headSha -GitDirty $headDirty -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode ([bool]$Smoke)
                    $headTables.Add($t)
                }
            }
            Write-Host "Completed pair $i/$Pairs (order: $($order -join ' -> '))"
        }

        $summary = Build-BenchComparisonSummary -BaseTables $baseTables.ToArray() -HeadTables $headTables.ToArray() `
            -ThresholdPct $ThresholdPct -NoiseFloorPct $NoiseFloorPct

        $baseSubject = Invoke-GitChecked -GitArgs @('log', '-1', '--format=%s', $mergeBaseSha) -WorkingDir $repoRoot
        $baseLabel = "$shortBase - $baseSubject"
        $branchName = Invoke-GitChecked -GitArgs @('rev-parse', '--abbrev-ref', 'HEAD') -WorkingDir $repoRoot
        $headLabel = "$($headSha.Substring(0, 7)) ($branchName, dirty=$headDirty)"
        if ($useOverlay) { $baseLabel = "$baseLabel [candidate harness overlaid]" }

        $markdown = Format-BenchComparisonMarkdown -Summary $summary -BaseLabel $baseLabel -HeadLabel $headLabel `
            -RustcVersion $rustcVersion -TargetCpu $TargetCpu -CoreIndex $CoreIndex -Pairs $Pairs -ThresholdPct $ThresholdPct

        $mdPath = Join-Path $runDir 'summary.md'
        $csvSummaryPath = Join-Path $runDir 'comparison.csv'
        [System.IO.File]::WriteAllText($mdPath, $markdown, (New-Object System.Text.UTF8Encoding($false)))
        Export-BenchCsv -Rows $summary.Scenarios -Path $csvSummaryPath

        Write-Host ''
        Write-Host $markdown
        $regressedCount = @($summary.Scenarios | Where-Object { $_.Verdict -eq 'Regressed' }).Count
        $improvedCount = @($summary.Scenarios | Where-Object { $_.Verdict -eq 'Improved' }).Count
        Write-Host "Summary: $regressedCount regressed, $improvedCount improved; memory changed: $($summary.AnyMemoryChange); callback allocation regression: $($summary.AnyAllocRegression)."
        Write-Host "Saved report: $mdPath"
        Write-Host "Raw run CSVs: $runDir"

        if ($FailOnRegression) {
            $memoryIncreased = @($summary.Memory | Where-Object { $_.Verdict -eq 'MemoryIncreased' }).Count -gt 0
            if ($summary.AnyCpuRegression -or $summary.AnyAllocRegression -or $memoryIncreased) {
                exit 1
            }
        }
        return
    }

    if ($Mode -eq 'Record') {
        $dirtyText = Invoke-GitChecked -GitArgs @('status', '--porcelain') -WorkingDir $repoRoot
        if ($dirtyText.Length -gt 0 -and -not $AllowDirtyRecord) {
            throw "Working tree is not clean; commit or stash changes before recording a reference run (or pass -AllowDirtyRecord explicitly)."
        }
        $branch = Invoke-GitChecked -GitArgs @('rev-parse', '--abbrev-ref', 'HEAD') -WorkingDir $repoRoot
        if ($branch -ne 'develop' -and -not $AllowDirtyRecord) {
            Write-Warning "Recording from branch '$branch' (expected 'develop' for reference history). Row records branch name."
        }

        Write-EnvironmentNotes -TargetCpu $TargetCpu -CoreIndex $CoreIndex -SmokeMode $false
        $sha = Invoke-GitChecked -GitArgs @('rev-parse', 'HEAD') -WorkingDir $repoRoot
        $exe = Build-PerfBenchBinary -ManifestPath (Join-Path $repoRoot 'Cargo.toml') -RepoWorkingDir $repoRoot `
            -TargetDir (Get-BenchSideTargetDir -TargetRoot $targetRootResolved -Side 'candidate') -RustFlags $rustFlags
        $outDir = Join-Path $repoRoot 'target\bench-results'
        [void](New-Item -ItemType Directory -Path $outDir -Force)
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $csvPath = Join-Path $outDir "record-$stamp.csv"

        Write-Host "Recording pinned reference run..."
        $table = Invoke-PerfBenchOnce -ExePath $exe -OutCsv $csvPath -RepoWorkingDir $repoRoot -GitSha $sha -GitDirty 0 `
            -TargetCpu $TargetCpu -RustcVersion $rustcVersion -CoreIndex $CoreIndex -SmokeMode $false
        $recordedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        $historyRows = @(New-BenchHistoryRows -Table $table -RecordedAtUtc $recordedAt -CommitSha $sha -Branch $branch `
            -Rustc $rustcVersion -TargetCpu $TargetCpu -CoreIndex $CoreIndex)

        $historyFile = Join-Path $HistoryDir 'develop-history.csv'
        Add-BenchHistoryRecords -HistoryFile $historyFile -Rows $historyRows
        $totalRows = @(Import-Csv -LiteralPath $historyFile -Delimiter ',').Count
        Write-Host "Appended $($historyRows.Count) metric rows for $sha to $historyFile ($totalRows total rows)."
        Write-Host "Run scripts/bench.ps1 -Mode History to view trends and step increases."
        return
    }

    if ($Mode -eq 'History') {
        $historyFile = Join-Path $HistoryDir 'develop-history.csv'
        if (-not (Test-Path -LiteralPath $historyFile)) {
            Write-Host "No history CSV found at $historyFile yet. Run scripts/bench.ps1 -Mode Record on develop first."
            return
        }
        $allRows = @(Import-Csv -LiteralPath $historyFile -Delimiter ',')
        $metricRows = @($allRows | Where-Object { $_.metric -eq 'core_pct_median' })
        if ($metricRows.Count -eq 0) {
            Write-Host "History file $historyFile contains no core_pct_median rows."
            return
        }

        $last = $metricRows[$metricRows.Count - 1]
        $envRustc = [string]$last.rustc
        $envCpu = [string]$last.target_cpu
        $envCore = [string]$last.core_index

        $matchingCommits = @()
        foreach ($r in $metricRows) {
            $sha = [string]$r.commit_sha
            if ([string]$r.rustc -eq $envRustc -and [string]$r.target_cpu -eq $envCpu -and [string]$r.core_index -eq $envCore) {
                if (-not $matchingCommits.Contains($sha)) { $matchingCommits += $sha }
            }
        }

        $firstWindowIdx = [Math]::Max(0, $matchingCommits.Count - $HistoryCount)
        $windowShas = @($matchingCommits[$firstWindowIdx..($matchingCommits.Count - 1)])
        $windowRows = @($metricRows | Where-Object {
            $sha = [string]$_.commit_sha
            [string]$_.rustc -eq $envRustc -and [string]$_.target_cpu -eq $envCpu -and [string]$_.core_index -eq $envCore -and ($windowShas -contains $sha)
        })
        $steps = @(Get-BenchHistorySteps -Rows $windowRows -Metric 'core_pct_median' -ThresholdPct $ThresholdPct)
        $excludedCount = $metricRows.Count - $windowRows.Count

        $markdown = Format-BenchHistoryMarkdown -Steps $steps -CommitCount $windowShas.Count -ExcludedEnvironmentCount $excludedCount `
            -Rustc $envRustc -TargetCpu $envCpu -CoreIndex $envCore -ThresholdPct $ThresholdPct
        Write-Host $markdown

        $outDir = Join-Path $repoRoot 'target\bench-results'
        [void](New-Item -ItemType Directory -Path $outDir -Force)
        $outPath = Join-Path $outDir ('history-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.md')
        [System.IO.File]::WriteAllText($outPath, $markdown, (New-Object System.Text.UTF8Encoding($false)))
        Write-Host "Saved history report: $outPath"
        return
    }
} finally {
    Pop-Location
}
