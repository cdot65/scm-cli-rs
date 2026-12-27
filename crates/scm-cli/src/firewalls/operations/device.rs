//! `operations device`: seven questions to live firewalls. Each starts one job, which changes nothing there.

use std::time::Duration;

use clap::{Arg, ArgAction, ArgMatches, Command};
use scm_sdk::Result as SdkResult;
use scm_sdk::strata::operations::DeviceOperationsClient;
use scm_sdk::strata::operations::models::device_operations::JobCreatedModel;
use serde_json::{Value, json};

use super::check_serial;
use super::device_jobs::{self, connect, follow, go_on, is_id, show};
use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::output::{Column, Output};
use crate::resource::Area;
use crate::shared::Follower;
use crate::shortcut::Program;
use crate::tenant::Tenant;
use crate::{flags, runtime};

/// The most firewalls that the service takes in one question.
const MOST: usize = 5;

const NOTE: &str = "\
A question changes nothing on a firewall, but it starts a job there, and a job that has started cannot be stopped.\n\n\
All of them were tried with one real firewall, which has advanced routing. `interfaces`, `rules`, `dns-proxy` and \
`logging-service-status` gave data. The questions about routing gave none: scm can ask only about the \
ordinary routing. Nobody has tried several firewalls at once.";

const QUESTION_NOTE: &str = "\
`--device` takes the serial number of a firewall that is connected, with 14 or 15 digits, and can be repeated for up \
to 5 firewalls. The exit code is 0 only if every one of them gave a complete answer. What a firewall answered is \
whole only in `--output json`. A field there whose name looks like that of a secret is hidden. If a complete answer \
has no data, a message says so.\n\n\
The question changes nothing on a firewall, but it starts a job \
there. The job goes on if the waiting ends or is stopped with Ctrl-C, and the message names the command that waits \
for it again.";

const ADVANCED: &str = "\
The answer is that of the ordinary routing: scm cannot ask for the tables of advanced routing yet.";

#[derive(Clone, Copy)]
enum Question {
    RouteTable,
    FibTable,
    DnsProxy,
    Interfaces,
    Rules,
    BgpPolicyExport,
    LoggingServiceStatus,
}

impl Question {
    const ALL: [Self; 7] = [
        Self::RouteTable,
        Self::FibTable,
        Self::DnsProxy,
        Self::Interfaces,
        Self::Rules,
        Self::BgpPolicyExport,
        Self::LoggingServiceStatus,
    ];

    fn command(self) -> Command {
        let (name, about) = match self {
            Self::RouteTable => ("route-table", "Ask firewalls for their routing table"),
            Self::FibTable => ("fib-table", "Ask firewalls for their forwarding table"),
            Self::DnsProxy => (
                "dns-proxy",
                "Ask firewalls for the state of their DNS proxy",
            ),
            Self::Interfaces => (
                "interfaces",
                "Ask firewalls for the state of their interfaces",
            ),
            Self::Rules => ("rules", "Ask firewalls for the rules that are on them"),
            Self::BgpPolicyExport => (
                "bgp-policy-export",
                "Ask firewalls what they export with BGP",
            ),
            Self::LoggingServiceStatus => (
                "logging-service-status",
                "Ask firewalls whether they forward logs to the logging service",
            ),
        };
        let tried = match self {
            Self::RouteTable => {
                "This was tried with one real firewall, which has advanced routing. The answer came without data."
            }
            Self::FibTable => {
                "This was tried with one real firewall, which has advanced routing. The job failed, because the \
                 question is not possible there."
            }
            Self::BgpPolicyExport => {
                "This was tried with one real firewall, which has advanced routing. The answer was only a text that \
                 the question is not possible there. The exit code was 0 all the same."
            }
            Self::Interfaces | Self::DnsProxy | Self::LoggingServiceStatus => {
                "This was tried with one real firewall, and gave data."
            }
            Self::Rules => {
                "This was tried with one real firewall. Enabled security rules that had been pushed were in the \
                 answer, in their order. A disabled rule is left out: one was no longer there after it was disabled \
                 and pushed. After its push, an enabled NAT rule was not in the answer. So a rule that is missing here \
                 may be on the firewall all the same."
            }
        };
        let note = match self {
            Self::RouteTable | Self::FibTable => {
                format!("{ADVANCED}\n\n{QUESTION_NOTE}\n\n{tried}")
            }
            _ => format!("{QUESTION_NOTE}\n\n{tried}"),
        };
        Command::new(name)
            .about(about)
            .args([
                flags::devices().required(true),
                Arg::new("no-wait")
                    .long("no-wait")
                    .action(ArgAction::SetTrue)
                    .conflicts_with("wait-timeout")
                    .help("Only start the job, and show its ID"),
                flags::wait_timeout(),
            ])
            .after_help(note)
    }

