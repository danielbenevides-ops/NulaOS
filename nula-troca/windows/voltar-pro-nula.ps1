# voltar-pro-nula.ps1 — liga o NulaOS no próximo boot (só uma vez) e HIBERNA
# o Windows. O Nula acorda da hibernação exatamente de onde você saiu, e na
# volta (nula-windows) o Windows também acorda com tudo aberto.
# -Reiniciar: o jeito antigo, reinicia o Windows em vez de hibernar.
# -SemAnimacao: troca sem a animação do ∅ por cima da tela.
# Usa só o bcdedit do próprio Windows. Não mexe em anticheat nenhum.
param([switch]$Simular, [switch]$Reiniciar, [switch]$SemAnimacao)
$ErrorActionPreference = 'Stop'

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $args2 = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($Simular) { $args2 += ' -Simular' }
    if ($Reiniciar) { $args2 += ' -Reiniciar' }
    if ($SemAnimacao) { $args2 += ' -SemAnimacao' }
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

# Animação do ∅ do NulaOS (fundo #050505, traço fino #b9b9ad), num processo
# à parte. Ela some sozinha quando o Windows volta da hibernação, com um
# clique ou depois de 2 minutos. Se der qualquer erro, a troca segue sem ela.
$animacao = @'
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
$cor = [Windows.Media.Color]::FromRgb(0xb9, 0xb9, 0xad)
$w = New-Object Windows.Window
$w.WindowStyle = 'None'; $w.ResizeMode = 'NoResize'; $w.Topmost = $true
$w.AllowsTransparency = $true; $w.ShowInTaskbar = $false; $w.WindowState = 'Maximized'
$w.Background = New-Object Windows.Media.SolidColorBrush ([Windows.Media.Color]::FromRgb(5, 5, 5))
$w.Opacity = 0; $w.Cursor = 'None'
$r = [Math]::Min([Windows.SystemParameters]::PrimaryScreenWidth, [Windows.SystemParameters]::PrimaryScreenHeight) * 0.085
$t = [Math]::Max(2, $r / 24)
$tela = New-Object Windows.Controls.Canvas
$tela.Width = 2.8 * $r; $tela.Height = 2.8 * $r
$anel = New-Object Windows.Shapes.Ellipse
$anel.Width = 2 * $r; $anel.Height = 2 * $r; $anel.StrokeThickness = $t
$anel.Stroke = New-Object Windows.Media.SolidColorBrush $cor
[Windows.Controls.Canvas]::SetLeft($anel, 0.4 * $r); [Windows.Controls.Canvas]::SetTop($anel, 0.4 * $r)
$perim = [Math]::PI * (2 * $r - $t) / $t
$anel.StrokeDashArray = New-Object Windows.Media.DoubleCollection (,[double[]]@($perim, $perim))
$anel.StrokeDashOffset = $perim
$risco = New-Object Windows.Shapes.Line
$e = 1.32 * $r * [Math]::Sqrt(0.5); $c = 1.4 * $r
$risco.X1 = $c - $e; $risco.Y1 = $c + $e; $risco.X2 = $c - $e; $risco.Y2 = $c + $e
$risco.StrokeThickness = $t; $risco.Stroke = $anel.Stroke
[void]$tela.Children.Add($anel); [void]$tela.Children.Add($risco)
$w.Content = $tela
$tela.HorizontalAlignment = 'Center'; $tela.VerticalAlignment = 'Center'
function Anima($alvo, $prop, $de, $ate, $ms, $atraso) {
    $a = New-Object Windows.Media.Animation.DoubleAnimation $de, $ate, ([Windows.Duration][TimeSpan]::FromMilliseconds($ms))
    $a.BeginTime = [TimeSpan]::FromMilliseconds($atraso)
    $a.EasingFunction = New-Object Windows.Media.Animation.CubicEase
    $alvo.BeginAnimation($prop, $a)
}
$w.Add_ContentRendered({
    Anima $w ([Windows.Window]::OpacityProperty) 0 1 350 0
    Anima $anel ([Windows.Shapes.Shape]::StrokeDashOffsetProperty) $perim 0 410 150
    Anima $risco ([Windows.Shapes.Line]::X2Property) ($c - $e) ($c + $e) 250 450
    Anima $risco ([Windows.Shapes.Line]::Y2Property) ($c + $e) ($c - $e) 250 450
})
$fechar = {
    $s = New-Object Windows.Media.Animation.DoubleAnimation 1, 0, ([Windows.Duration][TimeSpan]::FromMilliseconds(500))
    $s.Add_Completed({ $w.Close() })
    $w.BeginAnimation([Windows.Window]::OpacityProperty, $s)
}
$w.Add_MouseDown({ & $fechar }); $w.Add_KeyDown({ & $fechar })
# Um relógio de 1 s: se o intervalo real passou de 5 s, o PC dormiu e
# acabou de acordar, então o ∅ some. Depois de 120 voltas some de qualquer jeito.
$script:ultimo = [DateTime]::UtcNow; $script:voltas = 0
$relogio = New-Object Windows.Threading.DispatcherTimer
$relogio.Interval = [TimeSpan]::FromSeconds(1)
$relogio.Add_Tick({
    $agora = [DateTime]::UtcNow; $script:voltas++
    if (($agora - $script:ultimo).TotalSeconds -gt 5 -or $script:voltas -ge 120) { $relogio.Stop(); & $fechar }
    $script:ultimo = $agora
})
$relogio.Start()
[void]$w.ShowDialog()
'@

bcdedit /set '{fwbootmgr}' bootsequence $guid | Out-Null
if ($LASTEXITCODE -ne 0) { throw "O bcdedit recusou o próximo boot." }

if (-not $SemAnimacao) {
    try {
        $cod = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($animacao))
        Start-Process powershell -WindowStyle Hidden -ArgumentList "-NoProfile -STA -ExecutionPolicy Bypass -EncodedCommand $cod" | Out-Null
        Start-Sleep -Milliseconds 900
    } catch { }
}

if ($Reiniciar) { shutdown /r /t 0 } else { shutdown /h }
