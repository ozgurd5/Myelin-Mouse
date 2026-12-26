; Installs the program into Program Files, for everyone on the computer. Run over an existing installation it updates that
; one in place. Built by installer\build.cmd from dist\MyelinMouse.
;
; Everything that names it in Windows is this program's own: AppId, folder, the entry of Start with Windows, the id of its
; notifications. A program for another device that begins as a copy of this one needs its own of each.

; The tests make a setup beside the real one, for which every name is another (installer\test.ps1).
#ifdef Test
  #define Name "Myelin Mouse Test"
  #define Key "MyelinMouseTest"
  #define NotifierId "Myelin.Mouse.Test"
#else
  #define Name "Myelin Mouse"
  #define Key "MyelinMouse"
  #define NotifierId "Myelin.Mouse"
#endif
#define Exe "MyelinMouse.exe"
#ifndef Source
  #define Source "..\dist\MyelinMouse"
#endif
#ifndef Version
  #define Version GetStringFileInfo(Source + "\" + Exe, "ProductVersion")
#endif
; Only for the tests: "lowest" installs for one user alone, which needs no administrator.
#ifndef Privileges
  #define Privileges "admin"
#endif
#define StillOpen Name + " is still open, perhaps where somebody else is signed in to this computer. Close it there and try again."

