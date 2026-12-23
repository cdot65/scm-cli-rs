//! What a question about telemetry has beside the workspace: the window, the filters, and the message about an
//! exceeded quota. All commands of `scm airs gateway telemetry` share it, and the audit logs its window.

use clap::{Arg, ArgAction, ArgMatches, value_parser};
use scm_sdk::airs::gateway::AIGatewayWindowOptions;
use scm_sdk::airs::gateway::models::AIGatewayChartFilters;
use scm_sdk::validation::{Mode, NativeDate};
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime, UtcOffset};

use super::super::id_of_filter;
use crate::error::Error;
use crate::flags;
use crate::output::Output;

/// The largest whole number that the service can take, because it reads numbers as JavaScript does.
const LARGEST: u64 = 9_007_199_254_740_991;

/// How far back the metrics go. The service cuts a longer window without a word, and answers with zero for one that
/// ended before, so neither would look wrong. Seen with a real tenant; no document says it.
const OLDEST: Duration = Duration::days(365);

pub(super) const ABOUT_WINDOW: &str = "Without `--start`, `--days` counts back from `--end`, or from now. The service has only the last \
     365 days, so a window that starts before that is refused. No data is null in JSON and `-` elsewhere, never 0.";

/// The same for what is no metric.
pub(super) const ABOUT_WINDOW_OF_A_LIST: &str = "Without `--start`, `--days` counts back from `--end`, or from now. The metrics have only the last 365 days, \
     and nobody knows whether that is so here. So a window that starts before that is refused.";

pub(super) fn window_flags() -> [Arg; 3] {
    [
        flags::any_days("7").conflicts_with("start"),
        flags::start(),
        flags::end(),
    ]
}

/// The two times that a command asks about. Make it once for each command: without `--end` it ends now, and a
/// second request would otherwise be about other times.
pub(super) struct Window {
    start: NativeDate,
    end: NativeDate,
}

impl Window {
    /// Fails if what was typed makes no window. Call it before anything is sent.
    pub(super) fn typed(matches: &ArgMatches) -> Result<Self, Error> {
        let time = |flag| matches.get_one(flag).copied();
        // Clap always has a number of days, except for the audit logs, which need both times.
        let days = matches.try_get_one::<u32>("days").ok().flatten();
        let days = days.copied().unwrap_or_default();
        let now = OffsetDateTime::now_utc();
        let [start, end] = between(days, time("start"), time("end"), now)?;
        let date = |time: OffsetDateTime| {
            let millis = time.unix_timestamp_nanos().div_euclid(1_000_000);
            let millis = i64::try_from(millis).map_err(|_| out_of_range())?;
            NativeDate::from_epoch_millis(millis).map_err(|_| out_of_range())
        };
        Ok(Self {
            start: date(start)?,
            end: date(end)?,
        })
    }

    /// What was typed for records or groups. Nobody has looked whether the service cuts their window as it does
    /// that of the metrics, so one that starts as early is refused too. Call it before anything is sent.
    pub(super) fn typed_for_a_list(matches: &ArgMatches) -> Result<Self, Error> {
        let window = Self::typed(matches)?;
        window.refuse_cut().map_err(|_| {
            Error::Usage(
                "the metrics have only the last 365 days, and nobody knows whether the service would leave out \
                 what is older here too; use a window that starts later"
                    .into(),
            )
        })?;
        Ok(window)
    }

