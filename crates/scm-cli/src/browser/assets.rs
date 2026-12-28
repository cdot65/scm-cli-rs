//! `scm browser assets`: files for a rule of the policy for how the browser looks and behaves. The service has no call
//! that shows or deletes one.

use std::path::{Path, PathBuf};

use clap::{Arg, ArgMatches, Command};
use scm_sdk::prisma_browser::PrismaBrowserClient;
use scm_sdk::prisma_browser::models::BinaryFile;
use serde_json::json;

use crate::cli::Globals;
use crate::connection::Connection;
use crate::error::Error;
use crate::flags;
use crate::output::{Column, Output};
use crate::resource::{Area, read_bytes};
use crate::runtime;
use crate::shortcut::Program;
use crate::tenant::{Service, Tenant};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;

/// What the vendor takes of each kind: the most bytes, and the endings of the name. An empty one is a name without any.
const KINDS: [(&str, u64, &[&str]); 6] = [
    ("background-image", 3 * MIB, &["png", "svg", "jpg", "jpeg"]),
    ("browser-icon", 3 * MIB, &["png"]),
    ("company-logo", MIB, &["png"]),
    ("eula", 2 * MIB, &["html", "htm"]),
    ("pac-file", 2 * MIB, &["pac", "dat", "js", ""]),
    ("web-app-icon", 200 * KIB, &["png", "jpg", "jpeg", "gif"]),
];

const COLUMNS: [Column; 2] = [Column::new("ID", "/id"), Column::new("Kind", "/kind")];

pub(super) fn area() -> Area {
    Area::new(
        "assets",
        "Files for the rules on how the browser looks and behaves",
    )
    .hand_written(command(), create)
}

fn command() -> Command {
    let kinds: Vec<&str> = KINDS.iter().map(|(kind, ..)| *kind).collect();
    Command::new("create")
        .about("Send one file to the service")
        .args([
            Arg::new("kind")
                .long("kind")
                .value_name("KIND")
                .value_parser(kinds)
                .required(true)
                .help("What the file is for"),
            flags::file().required(true),
            flags::dry_run(),
        ])
        .after_help(
            "The answer has only an ID. Put it into `controls` of a rule of `policy customization-rules`:\n\n  \
             background-image  backgroundImage.backgroundImageId                  png, svg, jpg, jpeg; 3 MiB\n  \
             browser-icon      browserIcon.browserIconId                          png; 3 MiB\n  \
             company-logo      companyLogo.companyLogoId                          png; 1 MiB\n  \
             eula              eula.contentId                                     html, htm; 2 MiB\n  \
             pac-file          proxyAutoConfigurationPacFile.pacFileId            pac, dat, js or no ending; 2 MiB\n  \
             web-app-icon      webAppForceList.webApps[].webAppIcon.webAppIconId  png, jpg, jpeg, gif; 200 KiB\n\n\
             Keep the ID: the service has no call that shows, lists or deletes a file. It judges the file by its \
             name, so that is sent too, and standard input has none. The file is there at once and not only in the \
             draft, but nobody sees it before \
             a rule with its ID is published.",
        )
}

fn create(program: Program, matches: &ArgMatches) -> Result<(), Error> {
    let globals = Globals::from_matches(matches);
    let tenant = Tenant::for_command(program, &globals)?;
    let output = Output::new(&globals);
    // Clap requires both, and lets only these kinds through.
    let kind = matches.get_one::<String>("kind");
    let kind = kind.map(String::as_str).unwrap_or_default();
    let path = matches.get_one::<PathBuf>("file");
    let file = read(kind, path.map_or("-".as_ref(), PathBuf::as_path))?;
    if matches.get_flag("dry-run") {
        output.status(&format!(
            "dry run: would create one asset of the kind `{kind}`; nothing changed"
        ));
        return Ok(());
    }
    let mut id = None;
    runtime::block_on(|session| async {
        let client = Connection::new(&tenant, session)?.client(Service::Sase)?;
        let assets = PrismaBrowserClient::new(client)?.assets();
        let answer = match kind {
            "background-image" => assets.upload_background_image(&file, None).await,
            "browser-icon" => assets.upload_browser_icon(&file, None).await,
            "company-logo" => assets.upload_company_logo(&file, None).await,
            "eula" => assets.upload_eula(&file, None).await,
            "pac-file" => assets.upload_pac_file(&file, None).await,
            _ => assets.upload_web_app_icon(&file, None).await,
        };
        id = answer?.asset_id().map(str::to_owned);
        Ok(())
    })?;
    let id = id.filter(|id| !id.trim().is_empty()).ok_or_else(|| {
        Error::Operational(
            "the service took the file, but sent no ID for it, so no rule can use it".into(),
        )
    })?;
    output.status(&format!("created one asset of the kind `{kind}`"));
    output.item(&COLUMNS, &json!({"id": id, "kind": kind}))
}

/// The file, if the service would take it. No error names it, because its path can be private.
fn read(kind: &str, path: &Path) -> Result<BinaryFile, Error> {
    let refused = |why: String| Err(Error::Operational(why));
    if path == Path::new("-") {
        return refused(
            "the service judges a file by its name, so standard input cannot be sent; name a file"
                .into(),
        );
    }
    let known = KINDS.iter().find(|(name, ..)| *name == kind);
    let (_, largest, endings) = known.copied().unwrap_or(KINDS[0]);
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    if !endings.iter().any(|one| ending.eq_ignore_ascii_case(one)) {
        let endings = endings.iter().map(|ending| match *ending {
            "" => "none".to_owned(),
            ending => format!("`.{ending}`"),
        });
        return refused(format!(
            "the name of a file of the kind `{kind}` must have one of these endings: {}",
            endings.collect::<Vec<_>>().join(", ")
        ));
    }
    let bytes = read_bytes(path, largest.max(MIB))?;
    if bytes.is_empty() {
        return refused("the file is empty".into());
    }
    if bytes.len() as u64 > largest {
        return refused(format!("the file is larger than {} KiB", largest / KIB));
    }
    let name = path.file_name().and_then(|name| name.to_str());
    let file = BinaryFile::new(bytes);
    file.and_then(|file| file.with_filename(name.unwrap_or_default()))
        .map_err(|_| {
            Error::Operational("the file has a name that cannot be sent; rename it".into())
        })
}
