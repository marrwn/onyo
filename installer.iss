[Setup]
AppName=Onyo
AppVersion={#Version}
DefaultDirName={autopf}\Onyo
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=onyo-setup
SetupIconFile=assets\logo\favicon.ico

[Files]
Source: "target\release\studyroom.exe"; DestDir: "{app}"
Source: "assets\logo\favicon.ico"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Onyo"; Filename: "{app}\studyroom.exe"; IconFilename: "{app}\favicon.ico"

[Run]
Filename: "{app}\studyroom.exe"; Flags: nowait