    /// Fails if the window starts before what the metrics have.
    pub(super) fn refuse_cut(&self) -> Result<(), Error> {
        // A minute more, because the window was made a moment ago.
        let oldest = OffsetDateTime::now_utc() - OLDEST - Duration::MINUTE;
        let start = i128::from(self.start.epoch_millis()) * 1_000_000;
        if start < oldest.unix_timestamp_nanos() {
            return Err(Error::Usage(
                "the service has only the last 365 days, and would leave out what is older without saying so; \
                 use a window that starts later"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Whether `time` is in the window, as exactly as the service was told.
    pub(super) fn has(&self, time: OffsetDateTime) -> bool {
        let millis = time.unix_timestamp_nanos().div_euclid(1_000_000);
        (self.start.epoch_millis().into()..=self.end.epoch_millis().into()).contains(&millis)
    }

    /// Both times as the SDK writes them for a call that takes dates: in UTC, with milliseconds.
    pub(super) fn in_milliseconds(&self) -> Result<[String; 2], Error> {
        let text = |date: NativeDate| {
            let nanos = i128::from(date.epoch_millis()) * 1_000_000;
            let time = OffsetDateTime::from_unix_timestamp_nanos(nanos);
            let time = time.map_err(|_| out_of_range())?;
            Ok::<_, Error>(format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
                time.year(),
                u8::from(time.month()),
                time.day(),
                time.hour(),
                time.minute(),
                time.second(),
                time.millisecond()
            ))
        };
        Ok([text(self.start)?, text(self.end)?])
    }

    /// The same window for the workspace with this slug, in UTC.
    pub(super) fn of(&self, slug: &str) -> AIGatewayWindowOptions {
        let mut window = AIGatewayWindowOptions::new(slug);
        (window.start, window.end) = (Some(self.start), Some(self.end));
        window
    }
}

fn between(
    days: u32,
    start: Option<OffsetDateTime>,
    end: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Result<[OffsetDateTime; 2], Error> {
    // The years that the SDK sends.
    let in_utc = |time: OffsetDateTime| {
        let time = time.checked_to_offset(UtcOffset::UTC);
        time.filter(|time| time.year() >= 0)
            .ok_or_else(out_of_range)
    };
    let until = in_utc(end.unwrap_or(now))?;
    let since = match start {
        Some(start) => in_utc(start)?,
        None => {
            let since = until.checked_sub(Duration::days(days.into()));
            in_utc(since.ok_or_else(out_of_range)?)?
        }
    };
    if since > until {
        let why = match end {
            Some(_) => "`--start` is later than `--end`",
            None => "`--start` is in the future",
        };
        return Err(Error::Usage(why.into()));
    }
    Ok([since, until])
}

fn out_of_range() -> Error {
    Error::Usage("the window has to be in the years 0 to 9999, in UTC".into())
}

/// Only for the calls that take filters. Any other ignores them, and its numbers would look filtered.
pub(super) fn filter_flags() -> [Arg; 9] {
    let flag =
        |name: &'static str, value: &'static str| Arg::new(name).long(name).value_name(value);
    let tokens = |name| flag(name, "N").value_parser(value_parser!(u64).range(..=LARGEST));
    let cost = |name| flag(name, "CENTS").value_parser(cents);
    [
        flag("trace-id", "ID")
            .value_parser(not_blank)
            .help("Count only the requests with this trace ID"),
        flag("metadata", "KEY=VALUE")
            .value_parser(pair)
            .action(ArgAction::Append)
            .help("Count only requests with this metadata; repeat the flag for another key"),
        flag("status-code", "CODE")
            .value_parser(value_parser!(u32))
            .action(ArgAction::Append)
            .help("Count only requests with this HTTP status; repeat the flag for more"),
        flag("api-key-id", "ID")
            .value_parser(id_of_filter)
            .action(ArgAction::Append)
            .help(
                "Count only requests with the API key that has this ID, never the key itself; repeat \
                 the flag for more",
            ),
        flag("model", "PROVIDER__MODEL")
            .value_parser(model)
            .action(ArgAction::Append)
            .help(
                "Count only requests to this model, with its provider and two underscores before it; \
                 repeat the flag for more",
            ),
        tokens("min-tokens").help("Count only requests with at least this many tokens"),
        tokens("max-tokens").help("Count only requests with at most this many tokens"),
        cost("min-cost").help("Count only requests that cost at least this many cents, such as 0.25"),
        cost("max-cost").help("Count only requests that cost at most this many cents, such as 0.25"),
    ]
}

/// What was typed after [`filter_flags`]. Fails before anything is sent if it makes no sense together.
pub(super) fn filters(matches: &ArgMatches) -> Result<AIGatewayChartFilters, Error> {
    let mut filters = Map::new();
    if let Some(trace) = matches.get_one::<String>("trace-id") {
        filters.insert("traceId".into(), trace.as_str().into());
    }
    let mut metadata = Map::new();
    for (key, value) in many::<(String, String)>(matches, "metadata") {
        if metadata.insert(key, value.into()).is_some() {
            let why = "`--metadata` has the same key more than once";
            return Err(Error::Usage(why.into()));
        }
    }
    if !metadata.is_empty() {
        filters.insert("metadata".into(), metadata.into());
    }
    let lists: [(&str, Vec<Value>); 3] = [
        ("statusCodes", values(many::<u32>(matches, "status-code"))),
        ("apiKeyIds", values(many::<String>(matches, "api-key-id"))),
        ("aiOrgModels", values(many::<String>(matches, "model"))),
    ];
    for (field, list) in lists.into_iter().filter(|(_, list)| !list.is_empty()) {
        filters.insert(field.into(), list.into());
    }
    let tokens = ["min-tokens", "max-tokens"].map(|flag| matches.get_one::<u64>(flag).copied());
    let costs = ["min-cost", "max-cost"].map(|flag| matches.get_one::<f64>(flag).copied());
    for (kind, is_reversed) in [
        (
            "tokens",
            matches!(tokens, [Some(min), Some(max)] if min > max),
        ),
        ("cost", matches!(costs, [Some(min), Some(max)] if min > max)),
    ] {
        if is_reversed {
            return Err(Error::Usage(format!(
                "`--min-{kind}` is higher than `--max-{kind}`"
            )));
        }
    }
    let [min_tokens, max_tokens] = tokens.map(|tokens| tokens.map(Value::from));
    let [min_cost, max_cost] = costs.map(|cost| cost.map(Value::from));
    for (field, value) in [
        ("totalUnitsMin", min_tokens),
        ("totalUnitsMax", max_tokens),
        ("costMin", min_cost),
        ("costMax", max_cost),
    ] {
        filters.extend(value.map(|value| (field.to_owned(), value)));
    }
    // Only the names of some metadata are left, such as `__proto__`.
    AIGatewayChartFilters::parse(filters.into(), Mode::Request)
        .map_err(|_| Error::Usage("the service does not take this key for `--metadata`".into()))
}

fn many<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, flag: &str) -> Vec<T> {
    let typed = matches.get_many(flag);
    typed.into_iter().flatten().cloned().collect()
}

fn values<T: Into<Value>>(typed: Vec<T>) -> Vec<Value> {
    typed.into_iter().map(Into::into).collect()
}

fn not_blank(text: &str) -> Result<String, &'static str> {
    let is_blank = text.trim().is_empty();
    (!is_blank).then(|| text.to_owned()).ok_or("blank")
}

/// The first `=` ends the key, so a value can have more of them.
fn pair(text: &str) -> Result<(String, String), &'static str> {
    let pair = text.split_once('=');
    let pair = pair.filter(|(key, value)| !key.trim().is_empty() && !value.is_empty());
    let (key, value) = pair.ok_or("not a key and a value")?;
    Ok((key.to_owned(), value.to_owned()))
}

/// The service takes several, with commas between them, so a comma in one would make two.
fn model(text: &str) -> Result<String, &'static str> {
    let is_pair = text
        .split_once("__")
        .is_some_and(|(provider, model)| !provider.is_empty() && !model.is_empty());
    let is_one = !text.contains(|c: char| c == ',' || c.is_whitespace());
    (is_pair && is_one)
        .then(|| text.to_owned())
        .ok_or("not a provider and a model")
}

