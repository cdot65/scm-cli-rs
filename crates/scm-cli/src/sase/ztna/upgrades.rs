//! The planned upgrade of a connector or of a connector group: `schedule-upgrade`, `show-upgrade` and `cancel-upgrade`.
//!
//! The service upgrades at once if a request has no time, and takes a plan as a whole: what a change leaves out gets its
//! default. So `scm` looks at the plan first, and says what the new one takes the place of. No request for a plan has a
//! region, because neither the vendor nor the SDK has one there. Only that for the state has it.

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use scm_sdk::prisma_access::ztna::ZtnaClient;
use scm_sdk::{Error as SdkError, Result as SdkResult};
use serde::Serialize;
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::{LAST, connector_groups, connectors, hide_tokens};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::prompt::confirm;
use crate::resource::{Resource, Shows};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const NOTHING: &str = "nothing changed";

/// What the help says of the region. `$what` is looked up in it.
macro_rules! note {
    ($what:literal) => {
        concat!(
            super::not_tried!(),
            "\n\n",
            $what,
            " looked up in one region: that of the registered tenant, which `scm tenant update <name> --region \
             <region>` sets, or the one of `--region`. Without either it stops. A wrong region can look like one \
             where nothing is. The requests for the plan itself name no region, because the vendor documents none \
             for them, and nobody has tried whether they act in the right one."
        )
    };
}

const SHOW_HELP: &str = note!("The item and how far its upgrade is are");
const CANCEL_HELP: &str = note!("Only the item is");
const SCHEDULE_HELP: &str = concat!(
    "Without `--upgrade-at` the service upgrades at once, and without `--download-at` it downloads the image at once. \
     The command then asks first. With both times it does not ask, and says when. A time needs its offset from UTC, \
     such as 2026-03-01T00:00:00Z.\n\n\
     A plan that is there is replaced as a whole: what you leave out is not taken from it. The service only says that \
     it took the request, so look with `show-upgrade` afterwards.\n\n",
    note!("Only the item is")
);

/// What is upgraded.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Connector,
    Group,
}

impl Kind {
    fn resource(self) -> Resource<ZtnaClient> {
        match self {
            Self::Connector => connectors::connectors(),
            Self::Group => connector_groups::connector_groups(),
        }
    }

    /// The names of the resource and of one item.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Connector => ("connectors", "connector"),
            Self::Group => ("connector-groups", "connector group"),
        }
    }

    pub(super) fn label(self, item: &Value) -> String {
        let text = |field: &str| item[field].as_str().unwrap_or_default();
        format!(
            "the {} {} (ID {})",
            self.names().1,
            text("name"),
            text("oid")
        )
    }

    fn look(self) -> String {
        format!(
            "look with `{} show-upgrade` before you try again",
            self.names().0
        )
    }

    fn how_to_tell(self) -> String {
        format!(
            "`{} show-upgrade` shows what is planned and how far it is",
            self.names().0
        )
    }

    /// What is planned for the item, or nothing.
    async fn plan(self, client: &ZtnaClient, id: &str) -> Result<Option<Value>, Error> {
        match self {
            Self::Connector => {
                let plan = client.connectors().get_scheduled_upgrade(id, None).await;
                there(plan)?.map(to_value)
            }
            Self::Group => {
                let groups = client.connector_groups();
                let plan = groups.get_scheduled_upgrade(id, None).await;
                there(plan)?.map(to_value)
            }
        }
        .transpose()
    }

    /// One request, which is never repeated. `is_new` says that nothing is planned yet.
    async fn send(
        self,
        client: &ZtnaClient,
        id: &str,
        plan: &Value,
        is_new: bool,
    ) -> Result<(), Error> {
        let answer = match self {
            Self::Connector => {
                let (connectors, plan) = (client.connectors(), from_value(plan)?);
                match is_new {
                    true => connectors.create_scheduled_upgrade(id, &plan, None).await,
                    false => connectors.update_scheduled_upgrade(id, &plan, None).await,
                }
            }
            Self::Group => {
                let (groups, plan) = (client.connector_groups(), from_value(plan)?);
                match is_new {
                    true => groups.create_scheduled_upgrade(id, &plan, None).await,
                    false => groups.update_scheduled_upgrade(id, &plan, None).await,
                }
            }
        };
        answer.map_err(|error| Error::from(error).with_advice(&self.look()))
    }
}

