# Publish a signed build to the owner's private repository. No credentials in command lines.
[CmdletBinding()]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$repo='XM114514/Codex-Box'
$version=(Get-Content -Raw tauri.conf.json|ConvertFrom-Json).version
$tag="v$version"
if ($version -notmatch '^\d+\.\d+\.\d+$') {throw 'Invalid version'}
if ((git remote get-url --push origin) -cne "https://github.com/$repo.git" -or (git branch --show-current) -ne 'main'){throw 'Check branch and remote'}
if ((gh repo view $repo --json visibility -q .visibility) -cne 'PRIVATE'){throw 'Only private releases are supported'}
$sha=git rev-parse HEAD
if ((git status --porcelain) -or $sha -ne (gh api "repos/$repo/commits/main" --jq .sha)){throw 'Push main and ensure a clean work tree first'}
if ((git tag -l $tag) -or (git ls-remote --tags origin "refs/tags/$tag")) {throw 'Tag exists'}
if (!$SkipBuild) {
    python android/build.py .work/client.apk
    if ($LASTEXITCODE) {throw 'Android build failed'}
}
$apks=@(Get-ChildItem -LiteralPath "release/$version" -Filter 'CodexBox-*.apk' -File)
if ($apks.Count -ne 1) {throw 'Expected a single signed Android build'}
$apk=$apks[0].FullName
$notes="Codex Box $tag | Windows x64 + Android | $sha"
gh release create $tag $apk --repo $repo --draft --target $sha --title "Codex Box $tag" --notes $notes
if ($LASTEXITCODE) {throw 'Draft failed'}
git tag $tag $sha
if ($LASTEXITCODE) {throw 'Tag failed'}
git push origin "refs/tags/$tag"
if ($LASTEXITCODE) {throw 'Tag push failed'}
Write-Output "Monitor https://github.com/$repo/actions"
