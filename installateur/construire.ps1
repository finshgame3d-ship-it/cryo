# Construit l'installateur de Cryo : installateur\sortie\Cryo-<version>-installation.exe
#
#   powershell -ExecutionPolicy Bypass -File installateur\construire.ps1
#
# 1. ferme Cryo s'il tourne (sinon cryo.exe ne peut pas être remplacé) ;
# 2. compile Cryo (cargo build --release) ;
# 3. construit l'auxiliaire des capteurs s'il manque (outils\lhm) ;
# 4. télécharge le moteur RGB (OpenRGB, GPL-2) et le pilote PawnIO s'ils manquent ;
# 5. installe Inno Setup s'il manque (winget), puis compile cryo.iss.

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

# Reconstruit l'auxiliaire s'il manque ou si sa source a changé
$aux = 'outils\lhm\cryo-capteurs.exe'
$perime = (-not (Test-Path $aux)) -or ((Get-Item 'outils\capteurs\CryoCapteurs.cs').LastWriteTime -gt (Get-Item $aux).LastWriteTime)
if ($perime) {
    Etape 'Auxiliaire des capteurs'
    & powershell -ExecutionPolicy Bypass -File 'outils\capteurs\construire.ps1'
    if ($LASTEXITCODE -ne 0) { Write-Warning "Auxiliaire non construit : l'installateur sera fait sans les températures." }
}

Etape 'Moteur RGB (OpenRGB) et pilote PawnIO'
# Gardés en cache dans installateur\telechargements (ignoré par git).
$cache = Join-Path $ici 'telechargements'
New-Item -ItemType Directory -Force $cache | Out-Null
$versionOpenRgb = '1.1'
$urlOpenRgb = "https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_$versionOpenRgb/OpenRGB_${versionOpenRgb}_Windows_64_8e16de2.zip"
$dossierOpenRgb = Join-Path $cache 'openrgb'
if (-not (Test-Path (Join-Path $dossierOpenRgb 'OpenRGB.exe'))) {
    $zip = Join-Path $cache 'openrgb.zip'
    Write-Host "  téléchargement d'OpenRGB $versionOpenRgb…"
    Invoke-WebRequest $urlOpenRgb -OutFile $zip -UseBasicParsing
    $tmp = Join-Path $cache 'openrgb-zip'
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    Expand-Archive $zip $tmp -Force
    # Le zip contient un sous-dossier : on prend celui qui a OpenRGB.exe
    $exe = Get-ChildItem $tmp -Recurse -Filter 'OpenRGB.exe' | Select-Object -First 1
    if (-not $exe) { throw "OpenRGB.exe absent du zip $urlOpenRgb" }
    Remove-Item $dossierOpenRgb -Recurse -Force -ErrorAction SilentlyContinue
    Move-Item $exe.DirectoryName $dossierOpenRgb
    Remove-Item $tmp, $zip -Recurse -Force -ErrorAction SilentlyContinue
    # Licence GPL-2 d'OpenRGB et lien vers son code source (exigés pour le redistribuer)
    Invoke-WebRequest 'https://codeberg.org/OpenRGB/OpenRGB/raw/branch/master/LICENSE' -OutFile (Join-Path $dossierOpenRgb 'LICENSE-OpenRGB.txt') -UseBasicParsing
    Set-Content (Join-Path $dossierOpenRgb 'SOURCE-OpenRGB.txt') -Encoding UTF8 -Value @(
        "OpenRGB $versionOpenRgb, logiciel libre sous licence GNU GPL version 2, redistribué sans modification avec Cryo.",
        "Code source : https://codeberg.org/OpenRGB/OpenRGB/src/tag/release_$versionOpenRgb",
        "Binaire d'origine : $urlOpenRgb")
}
Write-Host "  OpenRGB : $dossierOpenRgb"
$pawnio = Join-Path $cache 'PawnIO_setup.exe'
if (-not (Test-Path $pawnio)) {
    Write-Host '  téléchargement de PawnIO…'
    try { Invoke-WebRequest 'https://github.com/namazso/PawnIO.Setup/releases/latest/download/PawnIO_setup.exe' -OutFile $pawnio -UseBasicParsing }
    catch { Write-Warning "PawnIO non téléchargé ($_) : l'installateur sera fait sans (RGB de la RAM indisponible)." }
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