[Setup]
; Never change AppId: it is how an update finds the installed program.
#ifdef Test
AppId={{0378D754-7A5A-4B8A-937A-B41CF9139064}
#else
AppId={{7256AA7A-6A6E-40DD-A451-D0A991095BE7}
#endif
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#Name}
PrivilegesRequired={#Privileges}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=auto
; Setup closes the program itself, in PrepareToInstall: beside the clock it has no window that Inno Setup's own way finds.
CloseApplications=no
RestartApplications=no
; Of the user's own only what the program made there is touched, and only when removing it.
UsedUserAreasWarning=no
SetupIconFile=..\crates\app\icon.ico
WizardSmallImageFile=icon.png
WizardImageFile=setup.png
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName={#Name}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename={#Key}-{#Version}-setup

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
; The font goes into Windows as well, which then keeps its drawn letters, so the program opens sooner. A style that is
; there already stays as it is, also when the program is removed. The names are the ones Windows itself would give them.
; Inno Setup would take a font out by its name, whosever it is by then, so ClearFonts does it (uninsneveruninstall).
#ifdef Test
  #dim Fonts[4] { \
    "MyelinMouseTest-Regular", "Myelin Mouse Test Regular", "MyelinMouseTest-Bold", "Myelin Mouse Test Bold" }
#else
  #dim Fonts[4] { \
    "JetBrainsMonoNL-Regular", "JetBrains Mono NL Regular", "JetBrainsMonoNL-Bold", "JetBrains Mono NL Bold" }
#endif
#define F
#sub InstallFont
Source: "{#Source}\fonts\{#Fonts[F]}.ttf"; DestDir: "{autofonts}"; FontInstall: "{#Fonts[F + 1]}"; Flags: onlyifdoesntexist uninsneveruninstall; Check: IsNewFont('{#Fonts[F + 1]}'); AfterInstall: NoteFont('{#Fonts[F + 1]}')
#endsub
#for {F = 0; F < DimOf(Fonts); F += 2} InstallFont

[Icons]
; With the id that the program's windows have (APP_ID in crates\host): pinned to the taskbar, it is one button and not two.
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"; AppUserModelID: "{#NotifierId}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; AppUserModelID: "{#NotifierId}"; Tasks: desktop

[Registry]
; Holds only which fonts are ours.
Root: HKA; Subkey: "Software\{#Key}"; Flags: dontcreatekey uninsdeletekey

[Run]
; A program that an update closed comes back by itself (DeinitializeSetup).
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent unchecked; Check: not WasOpen

[Code]
var
  Installed: String;  // the version found on this computer, empty when there is none
  Closed: Boolean;    // the program was open here, and was closed for the setup
  InTray: Boolean;    // only its icon was there, and no window

// ------------------------------------------------------------------------------------------------------------ the fonts

const
  FontKey = 'Software\Microsoft\Windows NT\CurrentVersion\Fonts';

// No font of this name is there yet, neither for everybody nor for this user, put there by whomever.
function IsNewFont(const Font: String): Boolean;
begin
  Result := not RegValueExists(HKLM, FontKey, Font + ' (TrueType)') and not RegValueExists(HKCU, FontKey, Font + ' (TrueType)');
end;

var
  FontNames, FontFiles: array of String;  // the ones to take out again: when removing, or when the installation fails
  Finished: Boolean;                      // everything is installed

procedure AddFont(const Font, Path: String);
var
  Last: Integer;
begin
  Last := GetArrayLength(FontNames);
  SetArrayLength(FontNames, Last + 1);
  SetArrayLength(FontFiles, Last + 1);
  FontNames[Last] := Font;
  FontFiles[Last] := Path;
end;

// Remembers a font as ours, with what is in its file: another one may stand there when the program is removed.
procedure Remember(const Font, Path: String);
begin
  AddFont(Font, Path);
  RegWriteStringValue(HKA, 'Software\{#Key}\Fonts', Font, Path + '|' + GetSHA256OfFile(Path));
end;

procedure NoteFont(const Font: String);
begin
  if not IsNewFont(Font) then Remember(Font, ExpandConstant(CurrentFilename));
end;

function AddFontResource(Path: String): Integer;
  external 'AddFontResourceW@gdi32.dll stdcall setuponly';

// A font that was held open while the program was removed is still in its place, but Windows does not know it any more. Setup
// does not copy over it and so would not register it either: the family would be there without some of its styles.
procedure TakeBackFont(const Name, Font: String);
var
  Path, Value: String;
begin
  Path := ExpandConstant('{autofonts}\') + Name + '.ttf';
  if not IsNewFont(Font) or not FileExists(Path) then Exit;
  try
    if GetSHA256OfFile(Path) <> GetSHA256OfFile(ExpandConstant('{app}\fonts\') + Name + '.ttf') then Exit;  // somebody else's
  except
    Exit;
  end;
  if IsAdminInstallMode then Value := Name + '.ttf' else Value := Path;
  if not RegWriteStringValue(HKA, FontKey, Font + ' (TrueType)', Value) then Exit;
  Remember(Font, Path);
  AddFontResource(Path);
  PostBroadcastMessage($1D, 0, 0);  // WM_FONTCHANGE
end;

procedure TakeBackFonts;
begin
#sub TakeBack
  TakeBackFont('{#Fonts[F]}', '{#Fonts[F + 1]}');
#endsub
#for {F = 0; F < DimOf(Fonts); F += 2} TakeBack
end;

function RemoveFontResource(Path: String): BOOL;
  external 'RemoveFontResourceW@gdi32.dll stdcall';

// The entry may name a file of somebody else by now.
procedure ForgetFont(const Font, Path: String);
var
  Value: String;
begin
  RemoveFontResource(Path);
  if RegQueryStringValue(HKA, FontKey, Font + ' (TrueType)', Value) and
      ((CompareText(Value, Path) = 0) or (CompareText(Value, ExtractFileName(Path)) = 0)) then
    RegDeleteValue(HKA, FontKey, Font + ' (TrueType)');
  PostBroadcastMessage($1D, 0, 0);  // WM_FONTCHANGE
end;

// Windows keeps the file of a font open while a program lives that has written with it, and then it cannot be deleted, only
// moved. So its name is free again at once, and Windows deletes the file itself when it starts the next time.
procedure ClearFonts;
var
  I: Integer;
  Aside: String;
begin
  for I := 0 to GetArrayLength(FontFiles) - 1 do
  begin
    ForgetFont(FontNames[I], FontFiles[I]);
    if FileExists(FontFiles[I]) and not DeleteFile(FontFiles[I]) then
    begin
      Aside := GenerateUniqueName(GetTempDir, '.myelin-font');
      if RenameFile(FontFiles[I], Aside) then
        try
          RestartReplace(Aside, '');
        except
          Log('It stays: ' + Aside);
        end;
    end;
  end;
end;

// An installation that could not go on takes back the fonts that it put there.
procedure TakeOutAgain;
var
  I: Integer;
begin
  ClearFonts;
  for I := 0 to GetArrayLength(FontNames) - 1 do RegDeleteValue(HKA, 'Software\{#Key}\Fonts', FontNames[I]);
  RegDeleteKeyIfEmpty(HKA, 'Software\{#Key}\Fonts');
  RegDeleteKeyIfEmpty(HKA, 'Software\{#Key}');
end;

// ------------------------------------------------------------------------------------------------- the program that is open

// True while the program runs from the installed file: Windows lets nobody write to it then.
function StillOpen: Boolean;
var
  Exe: TFileStream;
begin
  Result := False;
  if not FileExists(ExpandConstant('{app}\{#Exe}')) then Exit;
  try
    Exe := TFileStream.Create(ExpandConstant('{app}\{#Exe}'), fmOpenReadWrite or fmShareDenyNone);
    Exe.Free;
  except
    Result := True;
  end;
end;

function FindWindowEx(Parent, After: HWND; ClassName: String; Title: NativeInt): HWND;
  external 'FindWindowExW@user32.dll stdcall';
function GetWindowThreadProcessId(Window: HWND; var Process: DWORD): DWORD;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function SendMessageTimeout(Window: HWND; Msg: UINT; W: WPARAM; L: LPARAM; Flags, Timeout: UINT; var Answer: UINT_PTR): LRESULT;
  external 'SendMessageTimeoutW@user32.dll stdcall';
function OpenProcess(Access: DWORD; Inherit: BOOL; Process: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Timeout: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
function IsWindowVisible(Window: HWND): BOOL;
  external 'IsWindowVisible@user32.dll stdcall';
function QueryFullProcessImageName(Process: THandle; Flags: DWORD; Name: String; var Size: DWORD): BOOL;
  external 'QueryFullProcessImageNameW@kernel32.dll stdcall';

function IsInstalledProgram(Window: HWND): Boolean;
var
  Id, Size: DWORD;
  Process: THandle;
  Path: String;
begin
  Result := False;
  GetWindowThreadProcessId(Window, Id);
  Process := OpenProcess($1000, False, Id);  // PROCESS_QUERY_LIMITED_INFORMATION
  if Process = 0 then Exit;
  Size := 1000;
  SetLength(Path, Size);
  if QueryFullProcessImageName(Process, 0, Path, Size) then
    Result := CompareText(Copy(Path, 1, Size), ExpandConstant('{app}\{#Exe}')) = 0;
  CloseHandle(Process);
end;

// A minimized window counts as well.
function HasWindow: Boolean;
var
  Window: HWND;
begin
  Result := False;
  Window := FindWindowEx(0, 0, 'MyelinMouse', 0);
  while (Window <> 0) and not Result do
  begin
    if IsWindowVisible(Window) then Result := IsInstalledProgram(Window);
    Window := FindWindowEx(0, Window, 'MyelinMouse', 0);
  end;
end;

// Asks the program with this window to end, the way Windows does when a program is to be replaced. A change to the mouse
// that has begun is finished first, for which it takes up to 10 seconds. True when it has ended.
function EndsWhenAsked(Window: HWND): Boolean;
var
  Id: DWORD;
  Process: THandle;
  Answer: UINT_PTR;
begin
  Result := False;
  GetWindowThreadProcessId(Window, Id);
  Process := OpenProcess($100000, False, Id);  // SYNCHRONIZE
  if Process = 0 then Exit;
  Answer := 0;
  SendMessageTimeout(Window, $11, 0, 1, 2, 5000, Answer);  // WM_QUERYENDSESSION, ENDSESSION_CLOSEAPP
  if Answer <> 0 then
  begin
    SendMessageTimeout(Window, $16, 1, 1, 2, 5000, Answer);  // WM_ENDSESSION
    Result := WaitForSingleObject(Process, 15000) = 0;
  end;
  CloseHandle(Process);
end;

// Ends the program, by the window that is there also while only the icon beside the clock is. True when nobody runs it any
// more: somebody else who is signed in may have it open too.
function CloseProgram: Boolean;
var
  Window, Next: HWND;
  I: Integer;
begin
  Next := FindWindowEx(0, 0, 'MyelinMouseHidden', 0);
  while Next <> 0 do
  begin
    Window := Next;
    Next := FindWindowEx(0, Window, 'MyelinMouseHidden', 0);
    if IsInstalledProgram(Window) and EndsWhenAsked(Window) then Closed := True;
  end;
  // A virus scanner may look at the file for a moment longer.
  for I := 1 to 20 do
    if StillOpen then Sleep(50);
  Result := not StillOpen;
end;

// The last thing Setup does, also when it could not go on or somebody cancelled it: a program that it closed comes back as it
// was, for the one who had it open and not for the administrator who installs. With "--tray" it shows no window.
procedure DeinitializeSetup;
var
  Words: String;
  Code: Integer;
begin
  if not Finished then TakeOutAgain;
  if not Closed then Exit;
  if InTray then Words := '--tray' else Words := '';
  if not ExecAsOriginalUser(ExpandConstant('{app}\{#Exe}'), Words, '', SW_SHOWNORMAL, ewNoWait, Code) then
    Log('It does not come back: ' + SysErrorMessage(Code));
end;

function WasOpen: Boolean;
begin
  Result := Closed;
end;

// Before anything is changed. When the program stays open Setup ends here and the installed version stays whole.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not StillOpen then Exit;
  InTray := not HasWindow;
  while not CloseProgram do
    if SuppressibleMsgBox('{#StillOpen}', mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
    begin
      Result := '{#StillOpen}';
      Exit;
    end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then Exit;
  TakeBackFonts;
  Finished := True;
end;

// ------------------------------------------------------------------------------------------------------- what setup says

function InitializeSetup: Boolean;
begin
  if not RegQueryStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\' +
      ExpandConstant('{#emit SetupSetting("AppId")}_is1'), 'DisplayVersion', Installed) then
    Installed := '';
  Result := True;
end;

// An update keeps the answers of the first installation.
function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = wpSelectTasks) and (Installed <> '');
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpReady) and (Installed <> '') then
  begin
    WizardForm.PageNameLabel.Caption := 'Ready to update';
    if Installed = '{#Version}' then
      WizardForm.PageDescriptionLabel.Caption := 'Version {#Version} is already here and will be installed again.'
    else
      WizardForm.PageDescriptionLabel.Caption := 'From version ' + Installed + ' to {#Version}.';
    WizardForm.ReadyLabel.Caption := 'Click Update to go on. If {#Name} is open, it is closed meanwhile and comes back as it was.';
    WizardForm.ReadyLabel.AdjustHeight;
    WizardForm.NextButton.Caption := '&Update';
  end;
end;

// ----------------------------------------------------------------------------------------------------------- removing it

function SettingsFolder: String;
begin
  Result := ExpandConstant('{userappdata}\{#Name}');
end;

// Only if it starts the installed program: one that somebody built has the same name there.
procedure StopStartingWithWindows;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', '{#Name}', Command) and
      (Pos(Lowercase(ExpandConstant('"{app}\{#Exe}"')), Lowercase(Command)) = 1) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', '{#Name}');
end;

// Whether something else is in the file by now than what the setup put there. One that cannot be read counts as such.
function IsAnother(const Path, Sum: String): Boolean;
begin
  Result := FileExists(Path);
  if Result then
    try
      Result := GetSHA256OfFile(Path) <> Sum;
    except
      Log(Path + ': ' + GetExceptionMessage);
    end;
end;

// The fonts that this program put into Windows, but for those whose file is another one by now.
procedure FindFonts;
var
  Names: TArrayOfString;
  Note, Path: String;
  I, Bar: Integer;
begin
  if not RegGetValueNames(HKA, 'Software\{#Key}\Fonts', Names) then Exit;
  for I := 0 to GetArrayLength(Names) - 1 do
  begin
    if not RegQueryStringValue(HKA, 'Software\{#Key}\Fonts', Names[I], Note) then Note := '';
    Bar := Pos('|', Note);
    Path := Copy(Note, 1, Bar - 1);
    if (Path <> '') and not IsAnother(Path, Copy(Note, Bar + 1, Length(Note))) then AddFont(Names[I], Path);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  case CurUninstallStep of
    // After "Are you sure": before, a no would leave the program closed. One that is open would keep its file, and write
    // its settings again.
    usAppMutexCheck:
      if StillOpen then
        while not CloseProgram do
        begin
          if UninstallSilent then Abort;
          if TaskDialogMsgBox('{#Name} is still open.', 'Perhaps somebody else is signed in to this computer. Close it there and try again.',
              mbError, MB_RETRYCANCEL, ['&Try again'], 0) <> IDRETRY then Abort;
        end;
    usUninstall:
      begin
        if not UninstallSilent and DirExists(SettingsFolder) then  // silently they are kept
          if TaskDialogMsgBox('Delete your settings and the mouse''s backups as well?',
              'If you keep them, they are there when you install the program again. What the mouse itself is set to stays as it is.',
              mbConfirmation, MB_YESNO, ['&Keep', '&Delete'], 0) = IDNO then
            DelTree(SettingsFolder, True, True, True);
        StopStartingWithWindows;
        // The name that the program gave Windows for its notifications.
        RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\AppUserModelId\{#NotifierId}');
        FindFonts;
      end;
    usPostUninstall:
      ClearFonts;
  end;
end;