    async fn ask(
        self,
        client: &DeviceOperationsClient,
        devices: &[String],
    ) -> SdkResult<JobCreatedModel> {
        match self {
            Self::RouteTable => client.route_table(devices, None).await,
            Self::FibTable => client.fib_table(devices, None).await,
            Self::DnsProxy => client.dns_proxy(devices, None).await,
            Self::Interfaces => client.device_interfaces(devices, None).await,
            Self::Rules => client.device_rules(devices, None).await,
            Self::BgpPolicyExport => client.bgp_policy_export(devices, None).await,
            Self::LoggingServiceStatus => client.logging_service_status(devices, None).await,
        }
    }
}

pub(super) fn area() -> Area {
    let area = Area::new("device", "Questions to live firewalls, and their jobs")
        .help_note(NOTE)
        .areas([device_jobs::area()]);
    Question::ALL.into_iter().fold(area, |area, question| {
        area.hand_written(question.command(), move |program, matches| {
            run(question, program, matches)
        })
    })
}

fn run(question: Question, program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let devices = matches.get_many::<String>("device");
    let devices: Vec<String> = devices.into_iter().flatten().cloned().collect();
    check_devices(&devices)?;
    let globals = Globals::from_matches(matches);
    let output = Output::new(&globals);
    let tenant = Tenant::for_command(program, &globals)?;
    let follower = Follower {
        program,
        domain: "firewalls",
        tenant: &tenant,
        output: &output,
        is_new: true,
    };
    let is_waiting = !matches.get_flag("no-wait");
    let mut shown = Value::Null;
    runtime::block_on(|session| async {
        let (client, session) = connect(&Connection::new(&tenant, session)?)?;
        let id = start(question, &client, &devices).await?;
        output.status(&format!(
            "the service started the device job {id}; `{}` waits for it",
            go_on(&follower, &id)
        ));
        shown = if is_waiting {
            let limit = matches.get_one::<u32>("wait-timeout").copied();
            let limit = Duration::from_secs(limit.unwrap_or_default().into());
            follow(&follower, &client, &session, &id, limit, Some(&devices)).await?
        } else {
            json!({ "id": id })
        };
        Ok(())
    })?;
    if is_waiting {
        show(&follower, matches, &shown)
    } else {
        output.item(&[Column::new("ID", "/id")], &shown)
    }
}

/// What is wrong whatever the tenant has. The SDK does not notice a serial number that is there twice.
fn check_devices(devices: &[String]) -> Result<(), Error> {
    devices.iter().try_for_each(|device| check_serial(device))?;
    if devices.len() > MOST {
        return Err(Error::Usage(format!(
            "one question can go to at most {MOST} firewalls"
        )));
    }
    let mut rest = devices;
    while let [first, others @ ..] = rest {
        if others.contains(first) {
            return Err(Error::Usage(
                "the same firewall is given twice with `--device`".into(),
            ));
        }
        rest = others;
    }
    Ok(())
}

/// Sends the question once, and returns the ID of its job.
async fn start(
    question: Question,
    client: &DeviceOperationsClient,
    devices: &[String],
) -> Result<String, Error> {
    const AGAIN: &str = "no list shows such a job, and it changes nothing, so ask again";
    let answer = question.ask(client, devices).await;
    let id = answer
        .map_err(|error| Error::from(error).with_advice(AGAIN))?
        .job_id;
    // Anything else would be typed into a shell.
    if !is_id(&id) {
        return Err(Error::Operational(format!(
            "the service started a device job, but without a usable ID; {AGAIN}"
        )));
    }
    Ok(id)
}
