//! `scm airs gateway telemetry groups list --by <dimension>`: the requests of a window, counted together for each
//! model, user or whatever else tells them apart.
//!
//! The service sends all groups in one answer. If it has more than it sent, nothing can ask for them.

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::airs::gateway::{
    AIGatewayChartOptions, AIGatewayGroupColumn, AIGatewayGroupDimension, AIGatewayGroupOptions,
    AIGatewayTelemetryClient,
};
use scm_sdk::{Error as SdkError, ErrorKind};
use serde::Serialize;
use serde_json::Value;

use super::telemetry::{ask, failed, hide, hide_unknown, hide_unless_id, refused};
use super::telemetry_logs::{UNKNOWN_IS_HIDDEN, USER_IS_HIDDEN, show_user};
use super::telemetry_query::{
    ABOUT_WINDOW_OF_A_LIST, TOO_LOW, Window, filter_flags, filters, note_quota, window_flags,
};
use crate::airs::whole;
use crate::cli::Globals;
use crate::connection::without_response_defaults;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::redact::PRIVATE;
use crate::resource::{Area, hide_suspects};
use crate::shortcut::Program;

const NOTE: &str = "Costs are in cents, not in dollars, and latencies in milliseconds. The vendor does not document the \
     unit of the success rate. The service sends all groups in one answer, so there is no `--limit`. If it has more \
     than it sent, a message says so, which `--quiet` leaves out. No command can show the others, but a shorter \
     window or a filter may help. Who sent the requests may be private, so `--by user` hides it without `--show-user`.";

/// What the requests are grouped by.
struct Dimension {
    name: &'static str,
    heading: &'static str,
    /// The fields that may name a group, the first one that a row has. Only that of the user is documented.
    fields: &'static [&'static str],
    call: Call,
}

#[derive(Clone, Copy, PartialEq)]
enum Call {
    By(AIGatewayGroupDimension),
    StatusCode,
    User,
}

static DIMENSIONS: [Dimension; 6] = [
    Dimension {
        name: "ai-service",
        heading: "AI service",
        fields: &["ai_service", "ai_org", "ai_organisation"],
        call: Call::By(AIGatewayGroupDimension::AiService),
    },
    Dimension {
        name: "model",
        heading: "Model",
        fields: &["model", "ai_model"],
        call: Call::By(AIGatewayGroupDimension::Model),
    },
    Dimension {
        name: "api-key",
        heading: "API key ID",
        fields: &["api_key", "api_key_id"],
        call: Call::By(AIGatewayGroupDimension::ApiKey),
    },
    Dimension {
        name: "provider",
        heading: "Provider",
        fields: &["provider"],
        call: Call::By(AIGatewayGroupDimension::Provider),
    },
    Dimension {
        name: "status-code",
        heading: "Status code",
        fields: &["status_code", "response_status_code"],
        call: Call::StatusCode,
    },
    Dimension {
        name: "user",
        heading: "User",
        fields: &["_user"],
        call: Call::User,
    },
];

/// The columns that can be asked for: the name, the column of the SDK, and where it is in a row.
static COLUMNS: [(&str, AIGatewayGroupColumn, Column); 6] = [
    (
        "cost",
        AIGatewayGroupColumn::Cost,
        Column::new("Cost (cents)", "/cost"),
    ),
    (
        "avg-latency",
        AIGatewayGroupColumn::AvgLatency,
        Column::new("Average latency (ms)", "/avg_latency"),
    ),
    (
        "avg-tokens",
        AIGatewayGroupColumn::AvgTokens,
        Column::new("Average tokens", "/avg_tokens"),
    ),
    (
        "total-tokens",
        AIGatewayGroupColumn::TotalTokens,
        Column::new("Total tokens", "/total_tokens"),
    ),
    (
        "success-rate",
        AIGatewayGroupColumn::SuccessRate,
        Column::new("Success rate", "/success_rate"),
    ),
    (
        "last-seen",
        AIGatewayGroupColumn::LastSeen,
        Column::new("Last seen", "/last_seen"),
    ),
];

/// The fields of a row beside its name.
const KNOWN: &[&str] = &[
    "requests",
    "count",
    "cost",
    "avg_latency",
    "avg_tokens",
    "total_tokens",
    "success_rate",
    "last_seen",
    "object",
];

