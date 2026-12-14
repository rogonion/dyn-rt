# dyn-rt task wrapper (windows, gradlew-style): ensures a nushell binary is
# available and runs the repo-root tasks.nu with the given task arguments.
#
#   .\taskw.ps1 <task>     e.g. .\taskw.ps1 check   .\taskw.ps1 rs test
#
# Binary resolution order:
#   1. $env:NU_BIN        - explicit override
#   2. .nushell\nu.exe    - previously downloaded pinned binary (gitignored)
#   3. nu on PATH         - system install, if any
#   4. download           - pinned NU_VERSION from GitHub releases into .nushell\
#
# Set TASKW_SKIP_EXEC=1 to only resolve/prepare the binary and print the command
# without executing it.

$NU_VERSION = "0.114.1"
$REPO_ROOT = $PSScriptRoot
$NU_DIR = Join-Path $REPO_ROOT ".nushell"
$TASKS = Join-Path $REPO_ROOT "tasks.nu"

function Resolve-Nu {
  if ($env:NU_BIN -and (Test-Path $env:NU_BIN)) { return $env:NU_BIN }
  $cached = Join-Path $NU_DIR "nu.exe"
  if (Test-Path $cached) { return $cached }
  $onPath = Get-Command nu -ErrorAction SilentlyContinue
  if ($onPath) { return $onPath.Source }
  return Download-Nu
}

function Download-Nu {
  $arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "aarch64" } else { "x86_64" }
  $target = "${arch}-pc-windows-msvc"
  $asset = "nu-${NU_VERSION}-${target}.zip"
  $url = "https://github.com/nushell/nushell/releases/download/${NU_VERSION}/${asset}"

  Write-Host "taskw: downloading nushell ${NU_VERSION} (${target}) -> ${NU_DIR}\" 
  New-Item -ItemType Directory -Force -Path $NU_DIR | Out-Null
  $archive = Join-Path $NU_DIR $asset
  Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
  $extract = Join-Path $NU_DIR "nu-${NU_VERSION}-${target}"
  Expand-Archive -Path $archive -DestinationPath $extract -Force
  Move-Item -Force (Join-Path $extract "nu.exe") (Join-Path $NU_DIR "nu.exe")
  Remove-Item -Recurse -Force $archive, $extract
  return (Join-Path $NU_DIR "nu.exe")
}

$nu = Resolve-Nu
if ($env:TASKW_SKIP_EXEC -eq "1") {
  Write-Host "taskw: & $nu $TASKS $args"
  exit 0
}
# tasks.nu dispatches per-module tasks by path relative to the repo root, and
# re-execs nu on leaf tasks.nu files — export the resolved binary for that.
$env:TASKW_NU = $nu
Set-Location $REPO_ROOT
& $nu $TASKS @args
exit $LASTEXITCODE
