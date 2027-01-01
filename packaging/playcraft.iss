; PlayCraft - Installer (Inno Setup 6)
; Per-user installation without administrator rights.
; Build: tools\build_installer.ps1

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppName "PlayCraft"
; FrameCount and StepEnds, written by tools/make_howto_frames.py
#include "howto\frames.iss"
#define AppExe "PlayCraft.exe"

[Setup]
AppId={{D6AAD820-5940-4ACF-94C3-0BC12752CD00}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=PlayCraft contributors
AppPublisherURL=https://github.com/wikischwemler-ops/PlayCraft
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
; Show every wizard page, also when updating an existing installation
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=no
DisableReadyPage=no
DisableFinishedPage=no
AlwaysShowDirOnReadyPage=yes
AlwaysShowGroupOnReadyPage=yes
UsePreviousAppDir=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=PlayCraft-Setup-{#AppVersion}
SetupIconFile=..\target\installer\playcraft.ico
UninstallDisplayIcon={app}\playcraft.ico
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
WizardSizePercent=110
WizardImageFile=wizard-large-100.bmp,wizard-large-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-200.bmp
WizardImageStretch=no
; Windows closes a running PlayCraft before its file is replaced
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes
LicenseFile=..\LICENSE

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Messages]
en.WelcomeLabel2=This will install [name/ver] on your computer.%n%nPlayCraft is a fast player for videos and music: play single files or whole folders, step through videos picture by picture, zoom in, change the speed, and see your music in a live spectrum with an equalizer.%n%nIt is installed only for you and needs no administrator rights.
en.FinishedLabel=Setup has finished installing [name] on your computer.%n%nTo make it the standard player, right-click a video or song, choose Open with, then PlayCraft and Always.

[Tasks]
Name: "openwith"; Description: "Offer PlayCraft under ""Open with"" for videos and music"; GroupDescription: "Options:"
Name: "folder"; Description: "Add ""Play with PlayCraft"" to the menu of folders"; GroupDescription: "Options:"
Name: "autostart"; Description: "Start PlayCraft with Windows"; GroupDescription: "Options:"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[CustomMessages]
en.HowTitle=How PlayCraft works
en.HowSub=Four steps - everything works with the mouse.

[Files]
; Animation frames for the "How PlayCraft works" page (only used during setup)
Source: "howto\frame-*.bmp"; Flags: dontcopy
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\installer\playcraft.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "wikihub.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\playcraft.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\playcraft.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: autostart
; "Open with", only for this user; the standard player is not changed
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Video"; ValueType: string; ValueData: "Video"; Flags: uninsdeletekey; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Video\DefaultIcon"; ValueType: string; ValueData: "{app}\playcraft.ico"; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Video\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Audio"; ValueType: string; ValueData: "Music"; Flags: uninsdeletekey; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Audio\DefaultIcon"; ValueType: string; ValueData: "{app}\playcraft.ico"; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\PlayCraft.Audio\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: openwith
Root: HKCU; Subkey: "Software\Classes\Applications\{#AppExe}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Flags: uninsdeletekey; Tasks: openwith
Root: HKCU; Subkey: "Software\PlayCraft"; Flags: uninsdeletekey; Tasks: openwith
Root: HKCU; Subkey: "Software\PlayCraft\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "PlayCraft"; Tasks: openwith
Root: HKCU; Subkey: "Software\PlayCraft\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast player for videos and music"; Tasks: openwith
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "PlayCraft"; ValueData: "Software\PlayCraft\Capabilities"; Flags: uninsdeletevalue; Tasks: openwith
#define VideoType(str Ext) \
  'Root: HKCU; Subkey: "Software\Classes\.' + Ext + '\OpenWithProgids"; ValueType: string; ValueName: "PlayCraft.Video"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith' + NewLine + \
  'Root: HKCU; Subkey: "Software\PlayCraft\Capabilities\FileAssociations"; ValueType: string; ValueName: ".' + Ext + '"; ValueData: "PlayCraft.Video"; Tasks: openwith'
#emit VideoType("mp4")
#emit VideoType("m4v")
#emit VideoType("mov")
#emit VideoType("mkv")
#emit VideoType("webm")
#emit VideoType("avi")
#emit VideoType("wmv")
#emit VideoType("asf")
#emit VideoType("mpg")
#emit VideoType("mpeg")
#emit VideoType("m2v")
#emit VideoType("ts")
#emit VideoType("m2ts")
#emit VideoType("mts")
#emit VideoType("3gp")
#emit VideoType("3g2")
#emit VideoType("3gpp")
#define AudioType(str Ext) \
  'Root: HKCU; Subkey: "Software\Classes\.' + Ext + '\OpenWithProgids"; ValueType: string; ValueName: "PlayCraft.Audio"; ValueData: ""; Flags: uninsdeletevalue; Tasks: openwith' + NewLine + \
  'Root: HKCU; Subkey: "Software\PlayCraft\Capabilities\FileAssociations"; ValueType: string; ValueName: ".' + Ext + '"; ValueData: "PlayCraft.Audio"; Tasks: openwith'
#emit AudioType("mp3")
#emit AudioType("m4a")
#emit AudioType("aac")
#emit AudioType("flac")
#emit AudioType("wav")
#emit AudioType("wma")
#emit AudioType("ogg")
#emit AudioType("oga")
#emit AudioType("opus")
Root: HKCU; Subkey: "Software\Classes\Directory\shell\PlayCraft"; ValueType: string; ValueData: "Play with PlayCraft"; Flags: uninsdeletekey; Tasks: folder
Root: HKCU; Subkey: "Software\Classes\Directory\shell\PlayCraft"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\playcraft.ico"; Tasks: folder
Root: HKCU; Subkey: "Software\Classes\Directory\shell\PlayCraft\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: folder

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  FrameCount = {#FrameCount};
  StepEnds = ',{#StepEnds},';
  FrameMs = 90;        { calm, even motion }
  HoldTicks = 28;      { last frame of every step stays ~2.5 s so the caption can be read }

var
  HowPage: TWizardPage;
  HowImage: TBitmapImage;
  Frame: Integer;
  Hold: Integer;
  TimerId: LongWord;

const
  GWL_EXSTYLE = -20;
  WS_EX_COMPOSITED = $02000000;

function GetWindowLong(hWnd: HWND; nIndex: Integer): LongInt;
  external 'GetWindowLongW@user32.dll stdcall';
function SetWindowLong(hWnd: HWND; nIndex: Integer; dwNewLong: LongInt): LongInt;
  external 'SetWindowLongW@user32.dll stdcall';
function SetTimer(hWnd, nIDEvent, uElapse, lpTimerFunc: LongWord): LongWord;
  external 'SetTimer@user32.dll stdcall';
function KillTimer(hWnd, nIDEvent: LongWord): BOOL;
  external 'KillTimer@user32.dll stdcall';

function FrameFile(N: Integer): String;
begin
  Result := Format('frame-%.3d.bmp', [N]);
end;

procedure ShowFrame;
begin
  HowImage.Bitmap.LoadFromFile(ExpandConstant('{tmp}\') + FrameFile(Frame));
end;

function IsStepEnd(N: Integer): Boolean;
begin
  Result := Pos(',' + IntToStr(N) + ',', StepEnds) > 0;
end;

procedure OnTick(Wnd, Msg, IdEvent, Time: LongWord);
begin
  if IsStepEnd(Frame) and (Hold < HoldTicks) then
  begin
    Hold := Hold + 1;
    Exit;
  end;
  Hold := 0;
  Frame := (Frame + 1) mod FrameCount;
  ShowFrame;
end;

procedure StopAnimation;
begin
  if TimerId <> 0 then
  begin
    KillTimer(0, TimerId);
    TimerId := 0;
  end;
end;

procedure InitializeWizard;
var
  I, W, H: Integer;
begin
  for I := 0 to FrameCount - 1 do
    ExtractTemporaryFile(FrameFile(I));
  HowPage := CreateCustomPage(wpWelcome, CustomMessage('HowTitle'), CustomMessage('HowSub'));
  { paint off-screen first: swapping frames must not flicker }
  SetWindowLong(HowPage.Surface.Handle, GWL_EXSTYLE,
    GetWindowLong(HowPage.Surface.Handle, GWL_EXSTYLE) or WS_EX_COMPOSITED);
  HowImage := TBitmapImage.Create(HowPage);
  HowImage.Parent := HowPage.Surface;
  { keep the 480 x 250 aspect ratio and fit the page }
  W := HowPage.SurfaceWidth;
  H := W * 250 div 480;
  if H > HowPage.SurfaceHeight then
  begin
    H := HowPage.SurfaceHeight;
    W := H * 480 div 250;
  end;
  HowImage.SetBounds((HowPage.SurfaceWidth - W) div 2, 0, W, H);
  HowImage.Stretch := True;
  Frame := 0;
  ShowFrame;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = HowPage.ID then
  begin
    Frame := 0;
    Hold := 0;
    ShowFrame;
    if TimerId = 0 then
      TimerId := SetTimer(0, 0, FrameMs, CreateCallback(@OnTick));
  end
  else
    StopAnimation;
end;

procedure DeinitializeSetup;
begin
  StopAnimation;
end;
