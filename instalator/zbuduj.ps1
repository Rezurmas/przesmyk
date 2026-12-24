# Składa instalator: buduje program, sprawdza gotowe pliki, zbiera licencje bibliotek i pakuje wszystko w jeden plik.
#
#   pwsh instalator/zbuduj.ps1            cały instalator, wynik w folderze target/instalator
#   pwsh instalator/zbuduj.ps1 -Atrapy    sam skrypt instalatora na pustych plikach, bez budowania programu
#
# Podpisany instalator powstaje w dwóch krokach, a podpisuje się po każdym z nich:
#
#   pwsh instalator/zbuduj.ps1 -Krok pliki         do podpisania: *.exe i uninst-*.e32 w folderze target/instalator/pliki
#   pwsh instalator/zbuduj.ps1 -Krok instalator    do podpisania: target/instalator/Przesmyk-instalator.exe
#
# Drugi krok bez podpisów składa zwykły, niepodpisany instalator.
#
# Potrzebne są Rust, Node i Inno Setup 6.7. Niczego nie pobiera poza bibliotekami, których wymaga Cargo.
#Requires -Version 7.4
param([switch]$Atrapy, [ValidateSet('pliki', 'instalator')][string]$Krok)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$repo = Split-Path $PSScriptRoot
Set-Location $repo

$cel = if ($env:CARGO_TARGET_DIR) { [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR) } else { Join-Path $repo 'target' }
$gotowe = Join-Path $cel 'instalator'
$pliki = Join-Path $gotowe 'pliki'
$wersja = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value

if ($Krok -ne 'instalator') {
    Remove-Item $gotowe -Recurse -Force -ErrorAction Ignore
    New-Item $pliki -ItemType Directory -Force | Out-Null
}
if ($Atrapy) {
    foreach ($p in 'przesmyk.exe', 'przesmyk-mcp.exe', 'LICENCJE.txt') { Set-Content (Join-Path $pliki $p) 'atrapa' }
}
elseif ($Krok -ne 'instalator') {
    # Bez tego w programie zostałyby ścieżki z tego komputera, a w nich nazwa użytkownika. Gdy pasuje kilka, liczy się ostatnia.
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $rust = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $HOME '.rustup' }
    $zamien = [ordered]@{ $HOME = 'dom'; $rust = 'rust'; $cargo = 'cargo'; $repo = 'przesmyk'; $cel = 'budowa' }
    # Znak 31 zamiast spacji, bo ścieżki mogą mieć spacje
    $env:CARGO_ENCODED_RUSTFLAGS = ($zamien.GetEnumerator() | ForEach-Object { "--remap-path-prefix=$($_.Key)=$($_.Value)" }) -join [char]31
    cargo build --release --locked -p przesmyk -p przesmyk-mcp
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $exe = 'przesmyk.exe', 'przesmyk-mcp.exe' | ForEach-Object { Join-Path $cel "release/$_" }
    node narzedzia/sprawdz-program.mjs @exe
    Copy-Item $exe $pliki
    node narzedzia/licencje.mjs (Join-Path $pliki 'LICENCJE.txt')
}

$iscc = @((Get-Command ISCC.exe -ErrorAction Ignore).Source) + ("${env:ProgramFiles(x86)}", $env:ProgramFiles, "$env:LOCALAPPDATA\Programs" | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" }) |
    Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) {
    Write-Host "Nie ma tu Inno Setup, więc jest sam program, bez instalatora: $pliki"
    exit 0
}
$parametry = "/DWersja=$wersja", "/DPliki=$pliki", "/O$gotowe", 'instalator/przesmyk.iss'
if ($Krok -eq 'pliki') {
    # Inno kończy tu błędem, bo prosi o podpis pod plikiem, który właśnie zostawiło
    $PSNativeCommandUseErrorActionPreference = $false
    & $iscc /DPodpisany @parametry
    if (@(Get-Item "$pliki/uninst-*.e32").Count -ne 1) { throw 'Inno nie zostawiło odinstalowania do podpisania' }
    Write-Host "Do podpisania są *.exe i uninst-*.e32: $pliki"
    exit 0
}
if ($Krok -eq 'instalator') {
    $dziela = @(Get-Item "$pliki/*.exe", "$pliki/uninst-*.e32" | Group-Object { (Get-AuthenticodeSignature $_.FullName).SignerCertificate.Thumbprint })
    if ($dziela.Count -ne 1) { throw "Podpisane są tylko niektóre pliki albo różnymi podpisami: $pliki" }
    if ($dziela[0].Name) { $parametry = @('/DPodpisany') + $parametry }
}
& $iscc @parametry
$instalator = Join-Path $gotowe 'Przesmyk-instalator.exe'
Write-Host ("Gotowe: {0}, {1:N1} MB, wersja {2}" -f $instalator, ((Get-Item $instalator).Length / 1MB), $wersja)
Write-Host "SHA-256: $((Get-FileHash $instalator).Hash)"
