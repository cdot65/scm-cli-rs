use super::*;

fn application(number: usize, name: &str, kind: &str) -> Value {
    json!({
        "id": id("AP", number), "name": name, "type": kind, "category": "files", "classification": "Sanctioned",
        "tags": [{"id": id("TG", 1), "name": "cargo"}], "urls": ["cargo.example"],
        "metadata": {"createdTime": "2026-01-01T00:00:00Z"},
    })
}

#[test]
fn a_list_passes_its_filters_on() {
    let world = World::new(1);
    let request = page("/applications")
        .query("type", "custom")
        .query("classification", "Sanctioned,Tolerated")
        .query("url", "cargo.example");
    world.expect(
        request,
        200,
        listed(&[application(1, "manifest", "custom")]),
    );
    let run = world.run(
        "applications list --type custom --classification Sanctioned --classification Tolerated \
         --url cargo.example --output json",
        &[],
    );
    let shown = data(&run);
    // In the form that a change takes.
    assert_eq!(shown[0]["tagIDs"], json!([id("TG", 1)]));
    assert_eq!(shown[0]["names"][id("TG", 1)], "cargo");
    assert_eq!(shown[0]["tags"], Value::Null);
    world.done();
}

/// There are tens of thousands of them, so the whole list is never read for one.
#[test]
fn a_name_is_looked_for_by_the_service() {
    let world = World::new(2);
    let found = [
        application(1, "GitHub Pages", "catalog"),
        application(2, "GitHub", "catalog"),
    ];
    let search = one("/applications").query("name", "GitHub");
    world.expect(search.query("limit", "1000").times(2), 200, listed(&found));
    let path = format!("/applications/{}", id("AP", 2));
    world.expect(one(&path), 200, found[1].clone());
    let shown = data(&world.run("applications get GitHub --output json", &[]));
    assert_eq!(shown["id"], id("AP", 2));
    let shown = data(&world.run("applications list --name GitHub --output json", &[]));
    assert_eq!(shown.as_array().map(Vec::len), Some(1));
    world.done();
}

#[test]
fn an_id_never_reads_a_list_without_a_filter() {
    let world = World::new(2);
    let path = format!("/applications/{}", id("AP", 1));
    world.expect(one(&path), 200, application(1, "manifest", "custom"));
    data(&world.run("applications get --output json", &[&id("AP", 1)]));
    let unknown = id("AP", 9);
    world.expect(one(&format!("/applications/{unknown}")), 400, json!({}));
    let list = one("/applications")
        .query("limit", "1000")
        .query("name", &unknown);
    world.expect(list, 200, listed(&[]));
    let error = failure(&world.run("applications get", &[&unknown]), 1);
    assert!(error.contains("there is no application"), "{error}");
    world.done();
}

/// One entry that scm does not understand is no reason to show nothing.
#[test]
fn a_tag_in_another_form_stays_as_it_is() {
    let world = World::new(1);
    let mut other = application(1, "manifest", "custom");
    other["tags"] = json!([id("TG", 1), {"name": "cargo"}]);
    world.expect(page("/applications"), 200, listed(&[other]));
    let shown = data(&world.run("applications list --output json", &[]));
    assert_eq!(shown[0]["tagIDs"], json!([id("TG", 1), {"name": "cargo"}]));
    world.done();
}

#[test]
fn categories_are_a_list_of_names() {
    let world = World::new(2);
    let path = "/applications/categories";
    world.expect(one(path), 200, json!({"data": ["Files", "Ships"]}));
    let shown = data(&world.run("application-categories list --output json", &[]));
    assert_eq!(shown, json!([{"name": "Files"}, {"name": "Ships"}]));
    world.expect(one(path), 200, json!({}));
    let error = failure(&world.run("application-categories list", &[]), 1);
    assert!(error.contains("without its items"), "{error}");
    world.done();
}
