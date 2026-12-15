#ifndef Version
  #define Version "0.4.0-alpha.1"
#endif
[Setup]
AppId=io.github.bjoernwemhoener-tech.AstroWerk
AppName=AstroWerk
AppVersion={#Version}
AppPublisher=bjoernwemhoener-tech
AppPublisherURL=https://github.com/bjoernwemhoener-tech/AstroWerk
DefaultDirName={localappdata}\Programs\AstroWerk
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=AstroWerk-{#Version}-Windows-x64-Setup
SetupIconFile=..\assets\AstroWerk.ico
UninstallDisplayIcon={app}\AstroWerk.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "..\target\release\astrowerk.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\AstroWerk.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\dist\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\AstroWerk"; Filename: "{app}\astrowerk.exe"; IconFilename: "{app}\AstroWerk.ico"

[Run]
Filename: "{app}\astrowerk.exe"; Description: "{cm:LaunchProgram,AstroWerk}"; Flags: nowait postinstall skipifsilent