/// Adds the three commands.
pub(super) fn add(resource: Resource<ZtnaClient>, kind: Kind) -> Resource<ZtnaClient> {
    let columns = match kind {
        Kind::Connector => CONNECTOR,
        Kind::Group => GROUP,
    };
    let one = kind.names().1;
    let schedule = Command::new("schedule-upgrade")
        .about(format!(
            "Plan the upgrade of one {one}, or start it at once"
        ))
        .args([flags::item(), image()])
        .args([
            flags::time("download-at").requires("upgrade-at").help(
                "When to download the image, such as 2026-03-01T00:00:00Z; at once if left out",
            ),
            flags::time("upgrade-at")
                .help("When to upgrade, such as 2026-03-01T18:30:00+02:00; at once if left out"),
        ])
        .args((kind == Kind::Group).then(rolling).into_iter().flatten())
        .args([flags::force(), flags::dry_run(), flags::region()])
        .after_help(SCHEDULE_HELP);
    let cancel = Command::new("cancel-upgrade")
        .about(format!("Cancel the planned upgrade of one {one}"))
        .args([
            flags::item(),
            flags::force(),
            flags::dry_run(),
            flags::region(),
        ])
        .after_help(CANCEL_HELP);
    resource
        .action(
            Command::new("show-upgrade")
                .about(format!(
                    "Show the planned upgrade of one {one} and how far it is"
                ))
                .after_help(SHOW_HELP),
            Shows::Other(columns),
            async move |client, found, _| show(&client, kind, &found.id).await,
        )
        .action_note("show-upgrade", |answer| {
            let is_empty = answer["plan"].is_null() && answer["status"].is_null();
            is_empty.then(|| "the service knows no upgrade of it".into())
        })
        .hand_written(schedule, move |program, matches| {
            self::schedule(kind, program, matches)
        })
        .hand_written(cancel, move |program, matches| {
            self::cancel(kind, program, matches)
        })
}

const IMAGE: Column = Column::new("Planned image", "/plan/image_id");
const DOWNLOAD: Column = Column::new("Download at", "/plan/scheduled_download");
const UPGRADE: Column = Column::new("Upgrade at", "/plan/scheduled_upgrade");

const CONNECTOR: &[Column] = &[
    IMAGE,
    DOWNLOAD,
    UPGRADE,
    Column::new("State", "/status/upgrade_state"),
    Column::new("Downloaded (%)", "/status/download_percent"),
    Column::new("Failure", "/status/failure_info"),
    Column::new("Active version", "/status/active_version"),
];
const GROUP: &[Column] = &[
    IMAGE,
    DOWNLOAD,
    UPGRADE,
    Column::new("Rolling", "/plan/rolling_upgrade"),
    Column::new("Drain timeout (s)", "/plan/drain_timeout"),
    Column::new("State", "/status/upgrade_status"),
    Column::new("Connectors", "/status/data"),
];

fn image() -> Arg {
    Arg::new("image")
        .long("image")
        .value_name("IMAGE")
        .required(true)
        .value_parser(|text: &str| {
            let is_odd = text.is_empty() || text.trim() != text || text.contains(char::is_control);
            (!is_odd).then(|| text.to_owned()).ok_or("not an ID")
        })
        .help("The image to upgrade to, as `connector-images list` shows it")
}

fn rolling() -> [Arg; 2] {
    [
        Arg::new("rolling")
            .long("rolling")
            .action(ArgAction::SetTrue)
            .help(
                "Make it a rolling upgrade, which needs version 6.1.0 or later on the connectors",
            ),
        Arg::new("drain-timeout")
            .long("drain-timeout")
            .value_name("SECONDS")
            .value_parser(value_parser!(u32))
            .requires("rolling")
            .help(
                "How long a rolling upgrade waits for the sessions of a connector; 0 if left out",
            ),
    ]
}

async fn show(client: &ZtnaClient, kind: Kind, id: &str) -> Result<Value, Error> {
    let plan = kind.plan(client, id).await?;
    let status = match kind {
        Kind::Connector => client.connectors().scheduled_upgrade_status(id, None).await,
        Kind::Group => {
            let groups = client.connector_groups();
            groups.scheduled_upgrade_status(id, None).await
        }
    };
    let status = there(status)?.map(|status| status.as_value().clone());
    let mut answer = json!({"plan": plan, "status": status});
    hide_tokens(&mut answer);
    Ok(answer)
}

fn schedule(kind: Kind, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let wanted = Wanted::from_matches(kind, matches);
    wanted.check_times()?;
    // Before a request, because a time can be too far away.
    let body = wanted.body()?;
    let run = Run::new(kind, program, matches)?;
    let (item, before) = run.look()?;
    let mut what = format!(
        "upgrade {} to the image {}, {}",
        kind.label(&item),
        wanted.image,
        wanted.when()
    );
    if let Some(before) = &before {
        what += &format!(", in the place of the plan for {}", in_words(before));
    }
    // `--download-at` needs `--upgrade-at`, so this is also so if both are left out.
    let is_now = wanted.download.is_none();
    if is_now {
        what += "; nobody has tried what happens to its open sessions";
    }
    if run.is_dry(&what) {
        return Ok(());
    }
    if is_now {
        run.confirm(&what)?;
    } else {
        run.output.status(&format!("about to {what}"));
    }
    run.online(async |client| {
        run.refuse_other_plan(&client, &item, before.as_ref())
            .await?;
        // The question can have been open for long.
        wanted.check_times()?;
        let id = item["oid"].as_str().unwrap_or_default();
        kind.send(&client, id, &body, before.is_none()).await
    })?;
    run.say_requested(&what);
    Ok(())
}

