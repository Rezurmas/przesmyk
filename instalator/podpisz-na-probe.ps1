# Podpisuje pliki próbnym certyfikatem. Dzięki temu każda zmiana sprawdza całą drogę podpisywania, a nie dopiero wydanie.
#
#   pwsh instalator/podpisz-na-probe.ps1 <pliki>
#
# Dopisuje certyfikat do zaufanych na całym komputerze, dlatego działa tylko na jednorazowym Windowsie GitHuba.
#Requires -Version 7.4
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Pliki)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Ten skrypt dopisuje próbny certyfikat do zaufanych, więc poza GitHubem nic nie robi.' }

$kto = 'CN=Przesmyk na próbę'
$certyfikat = Get-ChildItem Cert:\LocalMachine\My | Where-Object Subject -EQ $kto | Select-Object -First 1
if (-not $certyfikat) {
    $certyfikat = New-SelfSignedCertificate -Type CodeSigningCert -Subject $kto -CertStoreLocation Cert:\LocalMachine\My -NotAfter (Get-Date).AddDays(1)
    $magazyn = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
    $magazyn.Open('ReadWrite')
    $magazyn.Add($certyfikat)
    $magazyn.Close()
}

$signtool = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'Nie ma programu signtool z Windows SDK' }
$pelne = (Get-Item $Pliki).FullName
# Serwer czasu bywa chwilowo niedostępny, a to nie jest błąd w naszym skrypcie
foreach ($zegar in 'http://timestamp.digicert.com', 'http://timestamp.sectigo.com', 'http://time.certum.pl') {
    & $signtool.FullName sign /sm /sha1 $certyfikat.Thumbprint /fd SHA256 /tr $zegar /td SHA256 $pelne
    if ($LASTEXITCODE -eq 0) { exit 0 }
}
throw 'Nie udało się podpisać plików'
