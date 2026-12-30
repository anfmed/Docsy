[Setup]
AppName=Docsy
AppVersion=0.1.0
AppPublisher=Aethryon Labs
DefaultDirName={autopf}\Docsy
DefaultGroupName=Docsy
PrivilegesRequired=lowest
ChangesAssociations=yes
Compression=lzma2/ultra64
SolidCompression=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=Docsy-Setup
[Files]
Source: "..\pc\target\release\docsy*.exe"; DestDir: "{app}"
Source: "..\NOTICE"; DestDir: "{app}"
[Icons]
Name: "{group}\Docsy"; Filename: "{app}\docsy.exe"
[Registry]
Root: HKA; Subkey: "Software\Classes\Docsy.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\docsy.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Docsy.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Docsy.docx\shell\open\command"; ValueType: string; ValueData: """{app}\docsy.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.docx\OpenWithProgids"; ValueType: string; ValueName: "Docsy.docx"; ValueData: ""; Flags: uninsdeletevalue
