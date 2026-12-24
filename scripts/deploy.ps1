# Builds the site and publishes it to the gh-pages branch, which GitHub Pages serves.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path $PSScriptRoot
$out = Join-Path ([IO.Path]::GetTempPath()) "castle-map-pages-$PID"

Push-Location $root
try {
    cargo test --lib
    if ($LASTEXITCODE) { throw 'Tests failed; nothing was published.' }
    trunk build --release
    if ($LASTEXITCODE) { throw 'Build failed; nothing was published.' }

    git fetch origin gh-pages
    git worktree add --detach $out origin/gh-pages
    if ($LASTEXITCODE) { throw 'Could not check out gh-pages.' }
    git -C $out rm -rq .
    Get-ChildItem dist -Force | Where-Object Name -NotLike '.*' | Copy-Item -Destination $out -Recurse
    git -C $out add -A
    git -C $out commit -m "Deploy $(git rev-parse --short HEAD)"
    git -C $out push origin HEAD:gh-pages
    if ($LASTEXITCODE) { throw 'Push failed; the live site is unchanged.' }
}
finally {
    if (Test-Path $out) { git worktree remove --force $out }
    Pop-Location
}
