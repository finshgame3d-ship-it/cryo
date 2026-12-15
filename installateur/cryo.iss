; Installateur de Cryo (Inno Setup 6)
; Ne pas compiler à la main : lancer installateur\construire.ps1, qui compile
; Cryo, l'auxiliaire des capteurs, puis ce script.

#ifndef Version
  #define Version "0.1.0"
#endif

[Setup]
AppId={{7D2ABE1B-84E9-4D77-9641-8B6EE18DA87A}
AppName=Cryo
AppVersion={#Version}
AppVerName=Cryo {#Version}
AppPublisher=hexa_dev
AppPublisherURL=https://github.com/finshgame3d-ship-it/cryo
AppSupportURL=https://github.com/finshgame3d-ship-it/cryo/issues
DefaultDirName={autopf}\Cryo
DefaultGroupName=Cryo
DisableProgramGroupPage=yes
; Installation pour l'utilisateur seul par défaut (sans droits administrateur),
; ou pour tout le PC si on le choisit dans la première fenêtre
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
LicenseFile=..\LICENSE
SetupIconFile=..\assets\cryo.ico
UninstallDisplayIcon={app}\cryo.exe
UninstallDisplayName=Cryo
OutputDir=sortie
OutputBaseFilename=Cryo-{#Version}-installation
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=force
RestartApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
fr.RaccourciBureau=Créer un raccourci sur le Bureau
en.RaccourciBureau=Create a desktop shortcut
fr.Lancer=Lancer Cryo
en.Lancer=Launch Cryo

[Tasks]
Name: "bureau"; Description: "{cm:RaccourciBureau}"; Flags: unchecked

[Files]
Source: "..\target\release\cryo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\themes\*"; DestDir: "{app}\themes"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\outils\lhm\*"; DestDir: "{app}\outils\lhm"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Cryo"; Filename: "{app}\cryo.exe"
Name: "{autodesktop}\Cryo"; Filename: "{app}\cryo.exe"; Tasks: bureau

[Run]
Filename: "{app}\cryo.exe"; Description: "{cm:Lancer}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Fermer Cryo et retirer son démarrage automatique (tâche planifiée)
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM cryo.exe /IM cryo-capteurs.exe"; Flags: runhidden; RunOnceId: "FermerCryo"
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN ""Cryo"" /F"; Flags: runhidden; RunOnceId: "TacheCryo"
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN ""Cryo (administrateur)"" /F"; Flags: runhidden; RunOnceId: "TacheCryoAdmin"

[Code]
// Cryo ouvert (ou son auxiliaire) bloquerait le remplacement des fichiers
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM cryo.exe /IM cryo-capteurs.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;
