use super::*;

#[test]
fn cloud_storage_is_found_by_name() {
    let world = World::new(2);
    let store = json!({
        "id": "st-1", "displayName": "quay store", "type": "microsoft", "status": "connected",
        "microsoft": {"tenantId": "t-1", "clientId": "c-1"},
    });
    let path = "/integrations/cloud-storage";
    world.expect(one(path).times(2), 200, json!({"providers": [store]}));
    let run = world.run("cloud-storage list --output table", &[]);
    assert!(
        run.stdout_text().contains("connected"),
        "{}",
        run.stderr_text()
    );
    world.expect(one(&format!("{path}/st-1")), 200, store.clone());
    let shown = data(&world.run("cloud-storage get --output json", &["quay store"]));
    assert_eq!(shown, store);
    world.done();
}

/// The service returns no secret as far as the vendor says. If it does, nothing shows it.
#[test]
fn a_secret_in_an_answer_is_hidden() {
    let world = World::new(1);
    let store = json!({
        "id": "st-1", "displayName": "quay store", "type": "google", "status": "connected",
        "google": {"emailAddress": "a@quay.example", "serviceAccountKey": "hush-99aa77bb"},
        "microsoft": {"clientSecret": "hush-11cc22dd"},
    });
    world.expect(
        one("/integrations/cloud-storage"),
        200,
        json!({"providers": [store]}),
    );
    let run = world.run("cloud-storage list --output json", &[]);
    data(&run);
    assert!(!run.stdout_text().contains("hush"), "{}", run.stdout_text());
    world.done();
}

#[test]
fn an_idp_application_sync_is_found_by_id() {
    let world = World::new(1);
    let sync = json!({
        "id": id("IP", 1), "displayName": "harbour directory", "type": "entraId", "status": "connected",
        "entraId": {"tenantId": "t-1", "clientId": "c-1"},
    });
    let path = "/integrations/idp-application-sync";
    world.expect(one(path), 200, json!({"providers": [sync]}));
    world.expect(one(&format!("{path}/{}", id("IP", 1))), 200, sync.clone());
    let shown = data(&world.run("idp-application-sync get --output json", &[&id("IP", 1)]));
    assert_eq!(shown, sync);
    world.done();
}

#[test]
fn a_list_without_its_items_is_no_empty_one() {
    for (resource, path) in [
        ("cloud-storage", "/integrations/cloud-storage"),
        ("idp-application-sync", "/integrations/idp-application-sync"),
    ] {
        let world = World::new(1);
        world.expect(one(path), 200, json!({}));
        let error = failure(&world.run(&format!("{resource} list"), &[]), 1);
        assert!(error.contains("without its items"), "{error}");
        world.done();
    }
}
