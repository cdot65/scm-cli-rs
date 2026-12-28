use super::*;

const PATH: &str = "/v2/api/edm-datasets";

fn dataset(dataset_id: &str) -> Value {
    let field = json!({"id": "1", "name": "badge", "type": "string"});
    json!({
        "id": dataset_id, "name": "staff", "region_name": "Germany", "tenant_id": "1", "index_status": "success",
        "active_fields": [field], "all_fields": [field], "audit_metadata": {"created_at": 1767000000000_i64},
    })
}

#[test]
fn a_list_shows_the_state_of_the_index() {
    let world = World::new(1);
    world.expect(page(PATH, 0), 200, listed(&[dataset(&id(7))]));
    let run = world.run("edm-datasets list --output table", &[]);
    let table = run.stdout_text();
    assert!(
        table.contains("staff") && table.contains("success") && table.contains("Germany"),
        "{table}"
    );
    world.done();
}

/// No tenant had a data set, so nobody has seen the form of its ID.
#[test]
fn an_id_of_any_form_finds_a_data_set() {
    let world = World::new(2);
    let path = |id: &str| format!("{PATH}/{id}");
    world.expect(Expect::get(path(&id(7))), 200, dataset(&id(7)));
    let run = world.run("edm-datasets get --output json", &[&id(7)]);
    assert_eq!(data(&run)["all_fields"][0]["name"], "badge");
    world.expect(page(PATH, 0), 200, listed(&[dataset("4711")]));
    world.expect(Expect::get(path("4711")).times(1), 200, dataset("4711"));
    let run = world.run("edm-datasets get --output json", &["4711"]);
    assert_eq!(data(&run)["name"], "staff");
    world.done();
}

#[test]
fn a_deletion_says_that_scm_cannot_make_it_again() {
    let world = World::new(3);
    let path = format!("{PATH}/{}", id(7));
    world.expect(Expect::get(&path).times(2), 200, dataset(&id(7)));
    let run = world.run("edm-datasets delete --dry-run", &[&id(7)]);
    let status = run.stderr_text();
    assert!(status.contains("cannot make it again"), "{status}");
    world.reply(Expect::delete(&path), Reply::empty(204));
    let run = world.run("edm-datasets delete --force", &[&id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
