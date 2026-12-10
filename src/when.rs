use anyhow::{Context, Result, bail};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, SpanRelativeTo, Timestamp, Zoned};

/// Primeiro disparo e repetição de um lembrete.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub due: Timestamp,
    pub every: Option<SignedDuration>,
}

/// Lê a expressão de quando o lembrete toca.
pub fn parse(tokens: &[String], now: &Zoned) -> Result<Plan> {
    let mut every = None;
    let mut due = None;
    let mut day: Option<Date> = None;
    let mut iter = tokens.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    while let Some(token) = iter.next() {
        match token.as_str() {
            "each" | "cada" => every = Some(duration(&iter.next().context("faltou o intervalo depois de each")?)?),
            "in" | "em" => due = Some(now.timestamp() + duration(&iter.next().context("faltou a duração depois de in")?)?),
            "hoje" | "today" => day = Some(now.date()),
            "amanha" | "amanhã" | "tomorrow" => day = Some(now.date().tomorrow()?),
            "as" | "às" | "at" => {}
            _ if token.contains('/') => day = Some(date(&token, now.date())?),
            _ => {
                let time = time(&token).with_context(|| format!("não entendi \"{token}\""))?;
                let base = day.unwrap_or(now.date());
                let mut at = base.to_datetime(time).to_zoned(now.time_zone().clone())?;
                if day.is_none() && at <= *now {
                    at = at.tomorrow()?;
                }
                due = Some(at.timestamp());
            }
        }
    }
    let due = match (due, day, every) {
        (Some(due), _, _) => due,
        (None, Some(_), _) => bail!("faltou o horário depois da data"),
        (None, None, Some(every)) => now.timestamp() + every,
        (None, None, None) => bail!("diga quando: 14:30, in 20m ou each 3h"),
    };
    Ok(Plan { due, every })
}

/// Próximo disparo; intervalos de dias inteiros mantêm o horário local mesmo no horário de verão.
pub fn advance(due: Timestamp, every: SignedDuration, tz: &TimeZone) -> Result<Timestamp> {
    let day = SignedDuration::from_hours(24).as_secs();
    if every.as_secs() % day != 0 {
        return Ok(due + every);
    }
    Ok(due.to_zoned(tz.clone()).checked_add(Span::new().days(every.as_secs() / day))?.timestamp())
}

/// Lê uma duração; dias contam como vinte e quatro horas.
pub fn duration(text: &str) -> Result<SignedDuration> {
    let invalid = || format!("duração inválida: \"{text}\" (exemplos: 20m, 1h30m, 2d)");
    let span: Span = text.parse().with_context(invalid)?;
    let duration = span.to_duration(SpanRelativeTo::days_are_24_hours()).with_context(invalid)?;
    if duration <= SignedDuration::ZERO {
        bail!(invalid());
    }
    Ok(duration)
}

/// Lê um horário do dia.
fn time(text: &str) -> Result<Time> {
    let (hour, minute) = text.split_once([':', 'h']).unwrap_or((text, ""));
    let hour: i8 = hour.parse()?;
    let minute: i8 = if minute.is_empty() { 0 } else { minute.parse()? };
    Ok(Time::new(hour, minute, 0, 0)?)
}

/// Lê uma data, com ou sem ano.
fn date(text: &str, today: Date) -> Result<Date> {
    let parts: Vec<&str> = text.split('/').collect();
    let bad = || format!("data inválida: \"{text}\" (use 24/12 ou 24/12/2027)");
    let (day, month): (i8, i8) = match parts.as_slice() {
        [d, m] | [d, m, _] => (d.parse().with_context(bad)?, m.parse().with_context(bad)?),
        _ => bail!(bad()),
    };
    if let [_, _, year] = parts.as_slice() {
        return Date::new(year.parse().with_context(bad)?, month, day).with_context(bad);
    }
    let this_year = Date::new(today.year(), month, day).with_context(bad)?;
    Ok(if this_year < today { Date::new(today.year() + 1, month, day)? } else { this_year })
}

/// Duração legível com as duas maiores unidades.
pub fn human(span: SignedDuration) -> String {
    let secs = span.as_secs().max(0);
    let parts: Vec<String> = [(secs / 86400, "d"), (secs % 86400 / 3600, "h"), (secs % 3600 / 60, "m"), (secs % 60, "s")]
        .into_iter()
        .skip_while(|(value, _)| *value == 0)
        .take(2)
        .filter(|(value, _)| *value > 0)
        .map(|(value, unit)| format!("{value}{unit}"))
        .collect();
    if parts.is_empty() { "0s".into() } else { parts.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Zoned {
        "2026-12-10T10:00:00-03:00[America/Sao_Paulo]".parse().unwrap()
    }

    fn plan(text: &str) -> Result<Plan> {
        let tokens: Vec<String> = text.split_whitespace().map(String::from).collect();
        parse(&tokens, &now())
    }

    fn at(text: &str) -> Timestamp {
        format!("{text}-03:00[America/Sao_Paulo]").parse::<Zoned>().unwrap().timestamp()
    }

    #[test]
    fn daily_repeat_keeps_local_time_across_dst() {
        let tz = TimeZone::get("America/New_York").unwrap();
        let due: Timestamp = "2027-03-13T09:00:00-05:00".parse().unwrap();
        let next = advance(due, SignedDuration::from_hours(24), &tz).unwrap();
        assert_eq!(next, "2027-03-14T09:00:00-04:00".parse::<Timestamp>().unwrap());
        assert_eq!(advance(due, SignedDuration::from_hours(3), &tz).unwrap(), due + SignedDuration::from_hours(3));
    }

    #[test]
    fn parses_durations() {
        assert_eq!(duration("1h30m").unwrap(), SignedDuration::from_mins(90));
        assert_eq!(duration("2d").unwrap(), SignedDuration::from_hours(48));
        assert!(duration("3x").is_err());
        assert!(duration("30").is_err());
        assert!(duration("").is_err());
        assert!(duration("0m").is_err());
    }

    #[test]
    fn time_rolls_to_tomorrow_when_past() {
        assert_eq!(plan("14:30").unwrap().due, at("2026-12-10T14:30:00"));
        assert_eq!(plan("9h").unwrap().due, at("2026-12-11T09:00:00"));
        assert_eq!(plan("amanha 8h15").unwrap().due, at("2026-12-11T08:15:00"));
    }

    #[test]
    fn parses_dates() {
        assert_eq!(plan("24/12 10:00").unwrap().due, at("2026-12-24T10:00:00"));
        assert_eq!(plan("01/01 9:00").unwrap().due, at("2027-01-01T09:00:00"));
        assert!(plan("24/12").is_err());
        assert!(plan("31/02 9:00").is_err());
    }

    #[test]
    fn parses_repeats() {
        let each = plan("each 3h").unwrap();
        assert_eq!(each, Plan { due: at("2026-12-10T13:00:00"), every: Some(SignedDuration::from_hours(3)) });
        assert_eq!(plan("each 1d 9:00").unwrap().due, at("2026-12-11T09:00:00"));
        assert_eq!(plan("in 20m").unwrap(), Plan { due: at("2026-12-10T10:20:00"), every: None });
        assert!(plan("").is_err());
        assert!(plan("depois").is_err());
    }

    #[test]
    fn formats_spans() {
        assert_eq!(human(SignedDuration::from_mins(90)), "1h 30m");
        assert_eq!(human(SignedDuration::from_secs(42)), "42s");
        assert_eq!(human(SignedDuration::from_secs(299)), "4m 59s");
        assert_eq!(human(SignedDuration::from_secs(3 * 3600 + 5)), "3h");
    }
}
