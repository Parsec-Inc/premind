use std::time::Duration;

use ratatui::style::Color;

/// Nome do programa, usado nos caminhos e nas notificações.
pub const APP_NAME: &str = "premind";
/// Arquivo com os lembretes dentro do diretório de estado.
pub const STORE_FILE: &str = "reminders.json";
/// Arquivo de trava que serializa as escritas no armazenamento.
pub const LOCK_FILE: &str = "reminders.lock";
/// Arquivo de log dentro do diretório de estado.
pub const LOG_FILE: &str = "premind.log";
/// Arquivo que o daemon mantém travado enquanto vive.
pub const DAEMON_LOCK_FILE: &str = "daemon.lock";
/// Arquivo com o pid do daemon no diretório de runtime.
pub const PID_FILE: &str = "daemon.pid";
/// Marcador de início do bloco de autostart.
#[cfg(target_os = "linux")]
pub const BLOCK_BEGIN: &str = ">>> premind >>>";
/// Marcador de fim do bloco de autostart.
#[cfg(target_os = "linux")]
pub const BLOCK_END: &str = "<<< premind <<<";

/// Título das notificações.
pub const NOTIFY_TITLE: &str = "⏰ Lembrete";
/// Som do tema freedesktop tocado a cada aviso.
#[cfg(target_os = "linux")]
pub const NOTIFY_SOUND: &str = "message-new-instant";
/// Pasta do tema de sons freedesktop, para os tocadores que leem arquivo.
#[cfg(target_os = "linux")]
pub const SOUND_DIR: &str = "/usr/share/sounds/freedesktop/stereo";
/// Som do macOS tocado a cada aviso.
#[cfg(target_os = "macos")]
pub const MAC_SOUND: &str = "Glass";
/// Rótulo do LaunchAgent do macOS.
#[cfg(target_os = "macos")]
pub const LAUNCH_AGENT: &str = "com.parsec-inc.premind";
/// Chave do registro do Windows com os programas do login.
#[cfg(windows)]
pub const WINDOWS_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// Id de aplicativo do PowerShell, usado para mostrar toasts sem instalador.
#[cfg(windows)]
pub const POWERSHELL_APP_ID: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
/// Release mais recente no GitHub.
pub const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/Parsec-Inc/premind/releases/latest";
/// Cabeçalho Accept da API do GitHub.
pub const GITHUB_ACCEPT: &str = "Accept: application/vnd.github+json";
/// User-Agent das consultas de atualização.
pub const UPDATE_USER_AGENT: &str = "premind-updater";
/// Tempo máximo de cada download da atualização.
pub const UPDATE_TIMEOUT: Duration = Duration::from_secs(120);
/// Maior binário aceito numa atualização.
pub const MAX_UPDATE_BYTES: u64 = 64 * 1024 * 1024;
/// Intervalo entre as buscas de versão nova pelo daemon.
pub const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Prefixo da pasta temporária e do argv0 da troca com privilégio.
pub const UPDATE_STAGING: &str = "premind-update";
/// Passos de shell que copiam a build para junto do executável, conferem o sha256 lá e trocam.
#[cfg(unix)]
pub const ELEVATED_SWAP: &str = r#"install -m 755 "$1" "$2.new" || exit 1
sum=$(sha256sum "$2.new" 2>/dev/null || shasum -a 256 "$2.new")
[ "${sum%% *}" = "$3" ] || { rm -f "$2.new"; exit 1; }
mv -f "$2.new" "$2""#;
/// Marcador de que o autostart automático já foi resolvido.
pub const AUTOSTART_FILE: &str = "autostart-handled";
/// Arquivo com a última versão nova já avisada pelo daemon.
pub const UPDATE_NOTIFIED_FILE: &str = "update-notified";
/// Intervalo padrão entre notificações de um lembrete vencido.
pub const DEFAULT_NAG: &str = "1m";
/// Intervalo entre as checagens do daemon.
pub const TICK: Duration = Duration::from_secs(5);
/// Tempo esperando o daemon subir ou sair.
pub const DAEMON_GRACE: Duration = Duration::from_secs(3);
/// Intervalo entre as checagens de que o daemon subiu ou saiu.
pub const DAEMON_POLL: Duration = Duration::from_millis(50);

