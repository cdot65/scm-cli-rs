//! What is below a folder, and so may be reached by what changes in it.

use std::collections::BTreeSet;

use serde_json::Value;

use super::jobs::MOST_NAMED;
use super::setup::is_firewall;

/// A folder as the service has it, and what a change in it may reach. Two that are equal reach the same.
#[derive(PartialEq)]
pub(super) struct Reached {
    name: String,
    id: String,
    below: BTreeSet<Entry>,
}

/// A folder or firewall below a folder.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    name: String,
    /// Empty if the service gave none.
    id: String,
    is_firewall: bool,
}

impl Reached {
    /// `all` is the whole list of folders. `folder` can say more than its entry there.
    pub(super) fn new(all: &[Value], folder: &Value) -> Self {
        Self {
            name: text(folder, "name").into(),
            id: text(folder, "id").into(),
            below: below(all, folder),
        }
    }

    pub(super) fn line(&self) -> String {
        let folders = self.below.iter().filter(|entry| !entry.is_firewall);
        let folders: Vec<&str> = folders.map(|entry| entry.name.as_str()).collect();
        let count = |count: usize, one: &str| match count {
            0 => format!("no {one}"),
            1 => format!("1 {one}"),
            more => format!("{more} {one}s"),
        };
        let named = folders[..folders.len().min(MOST_NAMED)].join(", ");
        let named = match folders.len().saturating_sub(MOST_NAMED) {
            0 if folders.is_empty() => String::new(),
            0 => format!(" ({named})"),
            more => format!(" ({named} and {more} more)"),
        };
        format!(
            "folder {}, with {}{named} and {} below it",
            self.name,
            count(folders.len(), "folder"),
            count(self.below.len() - folders.len(), "firewall")
        )
    }
}

/// The folders and firewalls below the folder at any depth, from the parents in the list and from what the service has
/// in each folder.
fn below(all: &[Value], top: &Value) -> BTreeSet<Entry> {
    let name = text(top, "name");
    // Each entry as often as the service has it: one place may say less of it than another.
    let mut places: Vec<&Value> = Vec::new();
    let mut open = vec![top];
    open.extend(all.iter().filter(|it| text(it, "name") == name));
    while let Some(folder) = open.pop() {
        let parent = text(folder, "name");
        let in_list = all.iter().filter(|entry| text(entry, "parent") == parent);
        let children = folder["children"].as_array().into_iter().flatten();
        for entry in in_list.chain(children) {
            // Its own name would be a circle.
            if text(entry, "name") == name {
                continue;
            }
            let more = all.iter().filter(|other| is_same(other, entry));
            for place in more.chain([entry]) {
                if !places.iter().any(|known| std::ptr::eq(*known, place)) {
                    places.push(place);
                    open.push(place);
                }
            }
        }
    }
    // Those with an ID first, because one without can be the same as one of them.
    places.sort_by_key(|place| text(place, "id").is_empty());
    let mut found: Vec<(&Value, bool)> = Vec::new();
    for place in places {
        let is_firewall = is_firewall(place);
        let mut same: Vec<_> = found
            .iter_mut()
            .filter(|(known, _)| is_same(known, place))
            .collect();
        if same.is_empty() {
            found.push((place, is_firewall));
        } else if is_firewall && same.iter().all(|(_, known)| !known) {
            same[0].1 = true;
        }
    }
    let entries = found.into_iter().map(|(place, is_firewall)| Entry {
        name: text(place, "name").into(),
        id: text(place, "id").into(),
        is_firewall,
    });
    entries.collect()
}

/// Whether two places name the same folder or firewall: by the ID, or by the name if one has no ID.
fn is_same(one: &Value, other: &Value) -> bool {
    let (id, other_id) = (text(one, "id"), text(other, "id"));
    if id.is_empty() || other_id.is_empty() {
        text(one, "name") == text(other, "name")
    } else {
        id == other_id
    }
}

fn text<'a>(item: &'a Value, field: &str) -> &'a str {
    item[field].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_below_counts_once_at_any_depth_and_ends_in_a_circle() {
        let folder = |name: &str, parent: &str| json!({ "name": name, "parent": parent, "type": "container" });
        let firewall = |name: &str| json!({ "name": name, "type": "on-prem" });
        let mut top = folder("Texas", "Austin");
        // Only the folder itself says what these are, and one is in the list too.
        top["children"] = json!([
            firewall("fw-1"),
            {"name": "Dallas", "children": [firewall("fw-2")]},
            folder("Austin", "Texas"),
        ]);
        let all = [
            top,
            folder("Austin", "Texas"),
            folder("South", "Austin"),
            folder("Ohio", "All"),
            json!({ "name": "fw-3", "parent": "South", "serial_number": "000000000003" }),
        ];
        let line = |name: &str| Reached::new(&all, &json!({ "name": name })).line();
        assert_eq!(
            line("Texas"),
            "folder Texas, with 3 folders (Austin, Dallas, South) and 3 firewalls below it"
        );
        assert_eq!(
            line("Ohio"),
            "folder Ohio, with no folder and no firewall below it"
        );
    }

    #[test]
    fn entries_of_one_name_and_all_that_the_service_says_of_one_count() {
        let line =
            |all: Vec<Value>| Reached::new(&all, &json!({ "id": "1", "name": "Texas" })).line();
        let texas = json!({ "id": "1", "name": "Texas", "parent": "All", "type": "container" });
        let dallas = json!({ "id": "3", "name": "Dallas", "parent": "Texas", "type": "container" });
        let same_name =
            json!({ "id": "4", "name": "Dallas", "parent": "Texas", "type": "on-prem" });
        let plano = json!({ "id": "5", "name": "Plano", "parent": "Dallas", "type": "on-prem" });
        assert_eq!(
            line(vec![texas.clone(), dallas, same_name, plano]),
            "folder Texas, with 1 folder (Dallas) and 2 firewalls below it"
        );

        // The list has Austin too, and says less of it.
        let mut top = texas;
        top["children"] = json!([
            {"name": "Austin", "children": [{"name": "fw-2", "type": "on-prem"}]},
        ]);
        let austin = json!({ "id": "6", "name": "Austin", "parent": "Texas", "type": "container" });
        assert_eq!(
            line(vec![top, austin]),
            "folder Texas, with 1 folder (Austin) and 1 firewall below it"
        );
    }
}
