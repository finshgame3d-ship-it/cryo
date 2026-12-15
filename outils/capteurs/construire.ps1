# Construit l'auxiliaire cryo-capteurs.exe (lecture des capteurs).
#
#   powershell -ExecutionPolicy Bypass -File outils\capteurs\construire.ps1
#
# 1. télécharge LibreHardwareMonitor (version .NET Framework 4.7.2) depuis GitHub ;
# 2. compile CryoCapteurs.cs avec le csc.exe fourni dans Windows (aucun SDK) ;
# 3. vérifie que la lecture fonctionne.
# Résultat : outils\lhm\cryo-capteurs.exe (+ les DLL de LibreHardwareMonitor).

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$racine = Resolve-Path (Join-Path $ici '..\..')
$sortie = Join-Path $racine 'outils\lhm'
$source = Join-Path $ici 'CryoCapteurs.cs'

function Etape($t) { Write-Host "`n== $t" -ForegroundColor Cyan }

# --- 1. Compilateur C# de Windows ------------------------------------------
Etape 'Compilateur C# (.NET Framework, inclus dans Windows)'
$fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$csc = Join-Path $fw 'csc.exe'
if (-not (Test-Path $csc)) { throw "csc.exe introuvable dans $fw : .NET Framework 4.7.2+ est-il installé ?" }
Write-Host "  $csc"

# --- 2. LibreHardwareMonitor ------------------------------------------------
if (Test-Path (Join-Path $sortie 'LibreHardwareMonitorLib.dll')) {
    Etape 'LibreHardwareMonitor déjà téléchargé (supprime outils\lhm pour le mettre à jour)'
} else {
    Etape 'Téléchargement de LibreHardwareMonitor (dernière version, GitHub)'
    $rel = Invoke-RestMethod 'https://api.github.com/repos/LibreHardwareMonitor/LibreHardwareMonitor/releases/latest' `
           -Headers @{ 'User-Agent' = 'Cryo' }
    Write-Host "  version $($rel.tag_name)"
    $zips = @($rel.assets | Where-Object { $_.name -like '*.zip' })
    # On veut la version .NET Framework 4.7.2 (la bibliothèque doit se charger
    # dans un programme .NET Framework) : on essaie les archives dans l'ordre.
    $ordre = @($zips | Where-Object { $_.name -match 'net4|framework' }) +
             @($zips | Where-Object { $_.name -notmatch 'net4|framework|net1\d|avalonia|linux|arm' }) +
             @($zips | Where-Object { $_.name -match 'net1\d' -and $_.name -notmatch 'avalonia|linux|arm' })
    $tmp = Join-Path $env:TEMP ('cryo-lhm-' + [guid]::NewGuid())
    $trouve = $false
    foreach ($a in $ordre) {
        Write-Host "  essai : $($a.name)"
        $zip = "$tmp.zip"
        Invoke-WebRequest $a.browser_download_url -OutFile $zip -Headers @{ 'User-Agent' = 'Cryo' }
        if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
        Expand-Archive $zip $tmp -Force
        Remove-Item $zip -Force
        $lib = Get-ChildItem $tmp -Recurse -Filter 'LibreHardwareMonitorLib.dll' | Select-Object -First 1
        $netcore = Get-ChildItem $tmp -Recurse -Filter '*.runtimeconfig.json' | Select-Object -First 1
        if ($lib -and -not $netcore) {
            New-Item -ItemType Directory -Force $sortie | Out-Null
            Copy-Item (Join-Path $lib.DirectoryName '*.dll') $sortie -Force
            $cfg = Get-ChildItem $lib.DirectoryName -Filter 'LibreHardwareMonitor.exe.config' | Select-Object -First 1
            if ($cfg) { Copy-Item $cfg.FullName (Join-Path $sortie 'cryo-capteurs.exe.config') -Force }
            $trouve = $true
            break
        }
        Write-Host '    (pas la version .NET Framework, suivante)'
    }
    if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
    if (-not $trouve) { throw 'Aucune archive .NET Framework 4.7.2 de LibreHardwareMonitor trouvée dans la dernière version.' }
    Write-Host "  DLL copiées dans $sortie"
}

# --- 3. Compilation ---------------------------------------------------------
Etape 'Compilation de cryo-capteurs.exe'
$exe = Join-Path $sortie 'cryo-capteurs.exe'
$refs = @('/r:' + (Join-Path $sortie 'LibreHardwareMonitorLib.dll'))
$ns = Join-Path $fw 'netstandard.dll'
if (Test-Path $ns) { $refs += "/r:$ns" }
& $csc /nologo /target:exe /platform:x64 /optimize+ /langversion:5 "/out:$exe" $refs $source
if ($LASTEXITCODE -ne 0) {
    Write-Host '  nouvel essai en référençant toutes les DLL…' -ForegroundColor Yellow
    $refs = @(Get-ChildItem $sortie -Filter '*.dll' | ForEach-Object { '/r:' + $_.FullName })
    if (Test-Path $ns) { $refs += "/r:$ns" }
    & $csc /nologo /target:exe /platform:x64 /optimize+ /langversion:5 "/out:$exe" $refs $source
    if ($LASTEXITCODE -ne 0) { throw 'La compilation a échoué (messages ci-dessus).' }
}
if (-not (Test-Path (Join-Path $sortie 'cryo-capteurs.exe.config'))) {
    Set-Content (Join-Path $sortie 'cryo-capteurs.exe.config') -Encoding UTF8 -Value @'
<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <startup><supportedRuntime version="v4.0" sku=".NETFramework,Version=v4.7.2" /></startup>
</configuration>
'@
}
Write-Host "  $exe"

# --- 4. Vérifications -------------------------------------------------------
Etape 'Essai de lecture'
$lignes = & $exe --une-fois
$info = ($lignes | Select-Object -First 1)
$n = ([regex]::Matches(($lignes -join "`n"), '"id":')).Count
Write-Host "  $n capteurs lus." -ForegroundColor Green
if ($info -match '"pawnio":"oui"') { Write-Host '  pilote PawnIO : installé' -ForegroundColor Green }
elseif ($info -match '"pawnio":"non"') { Write-Host '  pilote PawnIO : absent → installe-le depuis https://pawnio.eu (CPU et ventilateurs)' -ForegroundColor Yellow }
if ($info -match '"admin":false') {
    Write-Host '  PowerShell non administrateur : le CPU et les ventilateurs ne seront lisibles' -ForegroundColor Yellow
    Write-Host '  qu''en lançant Cryo en administrateur (clic droit → Exécuter en tant qu''administrateur).' -ForegroundColor Yellow
}
Write-Host "`nTerminé. Lance maintenant :  target\release\cryo-test.exe --capteurs"
