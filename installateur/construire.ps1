# Construit l'installateur de Cryo : installateur\sortie\Cryo-<version>-installation.exe
#
#   powershell -ExecutionPolicy Bypass -File installateur\construire.ps1
#
# 1. ferme Cryo s'il tourne (sinon cryo.exe ne peut pas être remplacé) ;
# 2. compile Cryo (cargo build --release) ;
# 3. construit l'auxiliaire des capteurs s'il manque (outils\lhm) ;
# 4. installe Inno Setup s'il manque (winget), puis compile cryo.iss.

$ErrorActionPreference = 'Stop'
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$racine = Resolve-Path (Join-Path $ici '..')
Set-Location $racine
function Etape($t) { Write-Host "`n== $t" -ForegroundColor Cyan }

# Version de Cryo, demandée à Cargo (« ...#0.1.0 » ou « ...#cryo@0.1.0 »).
# Lire le Cargo.toml à la main ne marche pas : la version y vient du
# workspace, et la première ligne « version = » est celle d'une dépendance.
$version = ((cargo pkgid -p cryo) -split '[#@]')[-1].Trim()
if ($version -notmatch '^\d+\.\d+\.\d+') { throw "Version de Cryo illisible : $version" }
Write-Host "Cryo $version"

Etape 'Fermeture de Cryo'
$p = Get-Process cryo, cryo-capteurs -ErrorAction SilentlyContinue
if ($p) {
    try { $p | Stop-Process -Force; Start-Sleep -Milliseconds 800 }
    catch { throw "Cryo tourne en administrateur : quitte-le (icône près de l'horloge > Quitter) ou lance ce script dans un PowerShell administrateur." }
}

Etape 'Compilation de Cryo'
cargo build --release -p cryo
if ($LASTEXITCODE -ne 0) { throw 'cargo build a échoué' }

if (-not (Test-Path 'outils\lhm\cryo-capteurs.exe')) {
    Etape 'Auxiliaire des capteurs'
    & powershell -ExecutionPolicy Bypass -File 'outils\capteurs\construire.ps1'
    if ($LASTEXITCODE -ne 0) { Write-Warning "Auxiliaire non construit : l'installateur sera fait sans les températures." }
}

Etape 'Inno Setup'
$iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
          "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    Write-Host '  Inno Setup absent : installation avec winget…'
    winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements
    $iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
              "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $iscc) { throw 'Inno Setup introuvable : installe-le depuis https://jrsoftware.org/isdl.php puis relance.' }
}
Write-Host "  $iscc"

Etape "Création de l'installateur"
& $iscc "/DVersion=$version" (Join-Path $ici 'cryo.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC a échoué' }
$sortie = Join-Path $ici "sortie\Cryo-$version-installation.exe"
Write-Host "`nInstallateur prêt : $sortie" -ForegroundColor Green