pub(super) fn area() -> Area {
    let list = Command::new("list")
        .visible_alias("ls")
        .about("List the requests in groups, such as those to each model")
        .arg(flags::workspace().required(true))
        .args([
            Arg::new("by")
                .long("by")
                .value_name("DIMENSION")
                .value_parser(DIMENSIONS.each_ref().map(|known| known.name))
                .required(true)
                .help("What to group the requests by"),
            Arg::new("column")
                .long("column")
                .value_name("COLUMN")
                .value_parser(COLUMNS.each_ref().map(|(name, ..)| *name))
                .action(ArgAction::Append)
                .help(
                    "Ask the service for this column; repeat the flag for more. Without it, the service \
                     chooses. Not for `--by user`",
                ),
            show_user(),
        ])
        .args(window_flags())
        .args(filter_flags())
        .after_help(format!("{ABOUT_WINDOW_OF_A_LIST} {NOTE}"));
    Area::new("groups", "Requests in groups, such as those to each model")
        .hand_written(list, self::list)
}

fn list(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    // Clap takes only these names.
    let by = matches.get_one::<String>("by").map(String::as_str);
    let dimension = DIMENSIONS.iter().find(|known| Some(known.name) == by);
    let dimension = dimension.ok_or_else(|| Error::Usage("`--by` is required".into()))?;
    let mut columns: Vec<&(&str, _, _)> = Vec::new();
    for typed in matches.get_many::<String>("column").unwrap_or_default() {
        let is_new = columns.iter().all(|(name, ..)| name != typed);
        columns.extend(COLUMNS.iter().find(|(name, ..)| is_new && name == typed));
    }
    let shows_user = matches.get_flag("show-user");
    if dimension.call == Call::User && !columns.is_empty() {
        return Err(Error::Usage(
            "`--column` cannot be used with `--by user`, whose rows always have the requests and the cost"
                .into(),
        ));
    }
    if dimension.call != Call::User && shows_user {
        return Err(Error::Usage("`--show-user` needs `--by user`".into()));
    }
    let window = Window::typed_for_a_list(matches)?;
    let filters = filters(matches)?;

    let sdk_columns = columns.iter().map(|(_, column, _)| *column).collect();
    let mut answer = ask(program, matches, async |client, workspace| {
        let mut chart = AIGatewayChartOptions::new(window.of(workspace))?;
        chart.filters = filters;
        groups(&client, dimension.call, chart, sdk_columns).await
    })?;
    let mut hidden = Hidden::default();
    for row in &mut answer.rows {
        hidden.look_at(row, dimension, shows_user);
    }
    let shown: Vec<Column> = columns
        .into_iter()
        .map(|(.., column)| column.clone())
        .collect();
    let output = Output::new(&Globals::from_matches(matches));
    output.list(&headings(dimension, &answer.rows, shown), &answer.rows)?;
    let sent = answer.rows.len();
    if answer.total > sent as u64 {
        output.status(&format!(
            "the service says that there are {} groups, but sent {sent}, and no command can show the others",
            answer.total,
        ));
    }
    note_quota(&output, answer.is_quota_exceeded, TOO_LOW);
    hidden.explain(&output, dimension.call);
    Ok(())
}

struct Answer {
    rows: Vec<Value>,
    total: u64,
    is_quota_exceeded: bool,
}

/// All groups that the service sends. Fails if there are more than it says that there are.
async fn groups(
    client: &AIGatewayTelemetryClient,
    call: Call,
    chart: AIGatewayChartOptions,
    columns: Vec<AIGatewayGroupColumn>,
) -> Result<Answer, Error> {
    let options = without_response_defaults()?;
    let options = Some(&options);
    let mut group = AIGatewayGroupOptions::new(chart);
    group.columns = Some(columns);
    let (is_success, rows, total, is_quota_exceeded) = if call == Call::User {
        let answer = client.by_user(&group.chart, options).await;
        let answer = answer.map_err(refused)?;
        let data = answer.data;
        let rows = to_json(&data.records)?;
        (answer.success, rows, data.total, data.is_quota_exceeded)
    } else {
        let answer = match call {
            Call::By(by) => client.group_by(by, &group, options).await,
            _ => client.by_status_code(&group, options).await,
        };
        let answer = answer.map_err(refused)?;
        // Only the answer for users has to have it.
        let success = answer.extensions.get("success");
        let is_success = success.is_none_or(|success| *success.as_value() == true);
        let rows = to_json(&answer.data)?;
        (is_success, rows, answer.total, answer.is_quota_exceeded)
    };
    if !is_success {
        return Err(failed());
    }
    let answer = Answer {
        rows,
        total: whole(total)?,
        is_quota_exceeded,
    };
    if answer.rows.len() as u64 > answer.total {
        return Err(Error::Operational(
            "the service sent more groups than it announced, so nothing is shown".into(),
        ));
    }
    Ok(answer)
}