fn cancel(kind: Kind, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let run = Run::new(kind, program, matches)?;
    let (item, plan) = run.look()?;
    let label = kind.label(&item);
    let plan = plan
        .ok_or_else(|| Error::Operational(format!("{label} has no planned upgrade; {NOTHING}")))?;
    let what = format!("cancel the upgrade of {label} to {}", in_words(&plan));
    if run.is_dry(&what) {
        return Ok(());
    }
    run.confirm(&what)?;
    run.online(async |client| {
        run.refuse_other_plan(&client, &item, Some(&plan)).await?;
        let id = item["oid"].as_str().unwrap_or_default();
        let answer = match kind {
            Kind::Connector => client.connectors().delete_scheduled_upgrade(id, None).await,
            Kind::Group => {
                let groups = client.connector_groups();
                groups.delete_scheduled_upgrade(id, None).await
            }
        };
        answer.map_err(|error| Error::from(error).with_advice(&kind.look()))
    })?;
    run.say_requested(&what);
    Ok(())
}

/// What was typed for the plan.
struct Wanted {
    image: String,
    download: Option<OffsetDateTime>,
    upgrade: Option<OffsetDateTime>,
    is_rolling: bool,
    drain: Option<u32>,
}

impl Wanted {
    fn from_matches(kind: Kind, matches: &ArgMatches) -> Self {
        let time = |flag| matches.get_one::<OffsetDateTime>(flag).copied();
        let is_group = kind == Kind::Group;
        Self {
            image: matches.get_one("image").cloned().unwrap_or_default(),
            download: time("download-at"),
            upgrade: time("upgrade-at"),
            is_rolling: is_group && matches.get_flag("rolling"),
            drain: is_group
                .then(|| matches.get_one("drain-timeout").copied())
                .flatten(),
        }
    }

    /// A time that is over would mean "at once", which nobody was asked about.
    fn check_times(&self) -> Result<(), Error> {
        let now = OffsetDateTime::now_utc();
        for (flag, time, verb) in [
            ("download-at", self.download, "download"),
            ("upgrade-at", self.upgrade, "upgrade"),
        ] {
            if time.is_some_and(|time| time <= now) {
                return Err(Error::Usage(format!(
                    "`--{flag}` is over; leave it out to {verb} at once"
                )));
            }
        }
        if self.download.is_some() && self.download >= self.upgrade {
            return Err(Error::Usage(
                "`--upgrade-at` has to be after `--download-at`".into(),
            ));
        }
        Ok(())
    }

    fn body(&self) -> Result<Value, Error> {
        let mut body = json!({"image_id": self.image});
        for (field, time) in [
            ("scheduled_download", self.download),
            ("scheduled_upgrade", self.upgrade),
        ] {
            if let Some(time) = time {
                body[field] = in_utc(time)?.into();
            }
        }
        if self.is_rolling {
            body["rolling_upgrade"] = true.into();
        }
        if let Some(drain) = self.drain {
            body["drain_timeout"] = drain.into();
        }
        Ok(body)
    }

    fn when(&self) -> String {
        let mut when = match (self.download, self.upgrade) {
            (_, None) => "at once, the download too".into(),
            (None, Some(upgrade)) => {
                format!(
                    "with the download at once and the upgrade at {}",
                    with_zone(upgrade)
                )
            }
            (Some(download), Some(upgrade)) => format!(
                "with the download at {} and the upgrade at {}",
                with_zone(download),
                with_zone(upgrade)
            ),
        };
        if self.is_rolling {
            when += ", as a rolling upgrade";
        }
        if let Some(drain) = self.drain {
            when += &format!(" that drains each for up to {drain} s");
        }
        when
    }
}

fn in_utc(time: OffsetDateTime) -> Result<String, Error> {
    flags::in_utc(time).ok_or_else(|| Error::Usage("a time is too far away".into()))
}

/// As it was typed, and in UTC if that is another text.
fn with_zone(time: OffsetDateTime) -> String {
    use time::format_description::well_known::Rfc3339;
    let typed = time.format(&Rfc3339).unwrap_or_default();
    match flags::in_utc(time) {
        Some(utc) if utc != typed => format!("{typed} ({utc} in UTC)"),
        _ => typed,
    }
}

