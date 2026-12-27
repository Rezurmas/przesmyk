# Sprawdza gotowy instalator: instalację, aktualizację i odinstalowanie, także gdy otwarta rozmowa z Claude Code używa naszego pliku.
#
#   pwsh instalator/sprawdz.ps1 <instalator>                 na koncie, które uruchomiło skrypt
#   pwsh instalator/sprawdz.ps1 <instalator> -Poprzedni <instalator>  najpierw przejście z tamtej wersji
#   pwsh instalator/sprawdz.ps1 <instalator> -NoweKonto      na nowym koncie bez praw administratora
#   pwsh instalator/sprawdz.ps1 <instalator> -Okna <folder>  przez okna jak człowiek, z obrazkami, przy powiększeniu 100, 125 i 150%
#
# Naprawdę instaluje Przesmyk i kasuje jego dane, dlatego działa tylko na jednorazowym Windowsie GitHuba.
#Requires -Version 7.4
param([Parameter(Mandatory)][string]$Instalator, [switch]$NoweKonto, [string]$Okna, [string]$Poprzedni)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Ten skrypt kasuje Przesmyk razem z danymi, więc poza GitHubem nic nie robi.' }
$Instalator = (Resolve-Path $Instalator).Path
if ($Poprzedni) { $Poprzedni = (Resolve-Path $Poprzedni).Path }
# Folder tego konta będzie miał w nazwie spację i polskie litery, tak jak u wielu ludzi
$zwykleKonto = 'Łucja Żółw'