fn cents(text: &str) -> Result<f64, &'static str> {
    let cents = text.parse::<f64>().ok();
    cents
        .filter(|cents| cents.is_finite() && *cents >= 0.0)
        .ok_or("not an amount")
}

pub(super) const TOO_LOW: &str = "these numbers may be too low";

/// Says what an exceeded quota means for an answer, if the service says that one was exceeded.
pub(super) fn note_quota(output: &Output, is_exceeded: bool, so: &str) {
    if is_exceeded {
        output.status(&format!(
            "the service says that a quota was exceeded, so {so}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use time::format_description::well_known::Rfc3339;

    use super::*;

    fn at(text: &str) -> OffsetDateTime {
        OffsetDateTime::parse(text, &Rfc3339).unwrap()
    }

    #[test]
    fn without_an_end_the_window_ends_now() {
        let now = at("2026-05-09T07:08:09.25Z");
        let start = at("2026-05-08T12:00:00+02:00");
        for (days, start, expected) in [
            (7, None, at("2026-05-02T07:08:09.25Z")),
            (1, None, at("2026-05-08T07:08:09.25Z")),
            (7, Some(start), start),
            (7, Some(now), now),
        ] {
            let window = between(days, start, None, now).unwrap();
            assert_eq!(window, [expected, now]);
            assert!(window.iter().all(|time| time.offset().is_utc()));
        }
    }

    #[test]
    fn with_an_end_it_does_not_matter_when_now_is() {
        let end = at("2030-01-31T00:00:00-01:00");
        let window = between(30, None, Some(end), at("2026-05-09T07:08:09Z")).unwrap();
        assert_eq!(window, [at("2030-01-01T01:00:00Z"), end]);
    }
}
