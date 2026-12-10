mod constants;
mod daemon;
mod platform;
mod store;
mod tui;
mod update;
mod utils;
mod when;

use anyhow::{Result, bail};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use jiff::Timestamp;

use constants::DEFAULT_NAG;
use store::Reminder;

/// Lembretes pelo terminal que insistem até você confirmar com a senha.
#[derive(Parser)]
#[command(name = "premind", version, about, after_help = EXAMPLES)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

const EXAMPLES: &str = "Exemplos:
  premind \"fazer deploy da api do dash\" 14:30
  premind \"beber água\" each 1h --nag 5m
  premind \"standup\" each 1d 9:00
  premind \"reunião\" amanha 9:00
  premind \"pagar boleto\" 24/12 10:00
  premind \"tirar o bolo\" in 40m
  premind ack batata peixe";

#[derive(Subcommand)]
enum Command {
    /// Cria um lembrete (é o padrão: `premind "texto" 14:30`).
    Add {
        /// O que lembrar.
        text: String,
        /// Quando: 14:30, amanha 9:00, 24/12 10:00, in 20m, each 3h.
        #[arg(required = true)]
        when: Vec<String>,
        /// Intervalo entre as notificações até confirmar.
        #[arg(long, default_value = DEFAULT_NAG)]
        nag: String,
    },
    /// Lista os lembretes.
    #[command(alias = "list")]
    Ls,
    /// Confirma que viu o lembrete, pela senha.
    Ack {
        #[arg(required = true)]
        phrase: Vec<String>,
    },
    /// Apaga um lembrete, pela senha.
    Rm {
        #[arg(required = true)]
        phrase: Vec<String>,
    },
    /// Roda o daemon de notificações em primeiro plano, ou start/stop/status.
    Daemon { action: Option<DaemonAction> },
    /// Atualiza para a versão mais nova publicada no GitHub.
    Update,
    /// Inicia o daemon junto com a sessão gráfica.
    Install,
    /// Tira o daemon do autostart.
    Uninstall,
}

impl Command {
    /// Este comando sobe o daemon e o autostart sozinho?
    fn needs_daemon(&self) -> bool {
        match self {
            Command::Add { .. } | Command::Ls | Command::Ack { .. } | Command::Rm { .. } => true,
            Command::Daemon { .. } | Command::Install | Command::Uninstall | Command::Update => false,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum DaemonAction {
    Start,
    Stop,
    Status,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("erro: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    // Guarda o caminho do executável antes de qualquer atualização trocá-lo no disco.
    let _ = utils::current_exe();
    update::cleanup();
    let cli = Cli::parse_from(with_default_add(std::env::args().collect()));
    if cli.command.as_ref().is_none_or(Command::needs_daemon) {
        daemon::ensure();
    }
    match cli.command {
        None => tui::run(),
        Some(Command::Add { text, when, nag }) => {
            let plan = when::parse(&when, &jiff::Zoned::now())?;
            let reminder = store::add(&text, plan, when::duration(&nag)?)?;
            println!("✓ {} · {} ({}) · {}", reminder.text, reminder.countdown(Timestamp::now()), reminder.clock(), reminder.repeat_label());
            println!("  senha: {}", reminder.phrase);
            Ok(())
        }
        Some(Command::Ls) => {
            print_list(&store::load()?);
            Ok(())
        }
        Some(Command::Ack { phrase }) => {
            println!("{}", store::ack(&phrase.join(" "))?);
            Ok(())
        }
        Some(Command::Rm { phrase }) => {
            println!("{}", store::remove(&phrase.join(" "))?);
            Ok(())
        }
        Some(Command::Daemon { action: None }) => daemon::run(),
        Some(Command::Daemon { action: Some(DaemonAction::Start) }) => {
            daemon::start()?;
            println!("daemon ativo");
            Ok(())
        }
        Some(Command::Daemon { action: Some(DaemonAction::Stop) }) => {
            println!("{}", if daemon::stop()? { "daemon parado" } else { "o daemon não estava rodando" });
            Ok(())
        }
        Some(Command::Daemon { action: Some(DaemonAction::Status) }) => {
            println!("{}", daemon::running().map_or("daemon parado".into(), |pid| format!("daemon ativo (pid {pid})")));
            Ok(())
        }
        Some(Command::Update) => {
            if !update::enabled() {
                bail!("esta build não se atualiza sozinha (build de desenvolvimento)");
            }
            let Some(offer) = update::check()? else {
                println!("já está na versão mais nova ({})", update::current());
                return Ok(());
            };
            println!("baixando a {}...", offer.version());
            update::install(&offer)?;
            println!("✓ atualizado para {}", offer.version());
            Ok(())
        }
        Some(Command::Install) => {
            println!("autostart registrado em {}", daemon::install()?.display());
            daemon::start()
        }
        Some(Command::Uninstall) => {
            match daemon::uninstall()? {
                Some(file) => println!("autostart removido de {}", file.display()),
                None => println!("o autostart não estava registrado"),
            }
            Ok(())
        }
    }
}

/// `premind "texto" 14:30` vira `premind add "texto" 14:30`.
fn with_default_add(mut args: Vec<String>) -> Vec<String> {
    let mut cli = Cli::command();
    cli.build();
    if args.get(1).is_some_and(|first| !first.starts_with('-') && cli.find_subcommand(first).is_none()) {
        args.insert(1, "add".into());
    }
    args
}

fn print_list(reminders: &[Reminder]) {
    if reminders.is_empty() {
        println!("nenhum lembrete");
        return;
    }
    let now = Timestamp::now();
    println!("{:<22} {:<20} {:<12} {:<14} TEXTO", "SENHA", "QUANDO", "DATA", "REPETE");
    for r in reminders {
        let mark = if r.ringing(now) { "●" } else { " " };
        println!("{:<22} {mark}{:<19} {:<12} {:<14} {}", r.phrase, r.countdown(now), r.clock(), r.repeat_label(), r.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn defaults_to_add() {
        assert_eq!(with_default_add(args(&["premind", "deploy", "14:30"]))[1], "add");
        assert_eq!(with_default_add(args(&["premind", "ack", "a", "b"]))[1], "ack");
        assert_eq!(with_default_add(args(&["premind", "list"]))[1], "list");
        assert_eq!(with_default_add(args(&["premind", "help"]))[1], "help");
        assert_eq!(with_default_add(args(&["premind", "--help"]))[1], "--help");
        assert_eq!(with_default_add(args(&["premind"])).len(), 1);
    }
}
