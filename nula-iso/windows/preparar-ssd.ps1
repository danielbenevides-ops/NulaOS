<#
preparar-ssd.ps1 - prepara o SSD secundário pra instalar o NulaOS sem pendrive.

O que faz (só no disco que você escolher; o disco do Windows nunca é tocado):
  1. mostra o que ainda tem no disco e só segue se você digitar APAGAR <número>;
  2. APAGA esse disco inteiro e cria uma partição de 4 GB, FAT32, chamada VOID_LIVE;
  3. copia os arquivos da ISO do NulaOS pra ela e liga a opção "RAM" do boot
     (a live vai toda pra memória, e o disco fica livre pro instalador);
  4. cria a entrada "NulaOS instalador" no boot do PC e marca ela só pro
     PRÓXIMO boot (o Windows continua sendo o padrão);
  5. muda o tipo da partição nova pra "EFI System", pro BIOS listar o disco.

Uso:
  powershell -ExecutionPolicy Bypass -File preparar-ssd.ps1 -Simular   # só mostra, não muda nada
  powershell -ExecutionPolicy Bypass -File preparar-ssd.ps1            # faz de verdade
  ... -Iso C:\caminho\NulaOS-iso.zip   (ou o .iso; padrão: o mais novo em Downloads)
  ... -Desfazer                        (tira a entrada de boot e a partição VOID_LIVE)

COMO DESFAZER (antes de instalar o NulaOS):
  - Rode este script com -Desfazer. Ele apaga a entrada "NulaOS instalador" do
    boot e a partição VOID_LIVE do disco que você escolher.
  - O disco fica vazio (os dados antigos dele já tinham ido embora no passo 2).
  - Na mão, se o script não rodar:
      bcdedit /enum firmware             (ache o {GUID} de "NulaOS instalador")
      bcdedit /delete {GUID}
      diskpart > select disk N > select partition P > delete partition override
  - Depois que o NulaOS foi instalado, a partição VOID_LIVE vira a partição de
    boot dele: NÃO apague (o -Desfazer só apaga partição com o nome VOID_LIVE).

Só usa coisa que já vem no Windows: módulo Storage, bcdedit, diskpart, robocopy.
#>
[CmdletBinding()]
param(
    [switch]$Simular,
    [string]$Iso,
    [switch]$Desfazer
)
$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------
# Constantes
# ---------------------------------------------------------------------------
$ROTULO      = 'VOID_LIVE'                                # o dracut procura a live por esse nome
$NOME_BCD    = 'NulaOS instalador'                        # nome da entrada de boot
$TAM_LIVE    = [int64]4GB                                 # partição dos arquivos da live
$MiB         = [int64]1MB
$GUID_ESP    = 'c12a7328-f81f-11d2-ba4b-00a0c93ec93b'     # EFI System
$GUID_DADOS  = '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}'   # dados básicos (NTFS, FAT...)
$RE_GUID     = '\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}'
# linha "default=linux" do grub_void.cfg (aceita "set default=", aspas e espaços)
$RE_DEFAULT  = '(?m)^([ \t]*(?:set[ \t]+)?default[ \t]*=[ \t]*)"?linux"?(?=[ \t]*\r?$)'

