//! `onboarding`: whether the tenant is in ZTNA Connector. The service only takes the requests to put it in or out, so
//! each command looks first, sends its one request only if the state needs it, and says no more than "asked".

use clap::{ArgMatches, Command};
use scm_sdk::prisma_access::ztna::{ZtnaClient, ZtnaTenantClient};
use serde_json::json;

use super::{NOT_TRIED, note};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::Output;
use crate::prompt::confirm;
use crate::resource::{Failure, Field, Names, Resource};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const LOOK: &str = "look with `onboarding get` before you try again";

/// The states, by the vendor's document.
const IN: &str = "ok";
const OUT: &str = "not_found";
const LEAVING: &str = "delete_in_progress";

/// What `start-offboarding` does, for its help, its question and its dry run.
const GOES: &str = "every connector, connector group and application in it goes; the \
                    tenant itself stays";

pub(super) fn onboarding() -> Resource<ZtnaClient, ()> {
    state()
        .hand_written(
            Command::new("start")
                .about("Ask the service to put the tenant into ZTNA Connector")
                .args([flags::region(), flags::dry_run()])
                .after_help(format!(
                    "This is for the whole tenant, in one region. Nothing is sent if the tenant is in already. The \
                     service only takes the request: `onboarding get` shows when it is done.\n\n{NOT_TRIED}"
                )),
            |program, matches| run(program, matches, &START),
        )
        .hand_written(
            Command::new("start-offboarding")
                .about("Ask the service to take the tenant out of ZTNA Connector, with all that is in it")
                .args([flags::region(), flags::force(), flags::dry_run()])
                .after_help(format!(
                    "This is for the whole tenant: {GOES}. scm asks first. The service only takes the request, which \
                     is sent once: `onboarding get` shows the state.\n\n{NOT_TRIED}"
                )),
            |program, matches| run(program, matches, &REMOVE),
        )
}

fn state() -> Resource<ZtnaClient, ()> {
    Resource::singleton(
        Names {
            name: "onboarding",
            one: "onboarding",
            about: "Whether the tenant is in ZTNA Connector",
        },
        Service::Sase,
        ZtnaClient::new,
    )
    .region_of_tenant(ZtnaClient::with_region)
    .help_note(concat!(
        note!(),
        "\n\nThe vendor has three states: `ok`, `not_found` and `delete_in_progress`."
    ))
    .fields([Field::read_only("status")])
    .get_checked(async |client, ()| {
        let status = client.tenant().status(None).await?;
        if status.status.as_ref().into_option().is_none() {
            return Err(Failure::from(no_state()));
        }
        Ok(status)
    })
}

fn no_state() -> Error {
    Error::Operational("the service sent no state".into())
}

struct Request {
    /// What it does, as in "asked the service to put the tenant into".
    does: [&'static str; 2],
    /// What goes with it. Then it asks.
    goes: Option<&'static str>,
    /// Whether it is needed in this state, or why nothing has to be sent, or why nothing can be.
    is_needed: fn(&str) -> Option<Result<(), &'static str>>,
}

const START: Request = Request {
    does: ["put", "into"],
    goes: None,
    is_needed: |state| match state {
        OUT => Some(Ok(())),
        IN => Some(Err("the tenant is in ZTNA Connector already")),
        _ => None,
    },
};
const REMOVE: Request = Request {
    does: ["take", "out of"],
    goes: Some(GOES),
    is_needed: |state| match state {
        IN => Some(Ok(())),
        OUT => Some(Err(
            "the tenant is not in ZTNA Connector, and a wrong region can look like this",
        )),
        LEAVING => Some(Err("the tenant is being removed already")),
        _ => None,
    },
};

/// The state before a request, and why it is not needed, if so.
type Before = (String, Option<&'static str>);

impl Request {
    async fn before(&self, tenant: &ZtnaTenantClient) -> Result<Before, Error> {
        let now = read(tenant).await?;
        match (self.is_needed)(&now) {
            Some(needed) => Ok((now, needed.err())),
            None if now == LEAVING => Err(Error::Operational(
                "the tenant is being removed from ZTNA Connector, so nothing was sent; try again when `onboarding \
                 get` shows `not_found`"
                    .into(),
            )),
            None => Err(Error::Operational(
                "the service has a state that scm does not know, so nothing was sent; `onboarding get` shows it"
                    .into(),
            )),
        }
    }
}

async fn read(tenant: &ZtnaTenantClient) -> Result<String, Error> {
    let status = tenant.status(None).await?;
    status.status.into_option().ok_or_else(no_state)
}

fn run(program: Program, matches: &ArgMatches, request: &Request) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let typed = matches.get_one::<String>("region");
    let region = tenant.region(program, typed.map(String::as_str))?;
    let show = |now: &str| state().show(program, matches, &json!({"status": now}));
    let unchanged = |now: &str, why: &str| {
        output.status(&format!("{why}; nothing changed"));
        show(now)
    };
    let [verb, into] = request.does;
    let what = format!(
        "{verb} the tenant {} (TSG ID {}) {into} ZTNA Connector in the region {region}",
        tenant.name(),
        tenant.tsg_id()
    );
    let goes = request.goes.map(|goes| format!(": {goes}"));
    let goes = goes.unwrap_or_default();

    let is_dry = matches.get_flag("dry-run");
    if is_dry || request.goes.is_some() {
        let look = online(&tenant, &region, async |client| {
            request.before(&client).await
        });
        let (now, needless) = look?;
        if let Some(why) = needless {
            return unchanged(&now, why);
        }
        if is_dry {
            output.status(&format!("dry run: would {what}{goes}; nothing changed"));
            return show(&now);
        }
        let mut question = format!("{what}{goes}. Go on?");
        question[..1].make_ascii_uppercase();
        confirm(&question, matches.get_flag("force"))?;
    }
    let (now, needless) = online(&tenant, &region, async |client| {
        // Somebody may have done it during the question.
        let before = request.before(&client).await?;
        if before.1.is_some() {
            return Ok(before);
        }
        let sent = match request.goes {
            Some(_) => client.start_offboarding(None).await.map(drop),
            None => client.start_onboarding(None).await,
        };
        sent.map_err(|error| Error::from(error).with_advice(LOOK))?;
        let now = read(&client).await.map_err(|why| {
            Error::Operational(format!(
                "the service took the request to {what}, but the state now cannot be read: {why}; {LOOK}"
            ))
        })?;
        Ok((now, None))
    })?;
    if let Some(why) = needless {
        return unchanged(&now, why);
    }
    output.status(&format!(
        "asked the service to {what}; `onboarding get` shows the state"
    ));
    show(&now)
}

fn online<T>(
    tenant: &Tenant,
    region: &str,
    work: impl AsyncFnOnce(ZtnaTenantClient) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut answer = None;
    runtime::block_on(|session| async {
        let client = Connection::new(tenant, session)?.client(Service::Sase)?;
        let client = ZtnaClient::new(client)?.with_region(region)?;
        answer = Some(work(client.tenant()).await?);
        Ok(())
    })?;
    answer.ok_or_else(|| Error::Operational("nothing was read".into()))
}
