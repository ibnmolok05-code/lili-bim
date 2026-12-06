# Lili BIM: what the build needs, installed when it is missing.
#
# build.cmd runs this before it builds. Nothing here reports a missing tool and
# stops: each one is installed, with winget where winget is there, and with the
# tool's own installer where it is not. It exits 0 only when the build can go on.
#
# What the build needs:
#   Rust 1.95 or newer, the MSVC toolchain: rustc and cargo themselves.
#   The C++ build tools and the Windows SDK: rustc links with the MSVC linker
#   (link.exe), and a Windows machine without Visual Studio has no linker.
#   Node: tools\verify-tree.mjs checks that crates\lili-interop is the vendored
#   release it claims to be. The build works without it; the check does not.
#
# Run it by hand to install everything before a build:
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\prereqs.ps1

$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'

$script:Failed = @()

function Have($name) {
  $null -ne (Get-Command $name -ErrorAction SilentlyContinue)
}

# winget, rustup and node put themselves on PATH for the next shell, not for this
# process: read the machine and user PATH again after every install.
function Update-Path {
  $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
  $user = [Environment]::GetEnvironmentVariable('Path', 'User')
  $env:Path = ($machine, $user -join ';')
  $cargo = Join-Path $env:USERPROFILE '.cargo\bin'
  if ((Test-Path $cargo) -and ($env:Path -notlike "*$cargo*")) { $env:Path = "$cargo;$env:Path" }
  $node = Join-Path $env:ProgramFiles 'nodejs'
  if ((Test-Path $node) -and ($env:Path -notlike "*$node*")) { $env:Path = "$node;$env:Path" }
}

function Have-Winget {
  $null -ne (Get-Command 'winget' -ErrorAction SilentlyContinue)
}

# winget installs without asking; a machine-wide package needs elevation, and a
# script started from a normal prompt has none, so the installer is asked for it.
function Install-WithWinget($id, $extra) {
  if (-not (Have-Winget)) { return }
  $wgArgs = @('install', '--id', $id, '-e', '--source', 'winget',
    '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity')
  if ($extra) { $wgArgs += $extra }
  Write-Host "  winget install --id $id"
  & winget @wgArgs | Out-Host
  if ($LASTEXITCODE -eq 0) { Update-Path; return }

  Write-Host '  That needs elevation: asking for it in a separate window.'
  $quoted = ($wgArgs | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
  try {
    Start-Process -Wait -Verb RunAs -FilePath 'winget' -ArgumentList $quoted
  } catch {
    Write-Host "  Elevation was refused: $_"
  }
  Update-Path
}

function Get-File($url, $path) {
  Write-Host "  downloading $url"
  try {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $path
    return (Test-Path $path)
  } catch {
    Write-Host "  the download failed: $_"
    return $false
  }
}

# rustc links with link.exe from the C++ build tools. vswhere names the
# installations; asking it for the VC tools component is what tells them apart
# from a Visual Studio that cannot link.
function Have-Msvc {
  $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
  if (-not (Test-Path $vswhere)) { return $false }
  $found = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
  return [bool]($found -and $found.Trim())
}

Write-Host '=== what the build needs ==='

# ---- Rust ------------------------------------------------------------------
Update-Path
if (-not (Have 'cargo')) {
  Write-Host 'Rust is missing.'
  Install-WithWinget 'Rustlang.Rustup' @()
  Update-Path
}
if (-not (Have 'cargo')) {
  # No winget, or winget could not do it: rustup's own installer, which needs no
  # administrator and puts rustc and cargo in the user's profile.
  Write-Host '  Installing Rust with rustup-init.'
  $init = Join-Path $env:TEMP 'rustup-init.exe'
  if (Get-File 'https://win.rustup.rs/x86_64' $init) {
    & $init -y --default-toolchain stable --profile minimal | Out-Host
    Update-Path
  }
}
if (-not (Have 'cargo')) {
  $script:Failed += 'Rust (rustc and cargo)'
} else {
  # A rustup with no toolchain is no use: install stable and make it the
  # default. A cargo that came without rustup is left alone.
  if (Have 'rustup') {
    $toolchains = (& rustup toolchain list 2>$null) -join "`n"
    if ($toolchains -notmatch 'stable') {
      Write-Host 'Rust is installed but has no stable toolchain: installing it.'
      & rustup toolchain install stable --profile minimal | Out-Host
    }
    & rustup default stable | Out-Host
  }
  Update-Path
  $rustcVersion = (& rustc --version 2>$null)
  Write-Host "  $rustcVersion"
}

# ---- the C++ build tools and the Windows SDK -------------------------------
if (Have-Msvc) {
  Write-Host 'The C++ build tools are there.'
} else {
  Write-Host 'The C++ build tools are missing: rustc has no linker without them.'
  Install-WithWinget 'Microsoft.VisualStudio.2022.BuildTools' @(
    '--override', '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
  if (-not (Have-Msvc)) {
    Write-Host '  Installing the build tools with their own installer.'
    $vs = Join-Path $env:TEMP 'vs_BuildTools.exe'
    if (Get-File 'https://aka.ms/vs/17/release/vs_BuildTools.exe' $vs) {
      Start-Process -Wait -FilePath $vs -ArgumentList (
        '--quiet', '--wait', '--norestart',
        '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--includeRecommended')
    }
  }
  if (-not (Have-Msvc)) { $script:Failed += 'the C++ build tools (Visual Studio Build Tools with the VCTools workload)' }
}

# ---- Node ------------------------------------------------------------------
if (Have 'node') {
  Write-Host "Node is there: $(& node --version 2>$null)"
} else {
  Write-Host 'Node is missing: it runs the check on the vendored crate.'
  Install-WithWinget 'OpenJS.NodeJS.LTS' @()
  if (-not (Have 'node')) {
    Write-Host '  Installing Node with its own installer.'
    try {
      $releases = Invoke-RestMethod -Uri 'https://nodejs.org/dist/index.json'
      $lts = $releases | Where-Object { $_.lts } | Select-Object -First 1
      $name = "node-$($lts.version)-x64.msi"
      $msi = Join-Path $env:TEMP $name
      if (Get-File "https://nodejs.org/dist/$($lts.version)/$name" $msi) {
        Start-Process -Wait -FilePath 'msiexec.exe' -ArgumentList ('/i', $msi, '/qn', '/norestart')
        Update-Path
      }
    } catch {
      Write-Host "  The Node download failed: $_"
    }
  }
  if (-not (Have 'node')) { $script:Failed += 'Node (the vendored-crate check)' }
}

Write-Host ''
if ($script:Failed.Count -gt 0) {
  Write-Host 'Could not install:'
  foreach ($item in $script:Failed) { Write-Host "  $item" }
  Write-Host ''
  Write-Host 'Install that by hand and run build.cmd again. Everything else is in place.'
  exit 1
}
Write-Host 'Everything the build needs is in place.'
exit 0
