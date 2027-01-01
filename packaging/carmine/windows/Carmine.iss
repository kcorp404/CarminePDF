; Carmine per-user Windows installer. The portable folder is built separately.
#ifndef MyAppVersion
  #define MyAppVersion "3.2.0"
#endif
#define MyAppName "Carmine"
#define MyAppExe "carmine.exe"

[Setup]
AppId={{C4AD9E3F-5F6F-46BF-87E1-4B86426A8B1E}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=K-Corp
AppComments=Offline PDF reader and editor
DefaultDirName={localappdata}\Programs\Carmine
DefaultGroupName=Carmine
DisableProgramGroupPage=yes
OutputDir=../../../dist/release
OutputBaseFilename=Carmine-Setup-windows-x64
SetupIconFile=../../../assets/app-icon/carmine.ico
UninstallDisplayIcon={app}\{#MyAppExe}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern dynamic
WizardImageFile=../../../assets/app-icon/carmine-1024.png
WizardSmallImageFile=../../../assets/app-icon/carmine-256.png
WizardImageBackColor=#F4F1EC
WizardImageBackColorDynamicDark=#1A1918
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
CloseApplications=yes
VersionInfoProductName=Carmine
VersionInfoCompany=K-Corp
VersionInfoDescription=Carmine setup

[Tasks]
Name: "desktopicon"; Description: "Desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "../../../dist/windows/*"; DestDir: "{app}"; Excludes: "portable.txt,CarmineData,CarmineData\*"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Carmine"; Filename: "{app}\{#MyAppExe}"
Name: "{autodesktop}\Carmine"; Filename: "{app}\{#MyAppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\Carmine.PDF"; ValueType: string; ValueName: ""; ValueData: "PDF document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.PDF\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\pdf.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.PDF\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.PNG"; ValueType: string; ValueName: ""; ValueData: "PNG image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.PNG\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\png.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.PNG\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.JPEG"; ValueType: string; ValueName: ""; ValueData: "JPEG image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.JPEG\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\jpg.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.JPEG\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.TIFF"; ValueType: string; ValueName: ""; ValueData: "TIFF image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.TIFF\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\tiff.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.TIFF\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.GIF"; ValueType: string; ValueName: ""; ValueData: "GIF image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.GIF\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\gif.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.GIF\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.BMP"; ValueType: string; ValueName: ""; ValueData: "BMP image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.BMP\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\bmp.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.BMP\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.JP2"; ValueType: string; ValueName: ""; ValueData: "JPEG 2000 image"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.JP2\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\jp2.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.JP2\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Carmine.TXT"; ValueType: string; ValueName: ""; ValueData: "Text document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Carmine.TXT\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\txt.ico,0"
Root: HKCU; Subkey: "Software\Classes\Carmine.TXT\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Carmine.PDF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "Carmine.PNG"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "Carmine.JPEG"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "Carmine.JPEG"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "Carmine.TIFF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "Carmine.TIFF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "Carmine.GIF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "Carmine.BMP"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.jp2\OpenWithProgids"; ValueType: string; ValueName: "Carmine.JP2"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.j2k\OpenWithProgids"; ValueType: string; ValueName: "Carmine.JP2"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.jpx\OpenWithProgids"; ValueType: string; ValueName: "Carmine.JP2"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "Carmine.TXT"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.text\OpenWithProgids"; ValueType: string; ValueName: "Carmine.TXT"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Carmine"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".jp2"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".j2k"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".jpx"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".txt"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\Applications\{#MyAppExe}\SupportedTypes"; ValueType: string; ValueName: ".text"; ValueData: ""
Root: HKCU; Subkey: "Software\Carmine\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Carmine"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Carmine\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Offline PDF reader and editor"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Carmine.PDF"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "Carmine.PNG"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "Carmine.JPEG"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "Carmine.JPEG"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "Carmine.TIFF"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "Carmine.TIFF"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "Carmine.GIF"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "Carmine.BMP"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jp2"; ValueData: "Carmine.JP2"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2k"; ValueData: "Carmine.JP2"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpx"; ValueData: "Carmine.JP2"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".txt"; ValueData: "Carmine.TXT"
Root: HKCU; Subkey: "Software\Carmine\Capabilities\FileAssociations"; ValueType: string; ValueName: ".text"; ValueData: "Carmine.TXT"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Carmine"; ValueData: "Software\Carmine\Capabilities"; Flags: uninsdeletevalue

