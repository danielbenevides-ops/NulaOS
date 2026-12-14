# NulaOS no SSD secundário, sem pendrive

O `preparar-ssd.ps1` prepara o SSD secundário pra bootar o instalador do
NulaOS direto dele. O disco do Windows nunca é tocado (o script recusa).

> **Esse SSD vai ser APAGADO inteiro.** Tire seus arquivos dele antes e
> confira que eles abrem no outro disco. Mexer em disco sempre tem risco.

## Passo a passo

1. **Tire seus arquivos** do SSD secundário (copie pro disco do Windows).
2. **Baixe a ISO**: no GitHub do repo, aba **Actions** > run **nula-iso** mais
   recente (com o check verde) > artifact **NulaOS-iso**. Deixe o
   `NulaOS-iso.zip` na pasta **Downloads**. Dentro dele vêm a ISO, este
   LEIA-ME e o `preparar-ssd.ps1`: tire só o `.ps1` do zip (a ISO o script
   acha sozinho no zip).
3. **Desligue o Secure Boot** no BIOS (Del ao ligar). Depois de instalado dá
   pra ligar de novo com o `nula-sb`, que vem com o nula-troca.
4. **Simule primeiro** (não muda nada, só mostra):

       powershell -ExecutionPolicy Bypass -File preparar-ssd.ps1 -Simular

5. **Rode de verdade**: botão direito no `preparar-ssd.ps1` > **Executar com o
   PowerShell** (aceite o pedido de administrador). Ele lista os discos, você
   digita o número do SSD secundário, ele mostra o que ainda tem lá dentro e
   só apaga se você digitar `APAGAR <número>`. Depois copia a ISO pra uma
   partição de 4 GB e marca o NulaOS **só pro próximo boot**.
6. **Reinicie** (Reiniciar, não Desligar). O PC entra no instalador do NulaOS
   uma vez, no modo RAM. Se o script avisou que o firmware não aceitou a
   entrada, aperte F11 (ou F12/F8/Esc, depende da placa) ao ligar e escolha o
   SSD secundário.
7. Na live, abra um terminal (Super+Enter) e rode `sudo nula-instalar`. Ele
   já sugere o SSD da live (marcado "este tem a live") e marca o do Windows
   como "tem Windows". Escolha o SSD secundário e digite `APAGAR`.
8. Pronto: ao reiniciar, entra o NulaOS, e o Windows aparece no menu do GRUB.
   Pra trocar pro Windows sem fechar nada (`nula-windows`), instale depois o
   nula-troca: `sudo sh nula-troca/instalar.sh` (veja `nula-troca/README.md`).

Tamanho: o NulaOS precisa de **40 GB no mínimo**; pra jogar pela Steam,
**150 GB ou mais**.

## Desfazer (antes de instalar)

    powershell -ExecutionPolicy Bypass -File preparar-ssd.ps1 -Desfazer

Tira a entrada "NulaOS instalador" do boot e apaga a partição `VOID_LIVE`
(pede o número do disco e `SIM`). O SSD fica vazio; pra usar de novo no
Windows, crie um volume nele pelo Gerenciamento de Disco (`diskmgmt.msc`).
