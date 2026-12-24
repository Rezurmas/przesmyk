; Instalator Przesmyku. Składa go zbuduj.ps1, a sprawdza sprawdz.ps1. Potrzebny jest Inno Setup 6.7 albo nowszy z linii 6.
; Wszystko dzieje się na koncie jednej osoby, bez praw administratora.

#ifndef Wersja
  #error Nie uruchamiaj tego pliku wprost. Zrobi to zbuduj.ps1, bo zna wersję i folder z programem.
#endif

#define Nazwa "Przesmyk"
#define Program "przesmyk.exe"
#define Wtyczka "przesmyk-mcp.exe"
#define Odsuniete "przesmyk-mcp.stary-"

[Setup]
; Po tym numerze nowsza wersja poznaje starszą. Nie wolno go zmienić.
AppId={{6477C1E4-DCF5-46D9-A307-4D2C80514C73}
AppName={#Nazwa}
AppVersion={#Wersja}
AppVerName={#Nazwa} {#Wersja}
AppPublisher={#Nazwa}
AppPublisherURL=https://rezurmas.github.io/przesmyk/
AppSupportURL=https://github.com/Rezurmas/przesmyk/issues
VersionInfoVersion={#Wersja}
VersionInfoDescription=Instalator Przesmyku
UninstallDisplayName={#Nazwa}
UninstallDisplayIcon={app}\{#Program}

PrivilegesRequired=lowest
DefaultDirName={userpf}\{#Nazwa}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
; Domyślnie instalator zamknąłby programy, które używają jego plików, czyli narzędzia w otwartych rozmowach z Claude Code
CloseApplications=no
RestartApplications=no

; Są tylko dwie strony z przyciskiem, pierwsza i ostatnia, obie z dużym rysunkiem
DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=no

OutputBaseFilename=Przesmyk-instalator
Compression=lzma2/max
SolidCompression=yes
SetupIconFile=..\program\icons\icon.ico
WizardStyle=modern hidebevels
WizardBackColor=#F7F5EF
WizardImageFile=bok.png
WizardImageBackColor=#F7F5EF
WizardSmallImageFile=ikona.png
WizardSmallImageBackColor=none

#ifdef Podpisany
; Ten sam podpis dostają odinstalowanie i kopie, które instalator robi z siebie w czasie pracy. Niepodpisane kopie Windows potrafi zablokować.
; Pierwsze składanie zostawia je w pliku uninst-*.e32 i się przerywa, a następne bierze ten plik już podpisany.
SignedUninstaller=yes
SignedUninstallerDir={#Pliki}
#endif

[Languages]
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"

[Messages]
SetupAppTitle=Instalator Przesmyku
SetupWindowTitle=Instalator Przesmyku
UninstallAppTitle=Przesmyk
UninstallAppFullTitle=Odinstalowanie Przesmyku
WinVersionTooLowError=Przesmyk działa tylko w Windows 11.
OnlyOnTheseArchitectures=Przesmyk działa tylko na komputerach z 64-bitowym Windows 11.
WelcomeLabel1=Zainstaluj Przesmyk
WelcomeLabel2=Twój Claude zapyta o coś Claude'a drugiej osoby, a odpowiedź wróci do tej samej rozmowy.%n%nProgram zainstaluje się tylko na Twoim koncie Windows. Nie potrzebuje praw administratora i zajmie około 40 MB.%n%nMożesz go potem odinstalować jak każdy inny, w ustawieniach Windows.
ClickNext=
WizardPreparing=Przygotowanie
PreparingDesc=Zanim pliki trafią na miejsce
WizardInstalling=Instalowanie
InstallingLabel=To potrwa kilka sekund.
FinishedHeadingLabel=Przesmyk jest gotowy
FinishedLabel=Znajdziesz go w menu Start. Po uruchomieniu poda Twój kod. Przekaż go drugiej osobie, a ona Tobie swój.
FinishedLabelNoIcons=Po uruchomieniu poda Twój kod. Przekaż go drugiej osobie, a ona Tobie swój.
ClickFinish=
ExitSetupTitle=Przerwać instalację?
ExitSetupMessage=Przesmyk nie jest jeszcze zainstalowany. Możesz wrócić do tego później.%n%nPrzerwać instalację?
ConfirmUninstall=Odinstalować Przesmyk?%n%nZniknie program i jego wtyczka w Claude Code, a listy od znajomych przestaną przychodzić.
StatusUninstalling=Usuwam Przesmyk...
UninstallStatusLabel=To potrwa kilka sekund.
UninstalledAll=Przesmyk został odinstalowany.
UninstalledMost=Przesmyk został odinstalowany, ale części plików nie udało się usunąć. Możesz usunąć je ręcznie.

[Files]
Source: "{#Pliki}\{#Program}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Pliki}\{#Wtyczka}"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: OdsunWtyczke
Source: "{#Pliki}\LICENCJE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#Nazwa}"; Filename: "{app}\{#Program}"; Comment: "Połączenie z Claude'em drugiej osoby"

[Registry]
; Start z Windows włącza sam program, na życzenie. Tutaj tylko znika razem z nim.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#Nazwa}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#Program}"; Description: "Uruchom Przesmyk"; Flags: postinstall nowait skipifsilent

[Code]
const
  { Kody wyjścia programu, te same co w program/src/instalacja.rs. Dwa ostatnie mogą wystąpić razem. }
  DZIALA_DALEJ = 1;
  WTYCZKA_ZOSTALA = 2;
  DANE_ZOSTALY = 4;

function Uruchom(const Parametry: String; var Kod: Integer): Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\{#Program}')) and
    Exec(ExpandConstant('{app}\{#Program}'), Parametry, '', SW_HIDE, ewWaitUntilTerminated, Kod);
  Log('Program z ' + Parametry + ': ' + IntToStr(Ord(Result)) + ', kod ' + IntToStr(Kod));
end;

{ Pliku, którego używa otwarta rozmowa z Claude Code, Windows nie pozwala skasować, ale pozwala przenieść w obrębie dysku. }
procedure Odsun(const Plik, Folder: String);
var
  Nowy: String;
  I: Integer;
begin
  if not FileExists(Plik) or DeleteFile(Plik) then
    exit;
  for I := 1 to 100 do begin
    Nowy := Folder + '\{#Odsuniete}' + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '-' + IntToStr(I) + '.exe';
    if RenameFile(Plik, Nowy) then begin
      Log('Odsunięty: ' + Nowy);
      exit;
    end;
  end;
  Log('Nie odsunąłem: ' + Plik);
end;

procedure OdsunWtyczke;
begin
  Odsun(ExpandConstant('{app}\{#Wtyczka}'), ExpandConstant('{app}'));
end;

{ Inno daje tu przycisk „Dalej”, a po nim od razu zaczyna się instalacja. Na ostatniej stronie jedyny przycisk idzie w róg. }
procedure CurPageChanged(Strona: Integer);
begin
  if Strona = wpWelcome then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall)
  else if Strona = wpFinished then
    WizardForm.NextButton.Left := WizardForm.CancelButton.Left;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Kod: Integer;
begin
  Result := '';
  { Każdy inny kod znaczy, że zainstalowany program jest zepsuty. Wtedy tym bardziej trzeba go podmienić. }
  if Uruchom('--zakoncz', Kod) and (Kod = DZIALA_DALEJ) then
    Result := 'Przesmyk jeszcze działa i nie dał się zamknąć. Kliknij prawym przyciskiem jego ikonę przy zegarze, wybierz „Zakończ” i uruchom instalator jeszcze raz.';
end;

{ Cicho dane zostają, chyba że ktoś wprost poprosi: /USUNDANE }
function UsunacDane: Boolean;
var
  I: Integer;
begin
  Result := False;
  if UninstallSilent then begin
    for I := 1 to ParamCount do
      if CompareText(ParamStr(I), '/USUNDANE') = 0 then
        Result := True;
  end else
    Result := TaskDialogMsgBox('Zostawić znajomych i rozmowy?',
      'Pliki od znajomych zostają w folderze Pobrane w obu przypadkach.', mbConfirmation, MB_YESNO, [
      'Zostaw'#13#10'Po ponownej instalacji wszystko będzie na miejscu, z tym samym kodem.',
      'Usuń wszystko'#13#10'Kod przepadnie, a znajomi będą musieli połączyć się z Tobą od nowa.'], 0) = IDNO;
end;

procedure Sprzatnij;
var
  Parametry: String;
  Kod: Integer;
  Udane: Boolean;
begin
  Parametry := '--odinstaluj';
  if UsunacDane then
    Parametry := Parametry + ' --razem-z-danymi';
  Udane := Uruchom(Parametry, Kod);
  while Udane and (Kod = DZIALA_DALEJ) do begin
    if SuppressibleMsgBox('Przesmyk jeszcze działa i nie dał się zamknąć. Kliknij prawym przyciskiem jego ikonę przy zegarze, wybierz „Zakończ” i spróbuj jeszcze raz.', mbError, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY then
      Abort;
    Udane := Uruchom(Parametry, Kod);
  end;
  if not Udane or (Kod < 0) or (Kod > WTYCZKA_ZOSTALA + DANE_ZOSTALY) then
    Kod := WTYCZKA_ZOSTALA;
  if (Kod and WTYCZKA_ZOSTALA) <> 0 then
    SuppressibleMsgBox('Nie udało się odłączyć wtyczki od Claude Code. Wpisz w Claude Code /plugin i usuń „przesmyk”.', mbInformation, MB_OK, IDOK);
  if (Kod and DANE_ZOSTALY) <> 0 then
    SuppressibleMsgBox('Nie udało się usunąć wszystkich danych Przesmyku. Możesz usunąć ręcznie te foldery:'#13#10#13#10 +
      ExpandConstant('{commonappdata}\{#Nazwa}') + #13#10 + ExpandConstant('{localappdata}\{#Nazwa}'), mbInformation, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Krok: TUninstallStep);
var
  Folder: String;
  Znaleziony: TFindRec;
begin
  if Krok <> usUninstall then
    exit;
  Sprzatnij;
  Folder := ExpandConstant('{app}');
  Odsun(Folder + '\{#Wtyczka}', ExpandConstant('{%TEMP}'));
  if FindFirst(Folder + '\{#Odsuniete}*.exe', Znaleziony) then
    try
      repeat
        Odsun(Folder + '\' + Znaleziony.Name, ExpandConstant('{%TEMP}'));
      until not FindNext(Znaleziony);
    finally
      FindClose(Znaleziony);
    end;
end;