if ($NoweKonto) {
    $folder = 'C:\proba-zwyklego-konta'
    New-Item $folder -ItemType Directory | Out-Null
    icacls $folder /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    Copy-Item $Instalator (Join-Path $folder 'instalator.exe')
    Copy-Item $PSCommandPath $folder
    $haslo = ConvertTo-SecureString "Aa1!$([guid]::NewGuid())" -AsPlainText -Force
    New-LocalUser $zwykleKonto -Password $haslo | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $zwykleKonto
    # Zmienne przechodzą po naszym koncie, a Windows sam szuka według nich folderów. Prawdziwy folder nowego konta zna rejestr.
    # Drugi pwsh zapisuje do pliku także błąd, który przerwał próbę.
    Set-Content (Join-Path $folder 'start.ps1') @'
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$env:USERPROFILE = Get-ItemPropertyValue "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid" ProfileImagePath
$env:HOMEPATH = Split-Path $env:USERPROFILE -NoQualifier
$env:APPDATA = Join-Path $env:USERPROFILE AppData Roaming
$env:LOCALAPPDATA = Join-Path $env:USERPROFILE AppData Local
$env:TEMP = $env:TMP = Join-Path $env:LOCALAPPDATA Temp
$env:USERNAME = [Environment]::UserName
$env:GITHUB_ACTIONS = 'true'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
& (Get-Process -Id $PID).Path -NoProfile -File .\sprawdz.ps1 .\instalator.exe *> .\wynik.txt
exit $LASTEXITCODE
'@
    $p = Start-Process (Get-Process -Id $PID).Path '-NoProfile', '-File', 'start.ps1' `
        -Credential ([pscredential]::new($zwykleKonto, $haslo)) -LoadUserProfile -WorkingDirectory $folder -PassThru
    $null = $p.Handle
    $zdazyl = $p.WaitForExit(600000)
    Get-Content (Join-Path $folder 'wynik.txt')
    if (-not $zdazyl) { $p.Kill($true); throw 'Próba na nowym koncie nie skończyła się przez 10 minut' }
    exit $p.ExitCode
}

$app = "$env:LOCALAPPDATA\Programs\Przesmyk"
$program = "$app\przesmyk.exe"
$mcp = "$app\przesmyk-mcp.exe"
$skrot = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Przesmyk.lnk"
$autostart = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$wpis = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6477C1E4-DCF5-46D9-A307-4D2C80514C73}_is1'
$dane = "$env:LOCALAPPDATA\Przesmyk\proba.txt"
$odebrane = "$HOME\Downloads\Przesmyk\Ola\proba.txt"
$dziennik = Join-Path ([IO.Path]::GetTempPath()) 'przesmyk-instalator.txt'
$cicho = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$dziennik`""
$zle = 0

# PowerShell bierze polskie cudzysłowy za zwykłe i potrafi rozciąć nimi napis. Dlatego nadmiar parametrów ma być błędem.
function Sprawdz {
    [CmdletBinding()] param([string]$co, $dobrze)
    if ($dobrze) { Write-Host "  dobrze: $co" } else { $script:zle++; Write-Host "  ŹLE: $co" }
}

function Uruchom([string]$plik, [string[]]$parametry) {
    $p = Start-Process $plik $parametry -PassThru
    $null = $p.Handle # bez tego kod wyjścia bywa pusty
    if (-not $p.WaitForExit(120000)) { $p.Kill($true); throw "$(Split-Path $plik -Leaf) nie skończył przez 2 minuty" }
    $p.ExitCode
}

function Czekaj([scriptblock]$az, [int]$sekund = 20) {
    $koniec = (Get-Date).AddSeconds($sekund)
    while (-not (& $az)) {
        if ((Get-Date) -gt $koniec) { return $false }
        Start-Sleep -Milliseconds 100
    }
    $true
}

function Odinstaluj([string[]]$dodatkowe) {
    $kod = Uruchom "$app\unins000.exe" ($cicho + $dodatkowe)
    # Swój własny plik kasuje dopiero chwilę po wyjściu
    $null = Czekaj { -not (Test-Path $app) }
    $kod
}

# Tak wygląda otwarta rozmowa z Claude Code: mały program działa z zainstalowanego pliku, dopóki ona trwa
function Rozmowa([string]$wersja) {
    $s = [Diagnostics.ProcessStartInfo]::new($mcp, 'serwer')
    $s.RedirectStandardInput = $s.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($s)
    $p.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proba","version":"1"}}}')
    $odpowiedz = $p.StandardOutput.ReadLineAsync()
    Sprawdz "narzędzie dla Claude Code odpowiada $wersja" ($odpowiedz.Wait(20000) -and $odpowiedz.Result -match "`"name`":`"przesmyk`".*`"version`":`"$([regex]::Escape($wersja))")
    $p
}

# Na świeżym koncie nie ma nawet samego klucza
function StartujeZWindows { $null -ne (Get-Item $autostart -ErrorAction Ignore)?.GetValue('Przesmyk') }

function Zniknal {
    Sprawdz 'nie ma folderu programu' (-not (Test-Path $app))
    Sprawdz 'nie ma skrótu w menu Start' (-not (Test-Path $skrot))
    Sprawdz 'nie ma wpisu na liście programów' (-not (Test-Path "HKCU:\$wpis"))
    Sprawdz 'nie ma startu razem z Windows' (-not (StartujeZWindows))
}

$ja = [Security.Principal.WindowsIdentity]::GetCurrent()
$administrator = [Security.Principal.WindowsPrincipal]::new($ja).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$folderKonta = Get-ItemPropertyValue "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$($ja.User.Value)" ProfileImagePath
Write-Host "$([Environment]::OSVersion.VersionString), konto $($ja.Name), prawa administratora: $(if ($administrator) { 'tak' } else { 'nie' })"
if ([Environment]::UserName -eq $zwykleKonto) { Sprawdz 'to nowe konto nie ma praw administratora' (-not $administrator) }

if ($Okna) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
    Add-Type -Namespace Przesmyk -Name Ekran -MemberDefinition @'
public struct Ramka { public int Lewo, Gora, Prawo, Dol; }
public struct Punkt { public int X, Y; }
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr jak);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr okno);
[DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] public static extern bool Pole(uint co, uint nic, out Ramka pole, uint zapis);
[DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] public static extern bool Powieksz(uint co, int ile, IntPtr nic, uint zapis);
[DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr okno, uint co, out Ramka ramka, int bajty);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr okno, out Ramka ramka);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr okno, out Ramka wnetrze);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr okno, ref Punkt rog);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Punkt miejsce);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint co, int x, int y, uint dane, UIntPtr nic);
'@
    # Bez tego Windows przelicza położenie okien tak, jakby ekran nie był powiększony
    $null = [Przesmyk.Ekran]::SetThreadDpiAwarenessContext([IntPtr]::new(-4))
    # GitHub daje mały ekran, na którym nie da się ustawić powiększenia
    powershell -NoProfile -Command 'Set-DisplayResolution -Width 1920 -Height 1080 -Force' *> $null
    Write-Host "Ekran: $([Windows.Forms.SystemInformation]::VirtualScreen)"

    $folderObrazkow = (New-Item $Okna -ItemType Directory -Force).FullName
    $powloka = New-Object -ComObject WScript.Shell
    $uia = [Windows.Automation.AutomationElement]
    # Okna programu, które naprawdę widać. Dwa okna przejścia Przesmyku czekają daleko poza ekranem.
    function Widoczne([string]$nazwa) {
        foreach ($p in Get-Process $nazwa -ErrorAction Ignore) {
            # Okno może zniknąć w trakcie czytania
            try {
                $uia::RootElement.FindAll('Children', [Windows.Automation.PropertyCondition]::new($uia::ProcessIdProperty, $p.Id)) |
                    Where-Object { $_.Current.Name -and $_.Current.BoundingRectangle.X -gt -10000 }
            }
            catch { }
        }
    }
    # Tak przeczytałby je czytnik ekranu. Przyciski Inno przedstawiają się jako zwykłe pola, dlatego liczy się sam napis.
    function Napisy($wsrod) {
        foreach ($o in $wsrod) { try { $o.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name.Trim() } } catch { } }
    }
    function Znajdz([string]$czyje, [string]$napis, [int]$sekund = 60) {
        $koniec = (Get-Date).AddSeconds($sekund)
        do {
            $x = Napisy (Widoczne $czyje) | Where-Object { $_.Current.Name.Trim() -eq $napis } | Select-Object -First 1
            if ($x) { return $x }
            Start-Sleep -Milliseconds 100
        } while ((Get-Date) -lt $koniec)
    }
    # Sam wycinek z oknem. Okno programu razem z zegarem, żeby było widać, gdzie stoi.
    function Obrazek([string]$nazwa, [string]$czyje, [switch]$ZZegarem, [switch]$Szybko) {
        if (-not $Szybko) { Start-Sleep 1 }
        $ekran = [Windows.Forms.SystemInformation]::VirtualScreen
        $widac = @(Widoczne $czyje)
        $brzegi = foreach ($o in $widac) {
            $r = [Przesmyk.Ekran+Ramka]::new()
            if ([Przesmyk.Ekran]::DwmGetWindowAttribute([IntPtr]$o.Current.NativeWindowHandle, 9, [ref]$r, 16) -eq 0) { $r }
        }
        $e = $ekran
        if ($brzegi) {
            $lewo, $gora = ($brzegi.Lewo | Measure-Object -Minimum).Minimum, ($brzegi.Gora | Measure-Object -Minimum).Minimum
            $prawo, $dol = ($brzegi.Prawo | Measure-Object -Maximum).Maximum, ($brzegi.Dol | Measure-Object -Maximum).Maximum
            if ($ZZegarem) { $prawo, $dol = $ekran.Right, $ekran.Bottom }
            $e = [Drawing.Rectangle]::Intersect($ekran, [Drawing.Rectangle]::FromLTRB($lewo - 24, $gora - 24, $prawo + 24, $dol + 24))
        }
        $b = [Drawing.Bitmap]::new($e.Width, $e.Height)
        $g = [Drawing.Graphics]::FromImage($b)
        $g.CopyFromScreen($e.Location, [Drawing.Point]::Empty, $e.Size)
        $b.Save((Join-Path $folderObrazkow "$nazwa.png"))
        $g.Dispose(); $b.Dispose()
        foreach ($o in $widac) {
            Write-Host "    okno: $($o.Current.Name)"
            foreach ($x in Napisy $o) { Write-Host "      $($x.Current.Name.Trim() -replace '\s+', ' ')" }
        }
    }
    # Przy powiększeniu 100% naciska klawisze, a przy większych klika prawdziwą myszą
    function Nacisnij([string]$czyje, [string]$napis, [string]$klawisz) {
        $p = Znajdz $czyje $napis
        Sprawdz "jest przycisk $napis" $p
        if (-not $p) { return }
        Sprawdz 'okno dało się wysunąć na wierzch' $powloka.AppActivate($p.Current.ProcessId)
        Start-Sleep -Milliseconds 300
        if ($klawisz) { [Windows.Forms.SendKeys]::SendWait($klawisz); return }
        $okno = [IntPtr]$p.Current.NativeWindowHandle
        $r = [Przesmyk.Ekran+Ramka]::new()
        $null = [Przesmyk.Ekran]::GetWindowRect($okno, [ref]$r)
        $srodek = [Przesmyk.Ekran+Punkt]::new()
        $srodek.X = [Math]::Floor(($r.Lewo + $r.Prawo) / 2)
        $srodek.Y = [Math]::Floor(($r.Gora + $r.Dol) / 2)
        Sprawdz 'przycisku nic nie zasłania' ([Przesmyk.Ekran]::WindowFromPoint($srodek) -eq $okno)
        $null = [Przesmyk.Ekran]::SetCursorPos($srodek.X, $srodek.Y)
        Start-Sleep -Milliseconds 100
        foreach ($co in 2, 4) { [Przesmyk.Ekran]::mouse_event($co, 0, 0, 0, [UIntPtr]::Zero) }
        Start-Sleep -Milliseconds 100
        $null = [Przesmyk.Ekran]::SetCursorPos(5, 5)
    }
    # Od dwukrotnego kliknięcia instalatora do okna programu
    function ZainstalujPrzezOkna([string]$obrazki) {
        Start-Process $Instalator "/LOG=`"$dziennik`""
        $null = Znajdz 'Przesmyk-instalator*' 'Instaluj'
        if ($obrazki) { Obrazek "$obrazki-1-instalator" 'Przesmyk-instalator*' }
        Nacisnij 'Przesmyk-instalator*' 'Instaluj' $enter
        if ($obrazki -and (Znajdz 'Przesmyk-instalator*' 'Instalowanie' 10)) { Obrazek "$obrazki-2-instalowanie" 'Przesmyk-instalator*' -Szybko }
        $null = Znajdz 'Przesmyk-instalator*' 'Zakończ'
        Sprawdz 'pliki trafiły na miejsce' ((Test-Path $program) -and (Test-Path "$app\unins000.exe"))
        if ($obrazki) { Obrazek "$obrazki-3-gotowe" 'Przesmyk-instalator*' }
        Nacisnij 'Przesmyk-instalator*' 'Zakończ' $enter
        Sprawdz 'instalator się zamknął' (Czekaj { -not (Get-Process 'Przesmyk-instalator*' -ErrorAction Ignore) })
        Sprawdz 'ostatnia strona uruchomiła program' (Znajdz 'przesmyk' 'Menu')
    }

    # Ile kroków ponad to, co Windows sam uważa za właściwe
    foreach ($krok in 0, 1, 2) {
        $ile = 100 + 25 * $krok
        $enter = if ($krok) { '' } else { '{ENTER}' }
        $null = [Przesmyk.Ekran]::Powieksz(0x9F, $krok, [IntPtr]::Zero, 1)
        Start-Sleep 3

        Write-Host "Powiększenie $ile%: instalacja"
        ZainstalujPrzezOkna $ile

        Write-Host "Powiększenie $ile%: okno programu"
        $o = [IntPtr](Widoczne 'przesmyk' | Select-Object -First 1).Current.NativeWindowHandle
        $skala = [Przesmyk.Ekran]::GetDpiForWindow($o) / 96
        Sprawdz "Windows naprawdę powiększył okno do $($skala * 100)%" ($skala * 100 -eq $ile)
        $pole = $r = [Przesmyk.Ekran+Ramka]::new()
        $rog = [Przesmyk.Ekran+Punkt]::new()
        $null = [Przesmyk.Ekran]::Pole(0x30, 0, [ref]$pole, 0)
        # Samo wnętrze, bez ramki, którą dorysowuje Windows. Przy 150% ta ramka ma już po dwa piksele z każdej strony.
        $null = [Przesmyk.Ekran]::GetClientRect($o, [ref]$r)
        $null = [Przesmyk.Ekran]::ClientToScreen($o, [ref]$rog)
        $szerokosc, $wysokosc, $prawo, $dol = $r.Prawo, $r.Dol, ($rog.X + $r.Prawo), ($rog.Y + $r.Dol)
        Write-Host "  wolne miejsce na ekranie $($pole.Prawo - $pole.Lewo) x $($pole.Dol - $pole.Gora), okno $szerokosc x $wysokosc, od prawej $($pole.Prawo - $prawo), od dołu $($pole.Dol - $dol)"
        $odstep = 12 * $skala
        Sprawdz 'okno stoi przy zegarze' ([Math]::Abs($pole.Prawo - $prawo - $odstep) -le 1 -and [Math]::Abs($pole.Dol - $dol - $odstep) -le 1)
        Sprawdz 'okno jest w całości na ekranie' ($rog.X -ge $pole.Lewo -and $rog.Y -ge $pole.Gora -and $prawo -le $pole.Prawo -and $dol -le $pole.Dol)
        $wysokie = [Math]::Min(660 * $skala, $pole.Dol - $pole.Gora - 2 * $odstep)
        Sprawdz 'okno ma właściwe wymiary' ([Math]::Abs($szerokosc - 384 * $skala) -le 1 -and [Math]::Abs($wysokosc - $wysokie) -le 1)
        Obrazek "$ile-4-program" 'przesmyk' -ZZegarem

        if ($krok -lt 2) {
            Write-Host "Aktualizacja $(if ($krok) { 'przez okna' } else { 'po cichu' }), przy działającym programie"
            $stary = (Get-Process przesmyk).Id
            if ($krok) { ZainstalujPrzezOkna }
            else {
                Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
                Start-Process $skrot
                Sprawdz 'skrót z menu Start uruchomił program' (Znajdz 'przesmyk' 'Menu')
            }
            Sprawdz 'stary program się zamknął' (-not (Get-Process -Id $stary -ErrorAction Ignore))
        }

        Write-Host "Powiększenie $ile%: odinstalowanie przy działającym programie"
        # To samo polecenie uruchamia Windows na liście zainstalowanych aplikacji
        Start-Process (Get-ItemPropertyValue "HKCU:\$wpis" UninstallString).Trim('"')
        $null = Znajdz '_unins*' 'Tak'
        Obrazek "$ile-5-odinstalowanie" '_unins*'
        Nacisnij '_unins*' 'Tak' $(if (-not $krok) { '%t' })
        $null = Znajdz '_unins*' 'Zostaw'
        Obrazek "$ile-6-pytanie-o-dane" '_unins*'
        # Enter wybiera to, co niczego nie kasuje
        $kasuj = $krok -eq 2
        Nacisnij '_unins*' $(if ($kasuj) { 'Usuń wszystko' } else { 'Zostaw' }) $enter
        $null = Znajdz '_unins*' 'OK'
        Obrazek "$ile-7-koniec" '_unins*'
        Nacisnij '_unins*' 'OK' $enter
        $null = Czekaj { -not (Test-Path $app) -and -not (Get-Process '_unins*' -ErrorAction Ignore) }
        Sprawdz 'odinstalowanie się skończyło' (-not (Get-Process '_unins*' -ErrorAction Ignore))
        Sprawdz 'program się zamknął' (-not (Get-Process przesmyk -ErrorAction Ignore))
        Zniknal
        if ($kasuj) { Sprawdz 'danych nie ma' (-not (Test-Path "$env:LOCALAPPDATA\Przesmyk") -and -not (Test-Path "$env:ProgramData\Przesmyk*")) }
        else { Sprawdz 'kod i znajomi zostali' (Test-Path "$env:LOCALAPPDATA\Przesmyk\tozsamosc.bin") }
    }
    if ($zle) { Obrazek 'na-koncu' 'nic' }
}
else {
    if ($Poprzedni) {
        $tozsamosc = "$env:LOCALAPPDATA\Przesmyk\tozsamosc.bin"
        $ruszyl = { param($wersja) Get-ChildItem "$env:LOCALAPPDATA\Przesmyk\dziennik" -ErrorAction Ignore | Select-String "start wersja=\W*$([regex]::Escape($wersja))\b" -Quiet }
        $stara, $nowa = foreach ($p in $Poprzedni, $Instalator) { "$((Get-Item $p).VersionInfo.ProductVersion)".Trim() }

        Write-Host "Przejście z wersji $stara na $nowa, przy działającym programie i otwartej rozmowie"
        Sprawdz 'stary instalator skończył bez błędu' ((Uruchom $Poprzedni $cicho) -eq 0)
        Start-Process $program '--cicho'
        Sprawdz "wersja $stara ruszyła i ma swój kod" (Czekaj { (Test-Path $tozsamosc) -and (& $ruszyl $stara) } 60)
        $kod = (Get-FileHash $tozsamosc).Hash
        $stary = (Get-Process przesmyk).Id
        $rozmowa = Rozmowa $stara
        Sprawdz 'nowy instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
        Sprawdz 'stary program się zamknął' (-not (Get-Process -Id $stary -ErrorAction Ignore))
        Sprawdz 'rozmowa trwa' (-not $rozmowa.HasExited)
        $druga = Rozmowa $nowa
        Sprawdz "program ma wersję $nowa" ("$((Get-Item $program).VersionInfo.ProductVersion)".Trim() -eq $nowa)
        Sprawdz "na liście zainstalowanych aplikacji jest jeden Przesmyk, $nowa" ((Get-ItemPropertyValue "HKCU:\$wpis" DisplayVersion) -eq $nowa)
        Start-Process $program '--cicho'
        Sprawdz "wersja $nowa ruszyła na starych danych" (Czekaj { & $ruszyl $nowa } 60)
        Sprawdz 'kod został ten sam' ((Get-FileHash $tozsamosc).Hash -eq $kod)
        Sprawdz 'program zamyka się na prośbę' ((Uruchom $program '--zakoncz') -eq 0)
        $rozmowa.Kill(); $druga.Kill()
        Sprawdz 'odinstalowanie skończyło się bez błędu' ((Odinstaluj '/USUNDANE') -eq 0)
        Zniknal
    }

    New-Item $dane, $odebrane -ItemType File -Force | Out-Null

    Write-Host 'Instalacja'
    Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
    Sprawdz 'zainstalował się bez praw administratora' (Select-String -Path $dziennik -SimpleMatch 'Administrative install mode: No' -Quiet)
    foreach ($p in 'przesmyk.exe', 'przesmyk-mcp.exe', 'LICENCJE.txt') { Sprawdz "jest $p" (Test-Path "$app\$p") }
    Sprawdz 'wszystko jest w folderze tego konta' $app.StartsWith("$folderKonta\", 'OrdinalIgnoreCase')
    # WScript.Shell gubi polskie litery w ścieżkach, a ten składnik nie
    $lnk = (New-Object -ComObject Shell.Application).Namespace((Split-Path $skrot)).ParseName((Split-Path $skrot -Leaf))
    Sprawdz 'skrót w menu Start prowadzi do programu' ($lnk -and $lnk.GetLink.Path -eq $program)
    # Te napisy widać we właściwościach pliku, w Menedżerze zadań i w pytaniach Windows. Inno dopełnia je spacjami.
    $opisy = foreach ($p in $Instalator, $program) { $v = (Get-Item $p).VersionInfo; , ($v.FileDescription, $v.ProductName, $v.CompanyName, $v.ProductVersion | ForEach-Object { "$_".Trim() }) }
    $wersja = $opisy[0][3]
    Sprawdz "opis instalatora: $($opisy[0] -join ', ')" (($opisy[0] -join '|') -eq "Instalator Przesmyku|Przesmyk|Przesmyk|$wersja" -and $wersja -match '^\d+\.\d+\.\d+$')
    Sprawdz "opis programu: $($opisy[1] -join ', ')" (($opisy[1] -join '|') -eq "Przesmyk|Przesmyk|Przesmyk|$wersja")
    $w = Get-ItemProperty "HKCU:\$wpis"
    Sprawdz "na liście zainstalowanych aplikacji jest $($w.DisplayName) $($w.DisplayVersion), wydawca $($w.Publisher), $([Math]::Round($w.EstimatedSize / 1KB)) MB" (
        $w.DisplayName -eq 'Przesmyk' -and $w.DisplayVersion -eq $wersja -and $w.Publisher -eq 'Przesmyk' -and (Test-Path $w.DisplayIcon))
    # Na nowym koncie nie ma reszty repozytorium, ale tam trafiają te same pliki
    $repo = Split-Path $PSScriptRoot
    if (Test-Path "$repo\Cargo.toml") {
        Sprawdz 'to ta sama wersja co w Cargo.toml' ((Get-Content "$repo\Cargo.toml" -Raw) -match "(?m)^version = `"$([regex]::Escape($wersja))`"")
        node "$repo\narzedzia\sprawdz-program.mjs" $Instalator (Get-ChildItem $app -File | Where-Object Extension -In '.exe', '.txt').FullName | Out-Host
        Sprawdz 'w instalatorze i w zainstalowanych plikach nie ma śladów po komputerze, na którym powstały' ($LASTEXITCODE -eq 0)
    }
    Sprawdz 'niczego nie ma we wpisach całego komputera' (-not (Test-Path "HKLM:\$wpis"))
    Sprawdz 'sam nie włączył startu z Windows' (-not (StartujeZWindows))
    Sprawdz 'program daje się uruchomić' ((Uruchom $program '--zakoncz') -eq 0)

    if ($administrator) {
        Write-Host 'Zapora Windows, która nie wpuszcza połączeń do programu'
        $regula = New-NetFirewallRule -DisplayName 'Przesmyk, proba' -Direction Inbound -Action Block -Protocol UDP -Program $program
        Start-Process $program '--cicho'
        Sprawdz 'program ją zauważył' (Czekaj { Get-ChildItem "$env:LOCALAPPDATA\Przesmyk\dziennik" -ErrorAction Ignore | Select-String 'zapora Windows blokuje=true' -Quiet } 60)
        Sprawdz 'program zamyka się na prośbę' ((Uruchom $program '--zakoncz') -eq 0)
        $regula | Remove-NetFirewallRule
    }

    Write-Host 'Aktualizacja przy otwartej rozmowie z Claude Code'
    $rozmowa = Rozmowa
    Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
    Sprawdz 'rozmowa trwa' (-not $rozmowa.HasExited)
    Sprawdz 'jest nowy plik, a stary stoi obok' ((Test-Path $mcp) -and @(Get-ChildItem $app 'przesmyk-mcp.stary-*.exe').Count -eq 1)
    $druga = Rozmowa
    Sprawdz 'dane zostały' (Test-Path $dane)

    Write-Host 'Odinstalowanie przy dwóch otwartych rozmowach, ze starego i z nowego pliku'
    if (-not (Test-Path $autostart)) { $null = New-Item $autostart }
    Set-ItemProperty $autostart Przesmyk "`"$program`" --cicho"
    Sprawdz 'odinstalowanie skończyło się bez błędu' ((Odinstaluj) -eq 0)
    Sprawdz 'rozmowy trwają' (-not $rozmowa.HasExited -and -not $druga.HasExited)
    Zniknal
    Sprawdz 'dane i odebrane pliki zostały' ((Test-Path $dane) -and (Test-Path $odebrane))
    $rozmowa.Kill(); $druga.Kill()

    Write-Host 'Odinstalowanie razem z danymi'
    Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
    Sprawdz 'odinstalowanie skończyło się bez błędu' ((Odinstaluj '/USUNDANE') -eq 0)
    Zniknal
    Sprawdz 'danych nie ma' (-not (Test-Path "$env:LOCALAPPDATA\Przesmyk") -and -not (Test-Path "$env:ProgramData\Przesmyk*"))
    Sprawdz 'odebrane pliki zostały' (Test-Path $odebrane)
}

if ($zle) {
    Write-Host "Problemów: $zle. Koniec dziennika instalatora:"
    Get-Content $dziennik -Tail 60 -ErrorAction Ignore
    exit 1
}
Write-Host 'Instalator działa.'
exit 0
