# voltar-pro-nula.ps1 — liga o NulaOS no próximo boot (só uma vez) e HIBERNA
# o Windows. O Nula acorda da hibernação exatamente de onde você saiu, e na
# volta (nula-windows) o Windows também acorda com tudo aberto.
# -Reiniciar: o jeito antigo, reinicia o Windows em vez de hibernar.
# Usa só o bcdedit do próprio Windows. Não mexe em anticheat nenhum.
param([switch]$Simular, [switch]$Reiniciar)
$ErrorActionPreference = 'Stop'

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $args2 = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($Simular) { $args2 += ' -Simular' }
    if ($Reiniciar) { $args2 += ' -Reiniciar' }
    Start-Process powershell -Verb RunAs -ArgumentList $args2
    exit
}

# Cada entrada do firmware vem num bloco separado por linha em branco.
# Procura pelo nome "NulaOS" e pega o {GUID}; funciona em qualquer idioma.
$saida = (bcdedit /enum firmware) -join "`n"
$bloco = ($saida -split "\n\s*\n") | Where-Object { $_ -match 'NulaOS' -and $_ -notmatch 'NulaOS instalador' } | Select-Object -First 1
if (-not $bloco) { throw "Não achei a entrada NulaOS no firmware. No Nula, rode: sudo nula-sb entrada" }
$guid = [regex]::Match($bloco, '\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}').Value
if (-not $guid) { throw "Achei o NulaOS mas não o identificador dele." }

if ($Simular) {
    if ($Reiniciar) { Write-Host "faria: bcdedit /set {fwbootmgr} bootsequence $guid ; shutdown /r /t 0" }
    else { Write-Host "faria: powercfg /hibernate on ; powercfg /hibernate /type full ; bcdedit /set {fwbootmgr} bootsequence $guid ; shutdown /h" }
    exit
}

if (-not $Reiniciar) {
    # Hibernar precisa do hiberfil.sys completo (o "reduzido" só serve pra
    # inicialização rápida). Os dois comandos não mudam nada se já estiver assim.
    powercfg /hibernate on | Out-Null
    powercfg /hibernate /type full | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "O powercfg não ligou a hibernação. Rode com -Reiniciar pra voltar sem hibernar." }
}

bcdedit /set '{fwbootmgr}' bootsequence $guid | Out-Null
if ($LASTEXITCODE -ne 0) { throw "O bcdedit recusou o próximo boot." }
if ($Reiniciar) { shutdown /r /t 0 } else { shutdown /h }
