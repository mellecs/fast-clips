; Lo compila scripts\build-installer.ps1, que define Version y FFmpeg.
#define Name "fastclips"

[Setup]
AppId={{6B0E5B0C-3C1D-4E0B-9C5E-7A1F0D2C8E41}
AppName={#Name}
AppVersion={#Version}
AppPublisher={#Name}
; Solo para el usuario actual: no pide permisos de administrador.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#Name}
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.18362
OutputDir=..\dist
OutputBaseFilename=fastclips-{#Version}-instalador
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\fast-clip-window.exe
WizardStyle=modern
; ffmpeg y ffprobe son casi iguales: el diccionario abarca los dos.
Compression=lzma2/max
SolidCompression=yes
LZMADictionarySize=262144
LZMAUseSeparateProcess=yes
CloseApplications=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktop"; Description: "Crear un acceso directo en el escritorio"
Name: "autostart"; Description: "Grabar en segundo plano al iniciar sesión"; Flags: unchecked

[Files]
Source: "..\target\release\fast-clip.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\fast-clip-window.exe"; DestDir: "{app}"; Flags: ignoreversion
; Windows busca primero en la carpeta del programa, antes que en el PATH.
Source: "{#FFmpeg}\bin\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#FFmpeg}\bin\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#FFmpeg}\LICENSE"; DestDir: "{app}"; DestName: "FFmpeg-LICENSE.txt"; Flags: ignoreversion
Source: "{#FFmpeg}\README.txt"; DestDir: "{app}"; DestName: "FFmpeg-README.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\fast-clip-window.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\fast-clip-window.exe"; Tasks: desktop

[Registry]
; El mismo valor que escribe Ajustes (crates/platform/src/autostart.rs).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#Name}"; ValueData: """{app}\fast-clip-window.exe"" --background"; Tasks: autostart

[Run]
; Por si estaba abierta una copia de otra carpeta.
Filename: "{app}\fast-clip.exe"; Parameters: "quit"; Flags: runhidden
Filename: "{app}\fast-clip-window.exe"; Description: "Abrir {#Name}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\fast-clip\cache"

[Code]
const
  WM_CLOSE = $0010;
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  WebView = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

{ Windows no deja sustituir ni borrar programas en marcha. }
procedure CloseApp;
var
  Window: HWND;
  Code: Integer;
begin
  Window := FindWindowByClassName('fast-clip-window');
  if Window <> 0 then
    PostMessage(Window, WM_CLOSE, 0, 0);
  if FileExists(ExpandConstant('{app}\fast-clip.exe')) then
    Exec(ExpandConstant('{app}\fast-clip.exe'), 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(700);
end;

function HasWebView: Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebView, 'pv', Version)
    or RegQueryStringValue(HKCU, 'Software\' + WebView, 'pv', Version);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseApp;
  if not HasWebView then
    Result := 'Falta Microsoft Edge WebView2, que fastclips usa para su ventana.' + #13#10
      + 'Instálalo desde https://go.microsoft.com/fwlink/p/?LinkId=2124703 y vuelve a probar.';
end;

{ Los clips, la biblioteca y los ajustes se conservan. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if Step <> usUninstall then
    Exit;
  CloseApp;
  { También puede haberlo activado el usuario en Ajustes. }
  if RegQueryStringValue(HKCU, RunKey, '{#Name}', Command)
    and (Pos(Lowercase(ExpandConstant('{app}')), Lowercase(Command)) > 0) then
    RegDeleteValue(HKCU, RunKey, '{#Name}');
end;