/// A plan of the service.
fn in_words(plan: &Value) -> String {
    let text = |field: &str| plan[field].as_str().filter(|text| !text.is_empty());
    let times = [
        ("the download", "scheduled_download"),
        ("the upgrade", "scheduled_upgrade"),
    ];
    let times = times.map(|(what, field)| Some(format!("{what} at {}", text(field)?)));
    let times: Vec<String> = times.into_iter().flatten().collect();
    let mut words = format!("the image {}", text("image_id").unwrap_or("without an ID"));
    if !times.is_empty() {
        words += &format!(" with {}", times.join(" and "));
    }
    if plan["rolling_upgrade"] == true {
        words += ", as a rolling upgrade";
    }
    if let Some(drain) = plan["drain_timeout"].as_u64().filter(|drain| *drain > 0) {
        words += &format!(", with a drain timeout of {drain} s");
    }
    words
}

/// What `schedule-upgrade` and `cancel-upgrade` have in common.
struct Run<'a> {
    kind: Kind,
    program: Program,
    matches: &'a ArgMatches,
    output: Output,
    /// Once, because somebody may select another one while the question is open.
    tenant: Tenant,
    region: String,
}

impl<'a> Run<'a> {
    fn new(kind: Kind, program: Program, matches: &'a ArgMatches) -> Result<Self, Error> {
        let globals = Globals::from_matches(matches);
        let tenant = Tenant::for_command(program, &globals)?;
        let region = matches.get_one::<String>("region").map(String::as_str);
        let region = tenant.region(program, region)?;
        Ok(Self {
            kind,
            program,
            matches,
            output: Output::new(&globals),
            tenant,
            region,
        })
    }

    fn connected<T>(
        &self,
        work: impl AsyncFnOnce(&Connection, ZtnaClient) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut answer = None;
        runtime::block_on(|session| async {
            let connection = Connection::new(&self.tenant, session)?;
            let client = ZtnaClient::new(connection.client(Service::Sase)?)?;
            let client = client.with_region(&self.region)?;
            answer = Some(work(&connection, client).await?);
            Ok(())
        })?;
        answer.ok_or_else(|| Error::Operational("nothing was read".into()))
    }

    fn online<T>(
        &self,
        work: impl AsyncFnOnce(ZtnaClient) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.connected(async |_, client| work(client).await)
    }

    /// The item that was typed, and what is planned for it.
    fn look(&self) -> Result<(Value, Option<Value>), Error> {
        let typed = self.matches.get_one::<String>("item");
        let typed = typed.map_or("", String::as_str);
        self.connected(async |connection, client| {
            let resource = self.kind.resource();
            let item = resource.find(self.program, self.matches, connection, None, typed);
            let item = item.await?;
            let plan = self.plan(&client, &item).await?;
            Ok((item, plan))
        })
    }

    async fn plan(&self, client: &ZtnaClient, item: &Value) -> Result<Option<Value>, Error> {
        let id = item["oid"].as_str().unwrap_or_default();
        let plan = self.kind.plan(client, id).await;
        plan.map_err(|error| error.before_the_change(NOTHING))
    }

    /// Nobody was told of a plan that somebody made in the meantime.
    async fn refuse_other_plan(
        &self,
        client: &ZtnaClient,
        item: &Value,
        before: Option<&Value>,
    ) -> Result<(), Error> {
        if self.plan(client, item).await?.as_ref() == before {
            return Ok(());
        }
        Err(Error::Operational(format!(
            "{NOTHING}: somebody changed the plan in the meantime; {}",
            self.kind.look()
        )))
    }

    fn confirm(&self, what: &str) -> Result<(), Error> {
        let mut question = format!("{what}?");
        question[..1].make_ascii_uppercase();
        confirm(&question, self.matches.get_flag("force"))
    }

    /// Whether it ends here, which it then says.
    fn is_dry(&self, what: &str) -> bool {
        let is_dry = self.matches.get_flag("dry-run");
        if is_dry {
            let message = format!("dry run: would {what}; {NOTHING}");
            self.output.status(&message);
            self.output.status(LAST);
        }
        is_dry
    }

    fn say_requested(&self, what: &str) {
        let how = self.kind.how_to_tell();
        self.output.status(&format!("requested to {what}; {how}"));
        self.output.status(LAST);
    }
}

/// Nothing for HTTP 404, by which the service says that nothing is planned.
fn there<T>(answer: SdkResult<T>) -> Result<Option<T>, SdkError> {
    match answer {
        Err(error) if error.status() == Some(404) => Ok(None),
        answer => answer.map(Some),
    }
}

pub(super) fn to_value(value: impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(value)
        .map_err(|_| Error::Operational("the answer of the service cannot be shown".into()))
}

fn from_value<T: serde::de::DeserializeOwned>(plan: &Value) -> Result<T, Error> {
    T::deserialize(plan).map_err(|_| Error::Operational("the plan is not valid".into()))
}