/// Intervalo entre quadros com algo tocando.
pub const FRAME: Duration = Duration::from_millis(100);
/// Intervalo entre quadros com a tela parada.
pub const IDLE_FRAME: Duration = Duration::from_millis(250);
/// Intervalo entre releituras do armazenamento na TUI.
pub const REFRESH_EVERY: Duration = Duration::from_secs(1);
/// Tempo que a mensagem fica na barra de status.
pub const STATUS_FOR: Duration = Duration::from_secs(6);
/// Período do pulso dos lembretes tocando.
pub const PULSE_PERIOD: Duration = Duration::from_millis(1200);

/// Largura do modal de ajuda.
pub const HELP_WIDTH: u16 = 80;
/// Largura dos demais modais.
pub const MODAL_WIDTH: u16 = 72;
/// Largura dos rótulos dos campos.
pub const LABEL_WIDTH: usize = 16;
/// Largura da coluna de estado.
pub const STATE_WIDTH: u16 = 3;
/// Largura da coluna do próximo disparo.
pub const WHEN_WIDTH: u16 = 16;
/// Largura da coluna de repetição.
pub const REPEAT_WIDTH: u16 = 14;
/// Largura da coluna da senha.
pub const PHRASE_WIDTH: u16 = 22;

/// Cor de destaque.
pub const ACCENT: Color = Color::Cyan;
/// Cor de texto secundário.
pub const MUTED: Color = Color::DarkGray;
/// Cor de sucesso.
pub const OK: Color = Color::Green;
/// Cor de erro.
pub const BAD: Color = Color::Red;
/// Cor de aviso.
pub const WARN: Color = Color::Yellow;
/// Fundo da linha selecionada.
pub const SELECTED_BG: Color = Color::Rgb(40, 46, 60);
/// Ponto baixo do pulso de alerta.
pub const RED_LOW: (u8, u8, u8) = (120, 40, 40);
/// Ponto alto do pulso de alerta.
pub const RED_HIGH: (u8, u8, u8) = (255, 110, 110);

/// Palavras das senhas: comuns, sem acento e fáceis de digitar.
pub const WORDS: &[&str] = &[
    "abacate", "abelha", "agua", "alface", "amora", "anel", "areia", "arroz", "avestruz", "azeite",
    "balde", "banana", "barco", "batata", "bigode", "bola", "bolo", "bota", "cabra", "cadeira",
    "caju", "cama", "caneca", "caneta", "carro", "casa", "cavalo", "cebola", "cenoura", "cereja",
    "chave", "chuva", "cobra", "coco", "coelho", "copo", "corda", "coruja", "dado", "dente",
    "escada", "espelho", "faca", "farol", "fita", "flor", "foca", "fogo", "folha", "formiga",
    "garfo", "gato", "gelo", "girafa", "goiaba", "grilo", "janela", "jarra", "lago", "lapis",
    "leite", "leque", "limao", "lobo", "lua", "macaco", "manga", "mapa", "mesa", "milho",
    "mochila", "moeda", "morango", "mosca", "navio", "neve", "ninho", "nuvem", "ovo", "padaria",
    "panela", "pato", "peixe", "pena", "pera", "pipoca", "pirata", "polvo", "ponte", "porta",
    "prato", "queijo", "raposa", "rato", "relogio", "rio", "roda", "sapato", "sapo", "sino",
    "sol", "sopa", "tatu", "tigre", "tijolo", "tomate", "trem", "trigo", "tucano", "uva",
    "vaca", "vela", "vento", "violao", "xicara", "zebra",
];

/// Texto da ajuda.
pub const HELP: &[&str] = &[
    "Navegação",
    "  j/k ou setas      move a seleção · Home/End vai às pontas",
    "  clique            seleciona",
    "",
    "Lembretes",
    "  Enter             confirma o selecionado digitando a senha",
    "  a                 adiciona (texto, quando e intervalo de reaviso)",
    "  d                 apaga o selecionado depois de confirmar",
    "",
    "Quando",
    "  14:30 · 14h30     hoje, ou amanhã se já passou",
    "  amanha 9:00       amanhã nesse horário",
    "  24/12 10:00       nessa data",
    "  in 20m            daqui a 20 minutos (s, m, h, d)",
    "  each 3h           a cada 3h; com um horário, o primeiro é nele",
    "  each 1d 9:00      todo dia às 9:00",
    "",
    "Daemon",
    "  B                 inicia ou para o daemon que manda as notificações",
    "  U                 atualiza quando há versão nova no GitHub",
    "",
    "  q sai · ? fecha esta ajuda",
];