fn to_json(rows: &[impl Serialize]) -> Result<Vec<Value>, SdkError> {
    let rows = rows.iter().map(serde_json::to_value);
    rows.collect::<Result<_, _>>()
        .map_err(|_| SdkError::new(ErrorKind::Decode))
}

/// The name of a group, its requests, and the columns that were asked for, or else those that the service sent.
fn headings(dimension: &Dimension, rows: &[Value], asked_for: Vec<Column>) -> Vec<Column> {
    let is_sent = |column: &Column| rows.iter().any(|row| column.value(row).is_some());
    let mut names = dimension
        .fields
        .iter()
        .map(|field| Column::owned(dimension.heading.into(), format!("/{field}"), None));
    let name = names.find(&is_sent);
    let nothing = || {
        Column::owned(
            dimension.heading.into(),
            format!("/{}", dimension.fields[0]),
            None,
        )
    };
    let mut columns = vec![name.unwrap_or_else(nothing)];
    columns.push(Column::owned(
        "Requests".into(),
        "/requests".into(),
        Some("/count"),
    ));
    if asked_for.is_empty() {
        let all = COLUMNS.iter().map(|(.., column)| column.clone());
        columns.extend(all.filter(is_sent));
    } else {
        columns.extend(asked_for);
    }
    columns
}

/// What was hidden in any row, or is not there.
#[derive(Default)]
struct Hidden {
    name: bool,
    unknown: bool,
    /// A user or a key where no group should have one.
    stray: bool,
    has_no_name: bool,
}

impl Hidden {
    fn look_at(&mut self, row: &mut Value, dimension: &Dimension, shows_user: bool) {
        let is_name = |field: &str| dimension.fields.contains(&field);
        let fields = row.as_object().into_iter().flatten();
        let mut names = fields.filter(|(field, value)| is_name(field) && !value.is_null());
        self.has_no_name |= names.next().is_none();
        let hide_name = match dimension.call {
            Call::User if shows_user => |_: &mut Value| false,
            Call::User => |name: &mut Value| hide(name, PRIVATE),
            Call::By(AIGatewayGroupDimension::ApiKey) => hide_unless_id,
            // A model or a status is nothing private, so what scm does not know is shown as for a metric. But
            // these fields are known from other answers.
            _ => {
                *row = hide_suspects(row);
                if let Some(user) = row.get_mut("_user") {
                    self.stray |= hide(user, PRIVATE);
                }
                for field in ["api_key", "api_key_id", "virtual_key", "virtual_keys"] {
                    if let Some(key) = row.get_mut(field) {
                        self.stray |= hide_unless_id(key);
                    }
                }
                return;
            }
        };
        for (field, value) in row.as_object_mut().into_iter().flatten() {
            if is_name(field) {
                self.name |= hide_name(value);
            } else if !KNOWN.contains(&field.as_str()) {
                self.unknown |= hide_unknown(value);
            }
        }
    }

    fn explain(&self, output: &Output, call: Call) {
        let is_key = call == Call::By(AIGatewayGroupDimension::ApiKey);
        if self.has_no_name {
            output.status(if is_key || call == Call::User {
                "the service does not name some of these groups in a field that scm knows"
            } else {
                "the service names some of these groups not at all, or in a field that scm does not know; \
                 `--output json` shows all fields"
            });
        }
        if self.name {
            output.status(if is_key {
                "what is no ID is hidden, because it may be an API key"
            } else {
                USER_IS_HIDDEN
            });
        }
        if self.unknown {
            output.status(UNKNOWN_IS_HIDDEN);
        }
        if self.stray {
            output.status("a user or what may be a key is hidden in these groups");
        }
    }
}
