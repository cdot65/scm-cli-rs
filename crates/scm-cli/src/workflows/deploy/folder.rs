//! The folder of `deploy`: which file is for which resource. A file is named like its command, so what
//! `objects addresses export` wrote is `objects/addresses.yaml`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::order::{ORDER, why_left_out};
use crate::error::Error;
use crate::resource::Importer;

const ENDINGS: [&str; 3] = ["yaml", "yml", "json"];

/// How many problems one error has.
const MOST_PROBLEMS: usize = 20;

/// A file that belongs to a resource.
pub(super) struct Source {
    /// As messages and the report name it, from the folder on.
    pub(super) name: String,
    /// Where it is, with every link followed.
    pub(super) path: PathBuf,
    /// The words of the resource after the domain.
    pub(super) resource: &'static str,
    /// Only for rules.
    pub(super) rulebase: Option<&'static str>,
}

/// What a file name after its folder says.
struct Name<'a> {
    resource: &'a str,
    rulebase: Option<&'static str>,
}

impl<'a> Name<'a> {
    fn read(name: &'a str) -> Option<Self> {
        let (rest, ending) = name.rsplit_once('.')?;
        if !ENDINGS.contains(&ending) {
            return None;
        }
        for rulebase in ["pre", "post"] {
            if let Some(resource) = rest
                .strip_suffix(rulebase)
                .and_then(|rest| rest.strip_suffix('.'))
            {
                return Some(Self {
                    resource,
                    rulebase: Some(rulebase),
                });
            }
        }
        Some(Self {
            resource: rest,
            rulebase: None,
        })
    }
}

/// Every file of the folder, in the order in which they go. Fails if one is for no resource, without reading any.
pub(super) fn sources(dir: &Path, importers: &[Importer<'_>]) -> Result<Vec<Source>, Error> {
    // Not its path: that may be something else, given to the wrong flag.
    let unreadable = |error: io::Error| {
        Error::Operational(format!("cannot read the folder of `--dir`: {error}"))
    };
    let root = fs::canonicalize(dir).map_err(unreadable)?;
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for (area, path) in entries(&root).map_err(unreadable)? {
        let place = match inside(&root, &path) {
            Ok(place) => place,
            Err(why) => {
                problems.push(format!("`{area}` {why}"));
                continue;
            }
        };
        if !place.is_dir() {
            problems.push(misplaced(&area, importers));
            continue;
        }
        if let Some(why) = why_left_out(&area) {
            problems.push(format!(
                "`{area}` is not for `deploy`, because {why}; use `import` of its commands, and take it out of the \
                 folder"
            ));
            continue;
        }
        if !ORDER.iter().any(|known| area_of(known) == area) {
            problems.push(format!(
                "`{area}` is no area of `scm firewalls` or `scm sase` with files for `deploy`"
            ));
            continue;
        }
        for (file, path) in entries(&place).map_err(unreadable)? {
            let name = format!("{area}/{file}");
            match source(&root, &area, &file, &path, importers) {
                Ok((path, resource, rulebase)) => found.push(Source {
                    name,
                    path,
                    resource,
                    rulebase,
                }),
                Err(why) => problems.push(format!("`{name}` {why}")),
            }
        }
    }
    found.sort_by_key(|source| {
        let place = ORDER.iter().position(|known| *known == source.resource);
        (place, source.rulebase == Some("post"))
    });
    for two in found.windows(2) {
        if (two[0].resource, two[0].rulebase) == (two[1].resource, two[1].rulebase) {
            problems.push(format!(
                "`{}` and `{}` are for the same resource; put everything into one of them",
                two[0].name, two[1].name
            ));
        }
    }
    refuse(problems)?;
    if found.is_empty() {
        return Err(Error::Operational(
            "the folder of `--dir` has no file; put in one for each resource, such as `objects/addresses.yaml`"
                .into(),
        ));
    }
    Ok(found)
}

/// Fails with all `problems`, if there are any.
pub(super) fn refuse(mut problems: Vec<String>) -> Result<(), Error> {
    if problems.is_empty() {
        return Ok(());
    }
    let more = problems.len().saturating_sub(MOST_PROBLEMS);
    problems.truncate(MOST_PROBLEMS);
    if more > 0 {
        problems.push(format!("and {more} more"));
    }
    Err(Error::Operational(problems.join("; ")))
}

/// What is in a folder, by its name.
fn entries(folder: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.push((name, entry.path()));
    }
    entries.sort();
    Ok(entries)
}

/// Follows a link, but not out of the folder.
fn inside(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let place = fs::canonicalize(path).map_err(|error| format!("cannot be read: {error}"))?;
    if place.starts_with(root) {
        Ok(place)
    } else {
        Err(
            "is a link that leads out of the folder; put the file itself there, or take the link away"
                .into(),
        )
    }
}

type Found = (PathBuf, &'static str, Option<&'static str>);

fn source(
    root: &Path,
    area: &str,
    file: &str,
    path: &Path,
    importers: &[Importer<'_>],
) -> Result<Found, String> {
    let place = inside(root, path)?;
    if !place.is_file() {
        return Err("is not an ordinary file".into());
    }
    let Some(name) = Name::read(file) else {
        return Err("has to end with `.yaml`, `.yml` or `.json`".into());
    };
    let words = format!("{area} {}", name.resource);
    let known = ORDER.iter().find(|known| **known == words);
    let Some((resource, importer)) = known.and_then(|known| {
        let importer = importers.iter().find(|importer| importer.path == *known)?;
        Some((*known, importer))
    }) else {
        return Err(format!(
            "is for no resource with `import`; a file has the name of its command, such as `{}`",
            file_for(example(area), importers)
        ));
    };
    match (importer.takes("rulebase"), name.rulebase) {
        (true, None) => Err(format!(
            "does not say the rulebase; call it `{resource}.pre.yaml` or `{resource}.post.yaml`",
            resource = name.resource
        )),
        (false, Some(_)) => Err("names a rulebase, and these items have none".into()),
        _ => Ok((place, resource, name.rulebase)),
    }
}

fn area_of(resource: &str) -> &str {
    resource.split(' ').next().unwrap_or_default()
}

/// A resource of the area.
fn example(area: &str) -> &'static str {
    let mut known = ORDER.iter().filter(|known| area_of(known) == area);
    known.next().copied().unwrap_or(ORDER[0])
}

fn file_for(resource: &str, importers: &[Importer<'_>]) -> String {
    let mut importers = importers.iter();
    let is_rule = importers.any(|it| it.path == resource && it.takes("rulebase"));
    let rulebase = if is_rule { ".pre" } else { "" };
    format!("{}{rulebase}.yaml", resource.replace(' ', "/"))
}

/// What to do with a file right in the folder, where the folders of prisma-airs-cli had all of theirs.
fn misplaced(name: &str, importers: &[Importer<'_>]) -> String {
    let resource = Name::read(name).and_then(|name| {
        let mut known = ORDER.iter();
        known.find(|known| known.split(' ').nth(1) == Some(name.resource))
    });
    let place = match resource {
        Some(resource) => format!("its place is `{}`", file_for(resource, importers)),
        None => "each file is in the folder of its area, such as `objects/addresses.yaml`".into(),
    };
    format!(
        "`{name}` is right in the folder of `--dir`, and {place}; for a folder of prisma-airs-cli, export again with \
         scm, because its files can have items that a folder only inherits"
    )
}
