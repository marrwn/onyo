[Setup]
AppName=flo
AppVersion={#Version}
DefaultDirName={autopf}\flo
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=flo-setup

[Files]
Source: "target\release\studyroom.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\flo"; Filename: "{app}\studyroom.exe"

[Run]
Filename: "{app}\studyroom.exe"; Flags: nowait
