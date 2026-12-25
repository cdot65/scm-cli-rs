//! `scm sase mobile-agent enablement`: whether the tenant has mobile users at all.
//!
//! Nothing can turn them off again, so `enable` looks first, asks, and sends its one request only while they are off.

use clap::{ArgMatches, Command};
use scm_sdk::prisma_access::mobile_agent::MobileUsersEnableClient;
use serde_json::json;

use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::{Error, explain};
use crate::flags;
use crate::output::Output;
use crate::prompt::confirm;
use crate::resource::{Field, Names, Resource};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const LOOK: &str = "look with `enablement get` before you try again";
const FOREVER: &str = "for the whole tenant, which neither scm nor the API can undo";

pub(super) fn enablement() -> Resource<MobileUsersEnableClient, ()> {
    status().hand_written(
        Command::new("enable")
            .about("Turn on mobile users for the tenant, which cannot be undone")
            .args([flags::force(), flags::dry_run()])
            .after_help(
                "This is for the whole tenant. Neither scm nor the API can turn mobile users off again. If they are \
                 on already, nothing is sent. The service may take the request and turn them on later: the command \
                 then says so, and `enablement get` shows when they are on.",
            ),
        enable,
    )
}

fn status() -> Resource<MobileUsersEnableClient, ()> {
    Resource::singleton(
        Names {
            name: "enablement",
            one: "enablement of mobile users",
            about: "Whether mobile users are turned on for the tenant",
        },
        Service::Sase,
        MobileUsersEnableClient::new,
    )
    .fields([Field::read_only("enabled")])
    .get(async |client, ()| client.get(None).await)
}

fn enable(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let show = |is_on: bool| status().show(program, matches, &json!({"enabled": is_on}));
    let unchanged = || {
        output.status("mobile users are on already; nothing changed");
        show(true)
    };
    let is_on = online(&tenant, async |client| Ok(client.get(None).await?.enabled))?;
    if is_on {
        return unchanged();
    }
    if matches.get_flag("dry-run") {
        output.status(&format!(
            "dry run: would turn on mobile users {FOREVER}; nothing changed"
        ));
        return show(false);
    }
    let name = tenant.name();
    confirm(
        &format!(
            "Turn on mobile users for the tenant {name} (TSG ID {}), {FOREVER}?",
            tenant.tsg_id()
        ),
        matches.get_flag("force"),
    )?;
    let (was_on, is_on) = online(&tenant, async |client| {
        // Somebody may have done it during the question.
        if client.get(None).await?.enabled {
            return Ok((true, true));
        }
        let answer = client.enable(None).await;
        let answer = answer.map_err(|error| Error::from(error).with_advice(LOOK))?;
        if let Some(status) = answer {
            return Ok((false, status.enabled));
        }
        let now = client.get(None).await.map_err(|error| {
            Error::Operational(format!(
                "the service took the request to turn on mobile users, but whether they are on now cannot be read: \
                 {}; {LOOK}",
                explain(&error)
            ))
        })?;
        Ok((false, now.enabled))
    })?;
    if was_on {
        return unchanged();
    }
    output.status(&if is_on {
        format!("turned on mobile users for the tenant {name}")
    } else {
        format!(
            "requested to turn on mobile users for the tenant {name}: the service took the request, and they are \
             still off; `enablement get` shows when they are on"
        )
    });
    show(is_on)
}

/// Whether mobile users are on, for a workflow that has settings for them.
pub(crate) async fn has_mobile_users(connection: &Connection) -> Result<bool, Error> {
    let client = MobileUsersEnableClient::new(connection.client(Service::Sase)?)?;
    Ok(client.get(None).await?.enabled)
}

fn online<T>(
    tenant: &Tenant,
    work: impl AsyncFnOnce(MobileUsersEnableClient) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut answer = None;
    runtime::block_on(|session| async {
        let client = Connection::new(tenant, session)?.client(Service::Sase)?;
        answer = Some(work(MobileUsersEnableClient::new(client)?).await?);
        Ok(())
    })?;
    answer.ok_or_else(|| Error::Operational("nothing was read".into()))
}