# ---------------------------------------------------------------------------
# Acha a ISO (ou o zip do GitHub Actions) mais nova na pasta Downloads
# ---------------------------------------------------------------------------
function AcharIsoPadrao {
    $pasta = $null
    try { $pasta = (New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path } catch { }
    if (-not $pasta -or -not (Test-Path -LiteralPath $pasta)) { $pasta = Join-Path $env:USERPROFILE 'Downloads' }
    if (-not (Test-Path -LiteralPath $pasta)) { return $null }
    # olha a pasta e um nível abaixo (caso o zip já tenha sido extraído numa pasta)
    $c = Get-ChildItem -LiteralPath $pasta -Recurse -Depth 1 -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -like 'NulaOS*.iso' -or $_.Name -like 'NulaOS-iso*.zip' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($c) { return $c.FullName }
    return $null
}

# ---------------------------------------------------------------------------
# Vira administrador (repassando os parâmetros). O caminho da ISO é resolvido
# antes, porque o administrador pode ser outro usuário, com outra Downloads.
# ---------------------------------------------------------------------------
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    if (-not $Desfazer) {
        if ($Iso -and (Test-Path -LiteralPath $Iso)) { $Iso = (Resolve-Path -LiteralPath $Iso).Path }
        elseif (-not $Iso) { $Iso = AcharIsoPadrao }
    }
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    if ($Simular)  { $a += '-Simular' }
    if ($Desfazer) { $a += '-Desfazer' }
    if ($Iso)      { $a += '-Iso'; $a += "`"$Iso`"" }
    try { Start-Process powershell -Verb RunAs -ArgumentList ($a -join ' ') }
    catch {
        Write-Host 'Precisa aceitar o pedido de administrador (UAC) pra continuar.' -ForegroundColor Red
        Read-Host 'Aperte Enter pra fechar' | Out-Null
    }
    exit
}

# ---------------------------------------------------------------------------
# Ajudantes
# ---------------------------------------------------------------------------
function Titulo([string]$t) { Write-Host ''; Write-Host "== $t ==" -ForegroundColor Cyan }
function Aviso([string]$t)  { Write-Host $t -ForegroundColor Yellow }
function EmGB($b)           { '{0:N1} GB' -f ([double]$b / 1GB) }
function AlinharCima([int64]$v)  { $r = $v % $MiB; if ($r -eq 0) { return $v }; return $v + ($MiB - $r) }
function AlinharBaixo([int64]$v) { return $v - ($v % $MiB) }

# Letra da partição ("D") ou $null
function LetraDe($p) {
    $l = "$($p.DriveLetter)"
    if ($l -match '^[A-Za-z]$') { return $l.ToUpper() }
    return $null
}

# Volume da partição (ou $null: MSR, recuperação sem volume etc.)
function VolumeDe($p) {
    try { return ($p | Get-Volume -ErrorAction Stop) } catch { return $null }
}

# Faz a mudança, ou só mostra no modo -Simular.
function Fazer([string]$__desc, [scriptblock]$__acao) {
    if ($Simular) { Write-Host "  [simulação] faria: $__desc" -ForegroundColor Yellow; return }
    Write-Host "  -> $__desc"
    & $__acao
}

# Roda o bcdedit e para se der erro. Devolve a saída num texto só.
function Bcd {
    $ErrorActionPreference = 'Continue'   # no PS 5.1, stderr de programa com 'Stop' vira exceção
    $saida = & bcdedit.exe @args 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "bcdedit $($args -join ' ') falhou: $($saida -join ' ')" }
    return ($saida -join "`n")
}

# Roda um script do diskpart (arquivo temporário). Devolve código e saída.
function Diskpart([string[]]$linhas) {
    $arq = Join-Path $env:TEMP ('nula-diskpart-' + [guid]::NewGuid().ToString('N').Substring(0, 8) + '.txt')
    [IO.File]::WriteAllLines($arq, $linhas, [Text.Encoding]::ASCII)
    $ErrorActionPreference = 'Continue'
    try {
        $saida = & diskpart.exe /s $arq 2>&1 | ForEach-Object { "$_" }
        $rc = $LASTEXITCODE
    } finally { Remove-Item -LiteralPath $arq -Force -ErrorAction SilentlyContinue }
    return [pscustomobject]@{ Codigo = $rc; Saida = ($saida -join "`n") }
}

# Confirma no diskpart que "partition P" do disco N é mesmo a que começa em $offset
# (por segurança: a numeração do diskpart e a do Get-Partition costumam bater, mas confere).
function DiskpartConfere([int]$n, [int]$pn, [int64]$offset) {
    $r = Diskpart @("select disk $n", "select partition $pn", 'detail partition')
    return ($r.Codigo -eq 0 -and $r.Saida -match "(^|\D)$offset(\D|$)")
}

# Entradas "NulaOS instalador" que já existem (de uma vez anterior)
function AcharEntradasInstalador {
    $guids = @()
    foreach ($tipo in @('firmware', 'all')) {
        $saida = ''
        try { $saida = Bcd '/enum' $tipo } catch { continue }
        foreach ($bloco in ($saida -split "\n\s*\n")) {
            if ($bloco -match [regex]::Escape($NOME_BCD)) {
                $m = [regex]::Match($bloco, $RE_GUID)
                if ($m.Success) { $guids += $m.Value.ToLower() }
            }
        }
    }
    return @($guids | Select-Object -Unique)
}

# Discos que têm o Windows (boot, sistema, ou o disco do C:)
function DiscosDoWindows {
    $n = @()
    foreach ($d in Get-Disk) { if ($d.IsBoot -or $d.IsSystem) { $n += [int]$d.Number } }
    try { $n += [int](Get-Partition -DriveLetter $env:SystemDrive.Substring(0, 1)).DiskNumber } catch { }
    return @($n | Select-Object -Unique)
}

# Fim útil do disco: deixa 1 MiB no fim (a cópia de segurança da tabela GPT fica lá)
function FimUtil($disco) { return AlinharBaixo ([int64]$disco.Size - $MiB) }

# Espaços não alocados >= 1 GiB, alinhados em 1 MiB. Cada um diz qual partição vem antes.
function AcharBuracos($disco, $parts) {
    $fim = FimUtil $disco
    $cursor = $MiB                       # o 1o MiB é da tabela GPT
    $antes = $null
    $lista = @()
    foreach ($p in ($parts | Sort-Object Offset)) {
        $ini = AlinharCima $cursor
        $f = AlinharBaixo ([int64]$p.Offset)
        if ($f - $ini -ge 1GB) { $lista += [pscustomobject]@{ Inicio = $ini; Fim = $f; Tamanho = $f - $ini; Antes = $antes } }
        $pf = [int64]$p.Offset + [int64]$p.Size
        if ($pf -gt $cursor) { $cursor = $pf }
        $antes = $p
    }
    $ini = AlinharCima $cursor
    if ($fim - $ini -ge 1GB) { $lista += [pscustomobject]@{ Inicio = $ini; Fim = $fim; Tamanho = $fim - $ini; Antes = $antes } }
    return $lista
}

# Mostra os discos e as partições. Devolve os números dos discos do Windows.
function MostrarDiscos {
    $win = DiscosDoWindows
    Titulo 'Discos deste PC'
    foreach ($d in (Get-Disk | Sort-Object Number)) {
        $marca = ''
        if ($win -contains [int]$d.Number) { $marca = '  <- Windows (não pode)' }
        Write-Host ("Disco {0}: {1}  {2}  {3}  {4}{5}" -f $d.Number, $d.FriendlyName, (EmGB $d.Size), $d.PartitionStyle, $d.BusType, $marca)
        if ($marca) { continue }
        $parts = @(Get-Partition -DiskNumber $d.Number -ErrorAction SilentlyContinue | Sort-Object Offset)
        foreach ($p in $parts) {
            $v = VolumeDe $p
            $l = LetraDe $p
            $txt = "    partição {0}  {1}  {2}  {3}" -f $p.PartitionNumber, $(if ($l) { "$($l):" } else { '--' }), (EmGB $p.Size), $p.Type
            if ($v) {
                $txt += "  $($v.FileSystem)"
                if ($v.FileSystemLabel) { $txt += "  '$($v.FileSystemLabel)'" }
                if ($v.Size -gt 0) { $txt += "  usado $(EmGB ($v.Size - $v.SizeRemaining)) / livre $(EmGB $v.SizeRemaining)" }
            }
            Write-Host $txt
        }
        foreach ($b in (AcharBuracos $d $parts)) { Write-Host "    (não alocado: $(EmGB $b.Tamanho))" -ForegroundColor DarkGray }
    }
    return $win
}

# ---------------------------------------------------------------------------
# Estado pra limpar no fim
# ---------------------------------------------------------------------------
$script:pastaTemp = $null      # onde o zip foi extraído
$script:isoMontada = $null     # caminho da ISO que ESTE script montou

# ---------------------------------------------------------------------------
# -Desfazer
# ---------------------------------------------------------------------------
function Desfazer {
    Titulo 'Desfazer'
    Aviso 'Isso tira a entrada "NulaOS instalador" do boot e apaga a partição VOID_LIVE.'
    Aviso 'Use só se AINDA NÃO instalou o NulaOS (depois de instalado, ela é o boot dele).'
    $win = @(MostrarDiscos)

    $entradas = @(AcharEntradasInstalador)
    if ($entradas.Count) { Write-Host "Entradas de boot achadas: $($entradas -join ', ')" } else { Write-Host 'Nenhuma entrada "NulaOS instalador" no boot.' }

    $n = $null; $alvos = @()
    $resp = Read-Host 'Número do disco com a partição VOID_LIVE (Enter = só tirar a entrada de boot)'
    if ($resp) {
        if ($resp -notmatch '^\d+$') { throw 'Isso não é um número de disco.' }
        $n = [int]$resp
        if ($win -contains $n) { throw "O disco $n é o do Windows. Não mexo nele." }
        $disco = Get-Disk -Number $n
        foreach ($p in @(Get-Partition -DiskNumber $n -ErrorAction SilentlyContinue)) {
            $v = VolumeDe $p
            if ($v -and $v.FileSystemLabel -eq $ROTULO -and [int64]$p.Size -le 8GB) { $alvos += $p }
        }
        if (-not $alvos.Count) {
            Aviso "Não achei partição chamada $ROTULO (até 8 GB) no disco $n. Se o NulaOS já foi instalado, isso é normal."
        }
    }

    Titulo 'Vai fazer'
    foreach ($g in $entradas) { Write-Host "  apagar a entrada de boot $g ($NOME_BCD)" }
    foreach ($p in $alvos) { Write-Host "  apagar a partição $($p.PartitionNumber) do disco $n ($(EmGB $p.Size), $ROTULO)" }
    if (-not $entradas.Count -and -not $alvos.Count) { Write-Host '  nada.'; return }
    Write-Host '  Nenhuma outra partição é tocada (nem aumentada).'
    if ((Read-Host 'Digite SIM pra continuar').Trim() -ne 'SIM') { throw 'Cancelado. Nada foi mudado.' }

    foreach ($g in $entradas) { Fazer "bcdedit /delete $g" { Bcd '/delete' $g | Out-Null } }
    foreach ($p in $alvos) {
        $pn = [int]$p.PartitionNumber; $off = [int64]$p.Offset
        Fazer "apagar a partição $pn do disco $n" {
            try { Remove-Partition -DiskNumber $n -PartitionNumber $pn -Confirm:$false }
            catch {
                # partição do tipo EFI às vezes só sai pelo diskpart com override
                if (-not (DiskpartConfere $n $pn $off)) { throw "Não consegui confirmar a partição $pn no diskpart; apague pelo Gerenciamento de Disco." }
                $r = Diskpart @("select disk $n", "select partition $pn", 'delete partition override')
                if ($r.Codigo -ne 0) { throw "O diskpart não apagou a partição: $($r.Saida)" }
            }
        }
    }
    Write-Host ''
    Write-Host 'Pronto. O espaço ficou como "não alocado".' -ForegroundColor Green
    Write-Host 'Se desistiu e quer ele de volta na partição de dados: Gerenciamento de Disco (diskmgmt.msc)'
    Write-Host '> botão direito na partição de dados > Estender volume.'
}

# ---------------------------------------------------------------------------
# Preparar (o caminho normal)
# ---------------------------------------------------------------------------
function Preparar {
    # --- 1. aviso de backup ---------------------------------------------------
    Titulo 'NulaOS no SSD secundário (sem pendrive)'
    if ($Simular) { Aviso 'MODO SIMULAÇÃO: confere tudo e mostra o que faria. Não muda nada.' }
    Write-Host ''
    Write-Host 'Faça backup do que importa antes; mexer em disco sempre tem risco.' -ForegroundColor Red
    Write-Host 'Este script APAGA o disco que você escolher (só ele). Tire seus arquivos dele antes.'
    Read-Host 'Aperte Enter pra continuar (ou feche a janela pra sair)' | Out-Null

    # --- 2. UEFI e Secure Boot -------------------------------------------------
    Titulo 'Conferindo o PC'
    $uefi = $null
    if ($env:firmware_type) { $uefi = ($env:firmware_type -eq 'UEFI') }
    else {
        try {
            $s = Bcd '/enum' '{current}'
            if ($s -match 'winload\.efi') { $uefi = $true } elseif ($s -match 'winload\.exe') { $uefi = $false }
        } catch { }
        if ($null -eq $uefi) {
            try { Confirm-SecureBootUEFI | Out-Null; $uefi = $true }
            catch [System.PlatformNotSupportedException] { $uefi = $false }
            catch { }
        }
    }
    if ($uefi -eq $false) { throw 'Este PC está em modo BIOS/Legacy (CSM). Esse jeito de instalar precisa de UEFI.' }
    if ($null -eq $uefi) { Aviso 'Não consegui confirmar se o PC é UEFI; sigo assumindo que é.' } else { Write-Host 'Firmware: UEFI' }

    $sb = $null
    try { $sb = Confirm-SecureBootUEFI } catch { $sb = $null }
    if ($sb -eq $true) {
        $msg = "O Secure Boot está LIGADO. O boot da ISO do NulaOS não é assinado, então o PC recusaria.`n" +
               "Entre no BIOS/UEFI (Del ou F2 ao ligar), desligue o Secure Boot e rode de novo.`n" +
               "Depois de instalado dá pra ligar de volta com o nula-sb, de dentro do NulaOS."
        if ($Simular) { Aviso $msg; Aviso '(na hora de verdade eu pararia aqui; na simulação sigo pra mostrar o resto)' }
        else { throw $msg }
    } elseif ($sb -eq $false) { Write-Host 'Secure Boot: desligado' }
    else { Aviso 'Não consegui ler o Secure Boot; se o boot falhar, confira se está desligado no BIOS.' }

    # --- 3. ISO (ou zip), hash -------------------------------------------------
    Titulo 'ISO do NulaOS'
    if (-not $Iso) { $Iso = AcharIsoPadrao }
    if (-not $Iso -or -not (Test-Path -LiteralPath $Iso)) {
        throw "Não achei a ISO. Baixe o NulaOS-iso.zip (aba Actions do repositório) pra pasta Downloads, ou use -Iso caminho."
    }
    $Iso = (Resolve-Path -LiteralPath $Iso).Path
    Write-Host "Arquivo: $Iso"
    $isoArq = $Iso
    if ($Iso -match '\.zip$') {
        $script:pastaTemp = Join-Path $env:TEMP ('NulaOS-iso-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
        New-Item -ItemType Directory -Path $script:pastaTemp | Out-Null
        Write-Host 'Extraindo o zip (uns minutos)...'
        $pp = $ProgressPreference; $ProgressPreference = 'SilentlyContinue'   # a barra deixa o Expand-Archive lento demais
        try { Expand-Archive -LiteralPath $Iso -DestinationPath $script:pastaTemp -Force } finally { $ProgressPreference = $pp }
        $achou = Get-ChildItem -LiteralPath $script:pastaTemp -Recurse -File -Filter '*.iso' | Select-Object -First 1
        if (-not $achou) { throw 'O zip não tem nenhum .iso dentro.' }
        $isoArq = $achou.FullName
    }
    $sha = "$isoArq.sha256"
    if (-not (Test-Path -LiteralPath $sha)) {
        $s2 = Get-ChildItem -LiteralPath (Split-Path $isoArq) -File -Filter '*.sha256' -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($s2) { $sha = $s2.FullName } else { $sha = $null }
    }
    if ($sha) {
        $linha = (Get-Content -LiteralPath $sha | Where-Object { $_.Trim() } | Select-Object -First 1)
        $esperado = ("$linha".Trim() -split '\s+')[0].ToLower()
        if ($esperado -notmatch '^[0-9a-f]{64}$') { throw "O arquivo $sha não tem um SHA256 válido." }
        Write-Host 'Conferindo o SHA256 (uns segundos)...'
        $tem = (Get-FileHash -LiteralPath $isoArq -Algorithm SHA256).Hash.ToLower()
        if ($tem -ne $esperado) { throw "SHA256 não bate: a ISO veio corrompida. Baixe de novo.`n  esperado $esperado`n  calculado $tem" }
        Write-Host 'SHA256 confere.' -ForegroundColor Green
    } else { Aviso 'Sem arquivo .sha256 do lado da ISO; não deu pra conferir o download.' }

    # Monta a ISO já agora, pra recusar ISO errada ANTES de mexer em partição.
    $img = Get-DiskImage -ImagePath $isoArq
    if (-not $img.Attached) { $img = Mount-DiskImage -ImagePath $isoArq -StorageType ISO -PassThru; $script:isoMontada = $isoArq }
    $letraIso = $null
    for ($i = 0; $i -lt 20 -and -not $letraIso; $i++) {
        $v = Get-DiskImage -ImagePath $isoArq | Get-Volume -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($v -and "$($v.DriveLetter)" -match '^[A-Za-z]$') { $letraIso = "$($v.DriveLetter)" } else { Start-Sleep -Milliseconds 500 }
    }
    if (-not $letraIso) { throw 'Montei a ISO mas o Windows não deu uma letra pra ela.' }
    $raizIso = "$($letraIso):\"
    Write-Host "ISO montada em $raizIso"
    foreach ($r in @('boot\vmlinuz', 'boot\initrd', 'boot\grub\grub_void.cfg', 'LiveOS\squashfs.img')) {
        if (-not (Test-Path -LiteralPath (Join-Path $raizIso $r))) { throw "A ISO não tem $r. Não parece a ISO do NulaOS." }
    }
    if (-not (Test-Path -LiteralPath (Join-Path $raizIso 'EFI\BOOT\BOOTX64.EFI'))) {
        throw 'Essa ISO é de um build antigo (sem EFI\BOOT\BOOTX64.EFI). Baixe a ISO mais nova do Actions.'
    }
    $cfgIso = [IO.File]::ReadAllText((Join-Path $raizIso 'boot\grub\grub_void.cfg'))
    if ($cfgIso -notmatch 'linuxram') { throw 'Essa ISO não tem a opção de boot na RAM (linuxram). Baixe a ISO mais nova.' }
    if (-not [regex]::IsMatch($cfgIso, $RE_DEFAULT)) { throw 'Não achei a linha default=linux no grub_void.cfg da ISO. Build diferente do esperado.' }
    $arquivos = @(Get-ChildItem -LiteralPath $raizIso -Recurse -File -Force)
    $grandes = @($arquivos | Where-Object { $_.Length -ge 4GB })
    if ($grandes.Count) { throw "Tem arquivo de 4 GB ou mais na ISO ($($grandes[0].Name)); o FAT32 não aceita." }
    $totalIso = [int64](($arquivos | Measure-Object Length -Sum).Sum)
    if ($totalIso -gt ($TAM_LIVE - 256MB)) { throw "Os arquivos da ISO ($(EmGB $totalIso)) não cabem na partição de 4 GB." }
    Write-Host "Conteúdo da ISO: $($arquivos.Count) arquivos, $(EmGB $totalIso). Tudo certo."

    # --- 4. escolher o disco ---------------------------------------------------
    $win = @(MostrarDiscos)
    Write-Host ''
    Write-Host 'Obs.: se o SSD secundário aparece como "Windows", a partição de boot do Windows está nele;'
    Write-Host 'aí este script não mexe nele (pra não quebrar o boot do Windows).' -ForegroundColor DarkGray
    $disco = $null
    while (-not $disco) {
        $resp = Read-Host 'Número do disco que vai ser APAGADO pro NulaOS (Enter = sair)'
        if (-not $resp) { throw 'Cancelado. Nada foi mudado.' }
        if ($resp -notmatch '^\d+$') { Aviso 'Digite só o número (ex.: 1).'; continue }
        $d = Get-Disk | Where-Object { $_.Number -eq [int]$resp }
        if (-not $d) { Aviso "Não existe disco $resp."; continue }
        if ($win -contains [int]$d.Number) { Aviso 'Esse é o disco do Windows. Não pode.'; continue }
        if ("$($d.BusType)" -in @('USB', 'SD', 'MMC', 'File Backed Virtual', 'Virtual')) {
            Aviso "Esse disco é $($d.BusType). Aqui só vale SSD/HD interno (SATA/NVMe)."; continue
        }
        if ($d.IsOffline) { Aviso 'Esse disco está offline. Deixe online no Gerenciamento de Disco e rode de novo.'; continue }
        if ($d.IsReadOnly) { Aviso 'Esse disco está somente leitura.'; continue }
        if ([int64]$d.Size -lt 44GB) { Aviso "Esse disco tem só $(EmGB $d.Size); o NulaOS precisa de pelo menos 40 GB além dos 4 GB da live."; continue }
        $disco = $d
    }
    $n = [int]$disco.Number

    # --- 5. mostrar o que ainda tem nele --------------------------------------
    Titulo "O que ainda tem no disco $n (vai TUDO embora)"
    $parts = @(Get-Partition -DiskNumber $n -ErrorAction SilentlyContinue | Sort-Object Offset)
    $temArquivo = $false
    if (-not $parts.Count) { Write-Host '  nenhuma partição: o disco já está vazio.' }
    foreach ($p in $parts) {
        $v = VolumeDe $p
        $l = LetraDe $p
        $txt = "  partição {0}  {1}  {2}  {3}" -f $p.PartitionNumber, $(if ($l) { "$($l):" } else { '--' }), (EmGB $p.Size), $p.Type
        if ($v) {
            $txt += "  $($v.FileSystem)"
            if ($v.FileSystemLabel) { $txt += "  '$($v.FileSystemLabel)'" }
            if ($v.Size -gt 0) { $txt += "  com $(EmGB ($v.Size - $v.SizeRemaining)) usados" }
        }
        Write-Host $txt
        if ($l) {
            $itens = @(Get-ChildItem -LiteralPath "$($l):\" -Force -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notin @('System Volume Information', '$RECYCLE.BIN', '$Recycle.Bin') })
            foreach ($i in ($itens | Select-Object -First 12)) {
                $tipo = if ($i.PSIsContainer) { 'pasta' } else { EmGB $i.Length }
                Write-Host "      $($i.Name)  ($tipo)" -ForegroundColor Yellow
            }
            if ($itens.Count -gt 12) { Write-Host "      ... e mais $($itens.Count - 12) itens" -ForegroundColor Yellow }
            if ($itens.Count) { $temArquivo = $true }
        }
    }
    if ($temArquivo) {
        Write-Host ''
        Write-Host 'AINDA TEM ARQUIVO NESSE DISCO. Se for seu, copie pro outro disco antes e rode de novo.' -ForegroundColor Red
    }

    # --- 6. resumo -----------------------------------------------------------
    Titulo 'Resumo (nada foi mudado ainda)'
    Write-Host "Disco $($n): $($disco.FriendlyName), $(EmGB $disco.Size)" -ForegroundColor Red
    Write-Host '  1. APAGA o disco inteiro (todas as partições acima somem) e cria uma tabela GPT nova;'
    Write-Host "  2. cria uma partição de 4 GB, FAT32, nome $ROTULO, com os arquivos do instalador;"
    Write-Host "  3. o resto ($(EmGB ([int64]$disco.Size - $TAM_LIVE))) fica livre pro NulaOS;"
    Write-Host "  4. entrada de boot '$NOME_BCD' só pro próximo boot. O Windows continua o padrão."
    Write-Host 'NulaOS precisa de pelo menos 40 GB; pra jogar pela Steam, 150 GB ou mais.'
    Write-Host "O disco do Windows ($($win -join ', ')) não é tocado."
    Write-Host ''
    $frase = "APAGAR $n"
    if ((Read-Host "Digite $frase pra apagar o disco $n e seguir").Trim() -ne $frase) { throw 'Cancelado. Nada foi mudado.' }

    # --- 7. apagar e criar a partição -----------------------------------------
    Titulo 'Fazendo'
    Fazer "apagar o disco $n inteiro (Clear-Disk)" {
        # confere de novo, na hora, que não é o do Windows
        if ((DiscosDoWindows) -contains $n) { throw "O disco $n virou disco do Windows?! Parei sem apagar." }
        if ("$((Get-Disk -Number $n).PartitionStyle)" -ne 'RAW') {
            Clear-Disk -Number $n -RemoveData -RemoveOEM -Confirm:$false
        }
    }
    Fazer "criar tabela GPT nova no disco $n" {
        if ("$((Get-Disk -Number $n).PartitionStyle)" -eq 'RAW') { Initialize-Disk -Number $n -PartitionStyle GPT }
        if ("$((Get-Disk -Number $n).PartitionStyle)" -ne 'GPT') { throw "O disco $n não ficou GPT." }
        # o Windows cria uma partição MSR (128 MB) sozinho em disco GPT novo; ela fica, não atrapalha
    }
    $plano = [pscustomobject]@{ Offset = [int64]$MiB }
    if (-not $Simular) {
        $ocup = @(Get-Partition -DiskNumber $n -ErrorAction SilentlyContinue)
        $fim = [int64]$MiB
        foreach ($q in $ocup) { $qf = [int64]$q.Offset + [int64]$q.Size; if ($qf -gt $fim) { $fim = $qf } }
        $plano.Offset = AlinharCima $fim
    }
    $script:np = $null
    Fazer "criar partição de 4 GB no disco $n em $($plano.Offset) bytes" {
        $script:np = New-Partition -DiskNumber $n -Offset ([uint64]$plano.Offset) -Size ([uint64]$TAM_LIVE) -GptType $GUID_DADOS
    }
    Fazer "formatar SÓ a partição nova em FAT32, nome $ROTULO" {
        Start-Sleep -Seconds 2
        Format-Volume -Partition $script:np -FileSystem FAT32 -NewFileSystemLabel $ROTULO -Confirm:$false -Force | Out-Null
    }
    $letraNova = 'X'
    if (-not $Simular) {
        Write-Host '  (se o Windows abrir uma janela pedindo pra formatar algum disco, clique em Cancelar)' -ForegroundColor DarkGray
        $pnNova = [int]$script:np.PartitionNumber
        Start-Sleep -Seconds 2
        $np2 = Get-Partition -DiskNumber $n -PartitionNumber $pnNova
        if (-not (LetraDe $np2)) {
            Add-PartitionAccessPath -DiskNumber $n -PartitionNumber $pnNova -AssignDriveLetter
            Start-Sleep -Seconds 2
            $np2 = Get-Partition -DiskNumber $n -PartitionNumber $pnNova
        }
        $letraNova = LetraDe $np2
        if (-not $letraNova) { throw "Criei a partição $pnNova mas ela ficou sem letra. Rode -Desfazer e tente de novo." }
        $offNova = [int64]$np2.Offset
        Write-Host "  partição nova: $pnNova, letra $($letraNova):"
    }

    # --- copiar a ISO ---------------------------------------------------------
    $destino = "$($letraNova):\"
    Fazer "copiar $($arquivos.Count) arquivos ($(EmGB $totalIso)) de $raizIso pra $destino (robocopy)" {
        $ErrorActionPreference = 'Continue'
        & robocopy.exe $raizIso $destino /E /A-:R /R:2 /W:2 /NFL /NDL /NP /NJH | Out-Host
        if ($LASTEXITCODE -ge 8) { throw "O robocopy falhou (código $LASTEXITCODE)." }
    }
    if ($script:isoMontada) {
        Dismount-DiskImage -ImagePath $script:isoMontada | Out-Null
        $script:isoMontada = $null
    }
    if (-not $Simular -and -not (Test-Path -LiteralPath (Join-Path $destino 'EFI\BOOT\BOOTX64.EFI'))) {
        throw 'Não achei EFI\BOOT\BOOTX64.EFI na partição nova (ISO de build antigo?). Rode -Desfazer e use a ISO mais nova.'
    }

    # liga o modo RAM: default=linux -> default=linuxram (UTF-8 sem BOM, LF preservado)
    Fazer "trocar default=linux por default=linuxram em $($destino)boot\grub\grub_void.cfg" {
        $cfg = Join-Path $destino 'boot\grub\grub_void.cfg'
        (Get-Item -LiteralPath $cfg).IsReadOnly = $false
        $txt = [IO.File]::ReadAllText($cfg)
        $novoTxt = [regex]::Replace($txt, $RE_DEFAULT, '${1}linuxram')
        [IO.File]::WriteAllText($cfg, $novoTxt, (New-Object System.Text.UTF8Encoding($false)))
        if ([IO.File]::ReadAllText($cfg) -notmatch '(?m)^[ \t]*(set[ \t]+)?default[ \t]*=[ \t]*linuxram') { throw 'Não consegui trocar o default no grub_void.cfg.' }
    }

    # --- 8. entrada de boot ---------------------------------------------------
    Titulo 'Entrada de boot'
    foreach ($velha in (AcharEntradasInstalador)) {
        Fazer "apagar a entrada antiga $velha ($NOME_BCD)" { Bcd '/delete' $velha | Out-Null }
    }
    $script:g = $null
    $script:viaFirmware = $false
    Fazer "bcdedit /copy {bootmgr} /d `"$NOME_BCD`"" {
        $s = Bcd '/copy' '{bootmgr}' '/d' $NOME_BCD
        $script:g = [regex]::Match($s, $RE_GUID).Value
        if (-not $script:g) { throw "Não achei o GUID na resposta do bcdedit: $s" }
    }
    if ($Simular) {
        Fazer "bcdedit /set {novo} device partition=$($letraNova):" { }
        Fazer 'bcdedit /set {novo} path \EFI\BOOT\BOOTX64.EFI' { }
        Fazer 'conferir em bcdedit /enum firmware; se estiver lá: bcdedit /set {fwbootmgr} bootsequence {novo}' { }
    } else {
        $g = $script:g
        try {
            Fazer "bcdedit /set $g device partition=$($letraNova):" { Bcd '/set' $g 'device' "partition=$($letraNova):" | Out-Null }
            Fazer "bcdedit /set $g path \EFI\BOOT\BOOTX64.EFI" { Bcd '/set' $g 'path' '\EFI\BOOT\BOOTX64.EFI' | Out-Null }
            if ((Bcd '/enum' 'firmware') -match [regex]::Escape($g)) {
                Fazer "bcdedit /set {fwbootmgr} bootsequence $g (só o próximo boot)" { Bcd '/set' '{fwbootmgr}' 'bootsequence' $g | Out-Null }
                $script:viaFirmware = $true
            } else {
                Aviso 'Este PC não criou a entrada no firmware. Apagando a entrada e indo pelo plano B (menu de boot do BIOS).'
                Bcd '/delete' $g | Out-Null
            }
        } catch {
            try { Bcd '/delete' $g | Out-Null } catch { }
            throw
        }
    }

    # --- 9. tipo EFI System (por último) -------------------------------------
    Titulo 'Tipo da partição'
    if ($Simular) {
        Fazer "diskpart: select disk $n / select partition (nova) / set id=$GUID_ESP override" { }
    } else {
        if (DiskpartConfere $n $pnNova $offNova) {
            Fazer "diskpart: partição $pnNova do disco $n vira EFI System" {
                $r = Diskpart @("select disk $n", "select partition $pnNova", "set id=$GUID_ESP override")
                if ($r.Codigo -ne 0) { Aviso "O diskpart reclamou (código $($r.Codigo)); a partição fica como dados, o boot pela entrada continua valendo." }
            }
            $tipo = "$((Get-Partition -DiskNumber $n -PartitionNumber $pnNova).GptType)"
            if ($tipo -match $GUID_ESP) { Write-Host '  ok: agora é EFI System (o Windows pode tirar a letra dela; normal).' }
            else { Aviso '  O tipo não mudou. Sem problema grave: a entrada de boot aponta pra ela do mesmo jeito.' }
        } else {
            Aviso 'Não consegui confirmar a partição no diskpart; deixei o tipo como está (dados). O boot pela entrada continua valendo.'
        }
    }

    # --- fim -----------------------------------------------------------------
    Write-Host ''
    if ($Simular) { Write-Host 'Simulação terminou. Nada foi mudado.' -ForegroundColor Green; return }
    Write-Host "Pronto. Reinicie: o PC vai entrar no NulaOS uma vez (opção RAM). Lá, rode sudo nula-instalar e escolha esse SSD (o instalador marca ele como o da live)." -ForegroundColor Green
    if (-not $script:viaFirmware) {
        Aviso 'Como o firmware não aceitou a entrada, ao reiniciar abra o menu de boot do BIOS (F8, F11, F12 ou Esc,'
        Aviso 'depende da placa) e escolha o SSD secundário (pode aparecer como "UEFI: <nome do SSD>").'
    }
    Write-Host 'Use Reiniciar (não Desligar). Se não quiser agora, o próximo reinício já vai pro NulaOS.'
    $script:pronto = $true
}

# ---------------------------------------------------------------------------
# Principal
# ---------------------------------------------------------------------------
# As funções não devolvem valor (saída solta de comando atrapalharia); o sucesso vai em $script:pronto.
$script:pronto = $false
try {
    if ($Desfazer) { Desfazer } else { Preparar }
} catch {
    Write-Host ''
    Write-Host "PAREI: $($_.Exception.Message)" -ForegroundColor Red
} finally {
    if ($script:isoMontada) { try { Dismount-DiskImage -ImagePath $script:isoMontada | Out-Null } catch { } }
    if ($script:pastaTemp -and (Test-Path -LiteralPath $script:pastaTemp)) {
        Remove-Item -LiteralPath $script:pastaTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
if ($script:pronto) {
    $r = Read-Host 'Reiniciar agora? (s/N)'
    if ($r.Trim().ToLower() -eq 's') { shutdown.exe /r /t 5; exit }
}
Read-Host 'Aperte Enter pra fechar' | Out-Null
