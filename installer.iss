[Setup]
AppName=Onyo
AppVersion={#Version}
DefaultDirName={autopf}\Onyo
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=onyo-setup
SetupIconFile=assets\logo\favicon.ico

[InstallDelete]
Type: files; Name: "{app}\studyroom.exe"

[Files]
Source: "target\release\Onyo.exe"; DestDir: "{app}"
Source: "assets\logo\favicon.ico"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Onyo"; Filename: "{app}\Onyo.exe"; IconFilename: "{app}\favicon.ico"

[Run]
Filename: "{app}\Onyo.exe"; Flags: nowait
