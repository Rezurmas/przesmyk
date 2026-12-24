# Sprawdza gotowy instalator: instalację, aktualizację i odinstalowanie, także gdy otwarta rozmowa z Claude Code używa naszego pliku.
#
#   pwsh instalator/sprawdz.ps1 <instalator>                 na koncie, które uruchomiło skrypt
#   pwsh instalator/sprawdz.ps1 <instalator> -NoweKonto      na nowym koncie bez praw administratora
#   pwsh instalator/sprawdz.ps1 <instalator> -Okna <folder>  klawiszami jak człowiek, z obrazkami okien
#
# Naprawdę instaluje Przesmyk i kasuje jego dane, dlatego działa tylko na jednorazowym Windowsie GitHuba.
#Requires -Version 7.4
param([Parameter(Mandatory)][string]$Instalator, [switch]$NoweKonto, [string]$Okna)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Ten skrypt kasuje Przesmyk razem z danymi, więc poza GitHubem nic nie robi.' }
$Instalator = (Resolve-Path $Instalator).Path

if ($NoweKonto) {
    $folder = 'C:\proba-zwyklego-konta'
    New-Item $folder -ItemType Directory | Out-Null
    icacls $folder /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    Copy-Item $Instalator (Join-Path $folder 'instalator.exe')
    Copy-Item $PSCommandPath $folder
    $haslo = ConvertTo-SecureString "Aa1!$([guid]::NewGuid())" -AsPlainText -Force
    New-LocalUser zwykle -Password $haslo | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member zwykle
    # Zmienne przechodzą po naszym koncie i pokazują jego foldery, a drugi pwsh zapisuje do pliku także błąd, który przerwał próbę
    Set-Content (Join-Path $folder 'start.ps1') @'
$env:USERPROFILE = [Environment]::GetFolderPath('UserProfile')
$env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
$env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
$env:TEMP = $env:TMP = Join-Path $env:LOCALAPPDATA Temp
$env:USERNAME = [Environment]::UserName
$env:GITHUB_ACTIONS = 'true'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
& (Get-Process -Id $PID).Path -NoProfile -File .\sprawdz.ps1 .\instalator.exe *> .\wynik.txt
exit $LASTEXITCODE
'@
    $p = Start-Process (Get-Process -Id $PID).Path '-NoProfile', '-File', 'start.ps1' `
        -Credential ([pscredential]::new('zwykle', $haslo)) -LoadUserProfile -WorkingDirectory $folder -PassThru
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

function Sprawdz([string]$co, $dobrze) {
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
function Rozmowa {
    $s = [Diagnostics.ProcessStartInfo]::new($mcp, 'serwer')
    $s.RedirectStandardInput = $s.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($s)
    $p.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"proba","version":"1"}}}')
    $odpowiedz = $p.StandardOutput.ReadLineAsync()
    Sprawdz 'narzędzie dla Claude Code odpowiada' ($odpowiedz.Wait(20000) -and $odpowiedz.Result -match '"name":"przesmyk"')
    $p
}

function Zniknal {
    Sprawdz 'nie ma folderu programu' (-not (Test-Path $app))
    Sprawdz 'nie ma skrótu w menu Start' (-not (Test-Path $skrot))
    Sprawdz 'nie ma wpisu na liście programów' (-not (Test-Path "HKCU:\$wpis"))
    Sprawdz 'nie ma startu razem z Windows' (-not (Get-ItemProperty $autostart).PSObject.Properties['Przesmyk'])
}

$administrator = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "$([Environment]::OSVersion.VersionString), prawa administratora: $(if ($administrator) { 'tak' } else { 'nie' })"

if ($Okna) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    New-Item $Okna -ItemType Directory -Force | Out-Null
    $powloka = New-Object -ComObject WScript.Shell
    function Obrazek([string]$nazwa) {
        $e = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $b = [Drawing.Bitmap]::new($e.Width, $e.Height)
        $g = [Drawing.Graphics]::FromImage($b)
        $g.CopyFromScreen($e.Location, [Drawing.Point]::Empty, $e.Size)
        $b.Save((Join-Path $Okna "$nazwa.png"))
        $g.Dispose(); $b.Dispose()
    }
    function Klawisz([int]$proces, [string]$klawisze) {
        Sprawdz "okno dla klawisza $klawisze jest na wierzchu" $powloka.AppActivate($proces)
        Start-Sleep -Milliseconds 300
        [Windows.Forms.SendKeys]::SendWait($klawisze)
    }
    function Okno([string]$nazwa) { Get-Process $nazwa -ErrorAction Ignore | Where-Object MainWindowHandle -NE 0 | Select-Object -First 1 }

    Write-Host 'Instalator z oknami'
    Start-Process $Instalator
    # Instalator uruchamia swoją kopię z folderu tymczasowego i to ona ma okno
    $null = Czekaj { Okno 'Przesmyk-instalator*' }
    Start-Sleep 2; Obrazek '1-instalator'
    Klawisz (Okno 'Przesmyk-instalator*').Id '{ENTER}'
    Sprawdz 'pliki trafiły na miejsce' (Czekaj { Test-Path "$app\unins000.exe" } 60)
    Start-Sleep 4; Obrazek '2-gotowe'
    Klawisz (Okno 'Przesmyk-instalator*').Id '{ENTER}'
    Sprawdz 'ostatnia strona uruchomiła program' (Czekaj { Okno 'przesmyk' } 60)
    Start-Sleep 8; Obrazek '3-program'

    Write-Host 'Aktualizacja przy działającym programie'
    $stary = (Get-Process przesmyk).Id
    Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
    Sprawdz 'stary program się zamknął' (-not (Get-Process -Id $stary -ErrorAction Ignore))

    Write-Host 'Odinstalowanie z oknami, przy działającym programie'
    Start-Process $program
    $null = Czekaj { Okno 'przesmyk' } 60
    Start-Process "$app\unins000.exe"
    $null = Czekaj { Okno '_unins*' }
    Start-Sleep 2; Obrazek '4-odinstalowanie'
    Klawisz (Okno '_unins*').Id 'y'
    Start-Sleep 3; Obrazek '5-pytanie-o-dane'
    Klawisz (Okno '_unins*').Id '{ENTER}'
    $null = Czekaj { -not (Test-Path $program) } 60
    Start-Sleep 3; Obrazek '6-koniec'
    if (Okno '_unins*') { Klawisz (Okno '_unins*').Id '{ENTER}' }
    $null = Czekaj { -not (Test-Path $app) }
    Zniknal
    Sprawdz 'kod i znajomi zostali' (Test-Path "$env:LOCALAPPDATA\Przesmyk\tozsamosc.bin")
}
else {
    New-Item $dane, $odebrane -ItemType File -Force | Out-Null

    Write-Host 'Instalacja'
    Sprawdz 'instalator skończył bez błędu' ((Uruchom $Instalator $cicho) -eq 0)
    Sprawdz 'zainstalował się bez praw administratora' (Select-String -Path $dziennik -SimpleMatch 'Administrative install mode: No' -Quiet)
    foreach ($p in 'przesmyk.exe', 'przesmyk-mcp.exe', 'LICENCJE.txt') { Sprawdz "jest $p" (Test-Path "$app\$p") }
    Sprawdz 'skrót w menu Start prowadzi do programu' ((New-Object -ComObject WScript.Shell).CreateShortcut($skrot).TargetPath -eq $program)
    $w = Get-ItemProperty "HKCU:\$wpis"
    Sprawdz "na liście programów jest $($w.DisplayName) $($w.DisplayVersion)" ($w.DisplayName -eq 'Przesmyk' -and $w.DisplayVersion -eq (Get-Item $program).VersionInfo.ProductVersion)
    Sprawdz 'niczego nie ma we wpisach całego komputera' (-not (Test-Path "HKLM:\$wpis"))
    Sprawdz 'sam nie włączył startu z Windows' (-not (Get-ItemProperty $autostart).PSObject.Properties['Przesmyk'])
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
    Sprawdz 'danych nie ma' (-not (Test-Path "$env:LOCALAPPDATA\Przesmyk") -and -not (Test-Path "$env:ProgramData\Przesmyk"))
    Sprawdz 'odebrane pliki zostały' (Test-Path $odebrane)
}

if ($zle) {
    Write-Host "Problemów: $zle. Koniec dziennika instalatora:"
    Get-Content $dziennik -Tail 60 -ErrorAction Ignore
    exit 1
}
Write-Host 'Instalator działa.'
exit 0
