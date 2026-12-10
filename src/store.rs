use std::fs::OpenOptions;
use std::hash::{BuildHasher, RandomState};

use anyhow::{Context, Result, bail};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::constants::{LOCK_FILE, STORE_FILE, WORDS};
use crate::platform::{close_notification, state_dir};
use crate::utils::{read_if_exists, write_atomic};
use crate::when::{self, Plan, human};

/// Um lembrete; a senha é a chave dele.
#[derive(Clone, Serialize, Deserialize)]
pub struct Reminder {
    pub text: String,
    pub phrase: String,
    pub due: Timestamp,
    pub every: Option<SignedDuration>,
    pub nag: SignedDuration,
    #[serde(default)]
    pub last_nag: Option<Timestamp>,
    #[serde(default)]
    pub notification: Option<u32>,
}

impl Reminder {
    /// Já venceu e ainda não foi confirmado?
    pub fn ringing(&self, now: Timestamp) -> bool {
        self.due <= now
    }

    /// Quanto falta para tocar, ou há quanto tempo toca.
    pub fn countdown(&self, now: Timestamp) -> String {
        if self.ringing(now) {
            format!("tocando há {}", human(now.duration_since(self.due)))
        } else {
            format!("em {}", human(self.due.duration_since(now)))
        }
    }

    /// Data e hora do próximo disparo no fuso local.
    pub fn clock(&self) -> String {
        self.due.to_zoned(jiff::tz::TimeZone::system()).strftime("%d/%m %H:%M").to_string()
    }

    /// Descrição da repetição.
    pub fn repeat_label(&self) -> String {
        self.every.map_or("uma vez".into(), |every| format!("a cada {}", human(every)))
    }

    /// Está na hora de mandar mais uma notificação?
    pub fn needs_nag(&self, now: Timestamp) -> bool {
        self.ringing(now) && self.last_nag.is_none_or(|last| now.duration_since(last) >= self.nag)
    }
}

/// Lê todos os lembretes; arquivo ausente é lista vazia.
pub fn load() -> Result<Vec<Reminder>> {
    let path = state_dir()?.join(STORE_FILE);
    match read_if_exists(&path)? {
        Some(raw) => serde_json::from_str(&raw).with_context(|| format!("{} está corrompido", path.display())),
        None => Ok(Vec::new()),
    }
}

/// Lê, altera e grava sob trava exclusiva.
pub fn update<T>(change: impl FnOnce(&mut Vec<Reminder>) -> Result<T>) -> Result<T> {
    let dir = state_dir()?;
    std::fs::create_dir_all(&dir)?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(LOCK_FILE))?;
    // A trava cai sozinha quando `lock` é fechado.
    lock.lock().with_context(|| format!("falha ao travar {}", dir.join(LOCK_FILE).display()))?;
    let mut reminders = load()?;
    let result = change(&mut reminders)?;
    write_atomic(&dir.join(STORE_FILE), &serde_json::to_vec_pretty(&reminders)?)?;
    Ok(result)
}

/// Cria um lembrete com senha nova.
pub fn add(text: &str, plan: Plan, nag: SignedDuration) -> Result<Reminder> {
    let text = text.trim();
    if text.is_empty() {
        bail!("o texto do lembrete está vazio");
    }
    update(|reminders| {
        let phrase = new_phrase(reminders);
        let reminder = Reminder { text: text.into(), phrase, due: plan.due, every: plan.every, nag, last_nag: None, notification: None };
        reminders.push(reminder.clone());
        Ok(reminder)
    })
}

/// Confirma pela senha: o recorrente vai para o próximo ciclo, o único sai da lista.
pub fn ack(phrase: &str) -> Result<String> {
    let now = Timestamp::now();
    let (reminder, done) = update(|reminders| {
        let index = find(reminders, phrase)?;
        let reminder = &mut reminders[index];
        if !reminder.ringing(now) {
            bail!("\"{}\" ainda não tocou; para apagar use rm", reminder.text);
        }
        let Some(every) = reminder.every else {
            return Ok((reminders.remove(index), true));
        };
        let tz = TimeZone::system();
        while reminder.due <= now {
            reminder.due = when::advance(reminder.due, every, &tz)?;
        }
        reminder.last_nag = None;
        Ok((reminder.clone(), false))
    })?;
    close_notification(reminder.notification);
    Ok(if done {
        format!("✓ \"{}\" confirmado e encerrado", reminder.text)
    } else {
        format!("✓ \"{}\" confirmado; próximo {} ({})", reminder.text, reminder.countdown(now), reminder.clock())
    })
}

/// Apaga pela senha.
pub fn remove(phrase: &str) -> Result<String> {
    let reminder = update(|reminders| {
        let index = find(reminders, phrase)?;
        Ok(reminders.remove(index))
    })?;
    close_notification(reminder.notification);
    Ok(format!("✓ \"{}\" apagado", reminder.text))
}

fn find(reminders: &[Reminder], phrase: &str) -> Result<usize> {
    let wanted = normalize(phrase);
    reminders.iter().position(|r| r.phrase == wanted).with_context(|| format!("nenhum lembrete com a senha \"{wanted}\""))
}

/// Minúsculas e um espaço entre as palavras.
fn normalize(phrase: &str) -> String {
    phrase.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Duas palavras aleatórias que nenhum lembrete ativo usa.
fn new_phrase(reminders: &[Reminder]) -> String {
    let random = RandomState::new();
    let pick = |n: u64, salt: u64| WORDS[(random.hash_one((n, salt)) % WORDS.len() as u64) as usize];
    (0u64..)
        .map(|n| (pick(n, 0), pick(n, 1)))
        .filter(|(first, second)| first != second)
        .map(|(first, second)| format!("{first} {second}"))
        .find(|phrase| reminders.iter().all(|r| &r.phrase != phrase))
        .expect("o espaço de senhas não acaba")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reminder(phrase: &str) -> Reminder {
        Reminder {
            text: "x".into(),
            phrase: phrase.into(),
            due: Timestamp::UNIX_EPOCH,
            every: None,
            nag: SignedDuration::from_mins(1),
            last_nag: None,
            notification: None,
        }
    }

    #[test]
    fn phrases_are_two_distinct_unused_words() {
        let existing = vec![reminder("batata peixe")];
        for _ in 0..200 {
            let phrase = new_phrase(&existing);
            let words: Vec<&str> = phrase.split(' ').collect();
            assert_eq!(words.len(), 2);
            assert_ne!(words[0], words[1]);
            assert_ne!(phrase, "batata peixe");
        }
    }

    #[test]
    fn finds_by_normalized_phrase() {
        let list = vec![reminder("batata peixe")];
        assert_eq!(find(&list, "  Batata   PEIXE ").unwrap(), 0);
        assert!(find(&list, "batata").is_err());
    }

    #[test]
    fn nags_once_per_interval() {
        let mut r = reminder("a b");
        let now = Timestamp::UNIX_EPOCH + SignedDuration::from_secs(10);
        assert!(r.needs_nag(now));
        r.last_nag = Some(now);
        assert!(!r.needs_nag(now + SignedDuration::from_secs(59)));
        assert!(r.needs_nag(now + SignedDuration::from_secs(60)));
    }
}
