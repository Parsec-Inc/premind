<div align="center">

# premind

**lembretes pelo terminal que insistem até você confirmar**

Crie um lembrete numa linha. Na hora, o premind notifica e repete o aviso até você digitar a senha do lembrete, duas palavras aleatórias como `batata peixe`.

![Rust](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust)
![Linux](https://img.shields.io/badge/Linux-estático-2e7d32?logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-.exe-0078d4)
![macOS](https://img.shields.io/badge/macOS-universal-555555?logo=apple)
[![Release](https://img.shields.io/github/v/release/Parsec-Inc/premind?label=release&color=8e44ad)](https://github.com/Parsec-Inc/premind/releases/latest)

<img src="docs/screenshots/tui.png" alt="TUI do premind com um lembrete tocando" width="900">

</div>

## Como funciona

1. **Você cria:** `premind "fazer deploy da api" 14:30`. O premind responde com a senha do lembrete.
2. **Ele insiste:** na hora marcada chega uma notificação com som, e ela volta a cada minuto (ou no intervalo que você escolher) até alguém confirmar.
3. **Você confirma:** `premind ack batata peixe`, ou `Enter` na TUI. Lembretes que repetem já ficam marcados para a próxima vez.

A senha vem dentro da notificação, então você não precisa lembrar dela. O que ela garante é que o aviso só para quando você parou para ler.

<img src="docs/screenshots/cli.png" alt="Criando, listando e confirmando lembretes pela linha de comando" width="820">

## Instalar

Baixe da página [Releases](https://github.com/Parsec-Inc/premind/releases/latest):

| Sistema | Como |
|---|---|
| Fedora / openSUSE | `sudo dnf install ./premind-*.rpm` |
| Debian / Ubuntu | `sudo apt install ./premind_*.deb` |
| Arch | `yay -S premind-bin` (quando ligado) |
| Windows | `premind-X.Y.Z-x86_64.msi` |
| macOS | `brew install Parsec-Inc/tap/premind` (quando ligado) ou o `.tar.gz` |
| Qualquer um | `premind-linux` / `premind-windows.exe` direto (no Linux, `chmod +x premind-linux`) |

Não precisa configurar nada. O primeiro comando sobe o daemon que manda as notificações e o registra para iniciar junto com a sessão:

| Sistema | Onde o autostart fica |
|---|---|
| Hyprland | um bloco marcado no `execs.lua`, `hyprland.lua` ou `hyprland.conf` (com backup `.premind.bak`) |
| Outros Linux | `~/.config/autostart/premind.desktop` |
| macOS | LaunchAgent `com.parsec-inc.premind` |
| Windows | chave `Run` do usuário |

`premind uninstall` tira o autostart, e ele não volta sozinho. `premind install` registra de novo.

## Quando

O que vem depois do texto diz quando tocar. Dá para combinar:

| Exemplo | Toca |
|---|---|
| `14:30` ou `14h30` | hoje às 14:30, ou amanhã se já passou |
| `9h` | às 9:00 |
| `amanha 9:00` | amanhã às 9:00 (`amanhã` e `tomorrow` também valem) |
| `24/12 10:00` | nesse dia (`24/12/2027` para outro ano) |
| `in 20m` | daqui a 20 minutos (`s`, `m`, `h`, `d`; `1h30m` também vale) |
| `each 3h` | a cada 3 horas, começando daqui a 3 horas |
| `each 1d 9:00` | todo dia às 9:00, mesmo na troca de horário de verão |
| `each 7d 15/12 9:00` | toda semana, a partir de 15/12 às 9:00 |

`--nag` muda o intervalo entre os avisos até você confirmar (padrão `1m`):

```bash
premind "fazer deploy da api" 14:30
premind "beber água" each 1h --nag 5m
premind "standup" each 1d 9:00
premind "reunião" amanha 9:00
premind "pagar boleto" 24/12 10:00
premind "tirar o bolo" in 40m
premind ack batata peixe
```

## TUI

`premind` sem argumentos abre a TUI. Ela mostra quanto falta para cada lembrete, deixa os que estão tocando pulsando em vermelho e traz o estado do daemon no topo.

<table>
  <tr>
    <td><img src="docs/screenshots/novo.png" alt="Modal de novo lembrete"></td>
    <td><img src="docs/screenshots/confirmar.png" alt="Confirmando um lembrete com a senha"></td>
  </tr>
</table>

| Tecla | Ação | Tecla | Ação |
|---|---|---|---|
| `a` | novo lembrete | `j` / `k` ou setas | move a seleção |
| `Enter` | confirma com a senha | `Home` / `End` | vai às pontas |
| `d` | apaga (pede `s`/`n`) | clique / rolagem | seleciona |
| `B` | liga ou desliga o daemon | `?` | ajuda |
| `U` | atualiza, quando há versão nova | `q` | sai |

## Comandos

| Comando | O que faz |
|---|---|
| `premind "texto" QUANDO [--nag 5m]` | cria um lembrete (atalho de `premind add`) |
| `premind ls` | lista os lembretes, com a senha de cada um |
| `premind ack SENHA` | confirma um lembrete que está tocando |
| `premind rm SENHA` | apaga um lembrete |
| `premind daemon [start\|stop\|status]` | controla o daemon; sem ação, roda em primeiro plano |
| `premind update` | atualiza para a última versão publicada |
| `premind install` / `uninstall` | põe ou tira o daemon do autostart |

## Notificações

| Sistema | Como chega |
|---|---|
| Linux | `notify-send` com urgência crítica, que na maioria dos desktops só some quando você fecha. Cada reaviso fecha o anterior e abre um novo, então o card aparece de novo em vez de só mudar o texto. O som sai do `canberra-gtk-play`, com `pw-play` e `paplay` como alternativas. |
| macOS | Central de Notificações, com o som Glass. |
| Windows | Toast no modo lembrete, que fica até você fechar. Ao confirmar, o toast some da central. |

## Atualização automática

O daemon procura versão nova no GitHub a cada 6 horas e avisa uma vez por versão. A atualização só acontece quando você pede, com `premind update` ou `U` na TUI. Nada é instalado sozinho.

Cada binário da release tem um `.sig` com a versão, o tamanho, o sha256 e uma assinatura ed25519. O premind só troca o próprio executável se a assinatura bater com a chave pública que vem dentro dele. Se o executável estiver numa pasta do sistema, ele pede a senha de administrador (pkexec, macOS ou UAC), e o ajudante com privilégio confere o sha256 de novo antes de trocar.

## Onde ficam os dados

| Sistema | Pasta |
|---|---|
| Linux | `$XDG_STATE_HOME/premind` (`~/.local/state/premind`) |
| macOS | `~/Library/Application Support/premind` |
| Windows | `%LOCALAPPDATA%\premind` |

Os lembretes ficam em `reminders.json` e o log do daemon em `premind.log`.

## Desenvolvimento

```bash
cargo run                       # TUI
cargo run -- "teste" in 10s     # CLI
cargo test
cargo clippy --all-targets --target x86_64-pc-windows-gnu
```

Builds de desenvolvimento não se atualizam sozinhas nem se registram no autostart, só sobem o daemon. Para testar sem mexer nos seus lembretes, aponte `XDG_STATE_HOME`, `XDG_RUNTIME_DIR` e `XDG_CONFIG_HOME` para uma pasta temporária.

Releases saem pelo GitHub Actions a cada PR mergeado com commits `feat` ou `fix` (Conventional Commits, versão pelo commitizen). Linux e Windows saem juntos; o macOS sai num workflow à parte para a fila de runners do Mac não segurar os outros. Para assinar localmente:

```bash
cargo run --example release -- keygen   # uma vez: gera a chave e o release-pubkey.txt
./scripts/build-dist.sh                 # compila dist/premind-linux e dist/premind-windows.exe
./scripts/sign-dist.sh                  # assina o que estiver em dist/
./scripts/package.sh deb rpm            # pacotes em dist/
```
