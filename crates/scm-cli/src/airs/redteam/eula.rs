//! `scm airs redteam eula`: the agreement for AI Red Teaming.
//!
//! To accept it is a legal act for the tenant. So the text is shown first, whatever the flags say, and the service gets
//! exactly that text and no other.

use std::io::{self, IsTerminal, Write};

use clap::{ArgMatches, Command};
use scm_sdk::airs::red_team::RedTeamEulaClient;
use scm_sdk::airs::red_team::models::EulaAcceptRequest;
use serde::Serialize;
use serde_json::{Value, json};

use super::{HOST, connect};
use crate::cli::Globals;
use crate::connection::{Connection, without_response_defaults};
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Format, Output, write_data};
use crate::prompt::confirm;
use crate::redact;
use crate::resource::{Field, Names, Resource};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::terminal;

const LOOK: &str = "look with `eula get` before you try again";

pub(super) fn eula() -> Resource<RedTeamEulaClient, ()> {
    status()
        .hand_written(
            Command::new("content").about("Show the text of the agreement"),
            show,
        )
        .hand_written(accept_command(), accept)
}

/// Whether it is accepted, when and by whom.
fn status() -> Resource<RedTeamEulaClient, ()> {
    Resource::singleton(
        Names {
            name: "eula",
            one: "agreement",
            about: "Agreement that a tenant accepts to use AI Red Teaming",
        },
        HOST,
        |client| Ok(connect(client)?.eula()),
    )
    .fields([
        Field::read_only("is-accepted").heading("Accepted"),
        Field::read_only("accepted-at"),
        Field::read_only("accepted-by-user-id").heading("Accepted by"),
        Field::read_only("uuid").heading("ID"),
    ])
    .get(async |client, ()| client.get_status(Some(&without_response_defaults()?)).await)
}

fn accept_command() -> Command {
    Command::new("accept")
        .about("Accept the agreement for the tenant, after showing its text")
        .args([flags::force(), flags::dry_run()])
        .after_help(
            "This is a legal act for the whole tenant, and nothing takes it back. Only a person who may bind the \
             organization should decide it, never a script or an agent. The text goes to standard error, also \
             with `--quiet` and `--force`. The service gets exactly the text that was shown: if it has changed \
             since then, nothing is accepted.",
        )
}

fn show(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let mut text = String::new();
    online(&tenant, async |client| {
        text = content(&client).await?;
        Ok(())
    })?;
    if matches!(globals.format, Format::Json) {
        let columns = [Column::new("Content", "/content")];
        return Output::new(&globals).item(&columns, &json!({ "content": text }));
    }
    write_data(&for_terminal(&redact::text(&text)))
}

fn accept(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    // Once, because somebody may select another one while the question is open.
    let tenant = Tenant::for_command(program, &globals)?;
    let mut before = Value::Null;
    let mut text = String::new();
    online(&tenant, async |client| {
        before = to_value(
            client
                .get_status(Some(&without_response_defaults()?))
                .await?,
        )?;
        if before["is_accepted"] != true {
            text = content(&client).await?;
        }
        Ok(())
    })?;
    if before["is_accepted"] == true {
        output.status("the agreement was accepted already; nothing changed");
        return status().show(program, matches, &before);
    }
    present(&text)?;
    if matches.get_flag("dry-run") {
        output.status("dry run: would accept this agreement; nothing was accepted");
        return Ok(());
    }
    let force = matches.get_flag("force");
    if !force && io::stdin().is_terminal() && !io::stderr().is_terminal() {
        return Err(Error::Operational(
            "nothing was accepted: standard error is not a terminal, so whoever answers may not see the text \
             there; use `--force` to accept it without a question"
                .into(),
        ));
    }
    confirm(
        &format!(
            "Accept this agreement, which is a legal act, for the tenant {} (TSG ID {})?",
            tenant.name(),
            tenant.tsg_id()
        ),
        force,
    )?;
    let mut after = Value::Null;
    online(&tenant, async |client| {
        if content(&client).await? != text {
            return Err(Error::Operational(
                "the text of the agreement has changed since it was shown, so nothing was accepted; run the \
                 command again to read the new one"
                    .into(),
            ));
        }
        let body = EulaAcceptRequest::builder()
            .eula_content(text.clone())
            .build()?;
        let answer = client
            .accept(&body, Some(&without_response_defaults()?))
            .await;
        let answer = answer.map_err(|error| Error::from(error).with_advice(LOOK))?;
        if !answer.is_accepted {
            let problem = "the service does not say that the agreement is accepted now";
            return Err(Error::may_have_acted(problem).with_advice(LOOK));
        }
        after = to_value(answer)?;
        Ok(())
    })?;
    output.status(&format!(
        "accepted the agreement for the tenant {}",
        tenant.name()
    ));
    status().show(program, matches, &after)
}

fn online(
    tenant: &Tenant,
    work: impl AsyncFnOnce(RedTeamEulaClient) -> Result<(), Error>,
) -> Result<(), Error> {
    runtime::block_on(|session| async {
        let client = Connection::new(tenant, session)?.client(HOST)?;
        work(connect(client)?.eula()).await
    })
}

async fn content(client: &RedTeamEulaClient) -> Result<String, Error> {
    let options = without_response_defaults()?;
    Ok(client.get_content(Some(&options)).await?.content)
}

/// Shows the text that is about to be accepted, or fails: nobody can agree to what was not shown.
fn present(text: &str) -> Result<(), Error> {
    let wrong = |why: &str| Err(Error::Operational(format!("nothing was accepted: {why}")));
    if !text.contains(char::is_alphanumeric) {
        return wrong("the service sent no text to agree to");
    }
    if redact::text(text) != text {
        return wrong(
            "scm cannot show the whole text, because it has something in it that scm hides",
        );
    }
    let mut error = io::stderr().lock();
    let written = error.write_all(for_terminal(text).as_bytes());
    match written.and_then(|()| error.flush()) {
        Ok(()) => Ok(()),
        Err(_) => wrong("the text cannot be written to standard error"),
    }
}

/// The text with its own lines and tabs, and without anything else that could control a terminal.
fn for_terminal(text: &str) -> String {
    let line = |line: &str| {
        let parts: Vec<String> = line.split('\t').map(terminal::escape).collect();
        parts.join("\t") + "\n"
    };
    text.lines().map(line).collect()
}

fn to_value(status: impl Serialize) -> Result<Value, Error> {
    let value = serde_json::to_value(status);
    value.map_err(|_| Error::Operational("the service sent a status that scm cannot read".into()))
}
