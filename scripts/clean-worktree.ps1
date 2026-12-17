param(
    [Parameter(Mandatory = $true)]
    [string] $WorktreePath
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $WorktreePath -PathType Container)) {
    throw "Worktree directory does not exist: $WorktreePath"
}

$worktreeRoot = & git -C $WorktreePath rev-parse --show-toplevel
if ($LASTEXITCODE -ne 0) {
    throw "Not a Git worktree: $WorktreePath"
}
if ([System.IO.Path]::GetFullPath($worktreeRoot).TrimEnd('\', '/') -ne
    [System.IO.Path]::GetFullPath($WorktreePath).TrimEnd('\', '/')) {
    throw "Specify the worktree root, not a subdirectory: $WorktreePath"
}

$changes = & git -C $WorktreePath status --porcelain --untracked-files=normal
if ($LASTEXITCODE -ne 0) {
    throw "Could not check worktree status: $WorktreePath"
}
if ($changes) {
    throw "Worktree has uncommitted or untracked changes. Commit, stash, or remove them before continuing: $WorktreePath"
}

& git -C $WorktreePath fetch origin develop
if ($LASTEXITCODE -ne 0) {
    throw 'Failed to fetch origin/develop; no branches were deleted.'
}

& git -C $WorktreePath switch --detach origin/develop
if ($LASTEXITCODE -ne 0) {
    throw 'Failed to switch the worktree; no branches were deleted.'
}

$branchLines = & git -C $WorktreePath for-each-ref --merged=origin/develop --format='%(refname:short)%09%(worktreepath)' refs/heads
if ($LASTEXITCODE -ne 0) {
    throw 'Failed to list merged branches; no branches were deleted.'
}

$branches = @(
    foreach ($line in $branchLines) {
        $parts = $line -split "`t", 2
        if ($parts[0] -ne 'develop' -and ($parts.Count -eq 1 -or -not $parts[1])) {
            $parts[0]
        }
    }
)

if ($branches.Count -eq 0) {
    Write-Host 'No eligible local merged branches to delete.'
    exit 0
}

Write-Host 'The following local branches are merged into origin/develop and are not checked out:'
$branches | ForEach-Object { Write-Host "  $_" }
$answer = Read-Host 'Delete these branches? Type yes to confirm'
if ($answer -cne 'yes') {
    Write-Host 'Branch deletion cancelled.'
    exit 0
}

$failed = @()
foreach ($branch in $branches) {
    & git -C $WorktreePath branch -d -- $branch
    if ($LASTEXITCODE -ne 0) {
        $failed += $branch
    }
}
if ($failed.Count -gt 0) {
    throw "Failed to delete branches: $($failed -join ', '). Check their upstream and worktree status."
}
