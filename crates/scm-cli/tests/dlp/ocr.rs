use super::*;

const PATH: &str = "/v2/api/ocr";

fn service(name: &str, state: &str) -> Value {
    json!({
        "service_name": name, "ocr_enablement": state, "ocr_enablement_banner": false,
        "audit_metadata": {"created_at": 1, "updated_at": 2},
    })
}

/// A bare list, as a real tenant answered.
fn services(ngfw: &str) -> Value {
    json!([
        service("airs", "ENABLED"),
        service("email-dlp", "DISABLED"),
        service("ngfw", ngfw)
    ])
}

fn sent(state: &str) -> Expect {
    Expect::put(PATH).json(json!({"target_service_name": "ngfw", "ocr_enablement": state}))
}

#[test]
fn a_service_is_found_in_the_list() {
    let world = World::new(3);
    world.expect(Expect::get(PATH).times(3), 200, services("DISABLED"));
    let run = world.run("ocr list --output json", &[]);
    assert_eq!(data(&run).as_array().map(Vec::len), Some(3));
    let run = world.run("ocr get --output json", &["airs"]);
    assert_eq!(data(&run)["ocr_enablement"], "ENABLED");
    let error = failure(&world.run("ocr get", &["my-typo"]), 1);
    assert!(!error.contains("my-typo"), "{error}");
    world.done();
}

#[test]
fn a_change_is_read_again_from_the_list() {
    let world = World::new(1);
    world.expect(Expect::get(PATH), 200, services("DISABLED"));
    world.reply(sent("ENABLED"), Reply::empty(204));
    world.expect(Expect::get(PATH), 200, services("ENABLED"));
    let words = "ocr update --enablement ENABLED --force --output json";
    assert_eq!(
        data(&world.run(words, &["ngfw"]))["ocr_enablement"],
        "ENABLED"
    );
    world.done();
}

#[test]
fn a_change_that_did_not_happen_is_a_failure() {
    let world = World::new(1);
    world.expect(Expect::get(PATH).times(2), 200, services("DISABLED"));
    world.reply(sent("ENABLED"), Reply::empty(204));
    let words = "ocr update --enablement ENABLED --force";
    let error = failure(&world.run(words, &["ngfw"]), 1);
    assert!(error.contains("`ocr_enablement`"), "{error}");
    world.done();
}

#[test]
fn a_change_asks() {
    let world = World::new(2);
    world.expect(Expect::get(PATH).times(2), 200, services("DISABLED"));
    let error = failure(&world.run("ocr update --enablement ENABLED", &["ngfw"]), 1);
    assert!(error.contains("--force"), "{error}");
    let words = "ocr update --enablement ENABLED --dry-run --output json";
    assert_eq!(
        data(&world.run(words, &["ngfw"]))["ocr_enablement"],
        "ENABLED"
    );
    world.done();
}

#[test]
fn a_service_that_no_change_takes_is_refused() {
    for more in ["--force", "--dry-run"] {
        let world = World::new(1);
        world.expect(Expect::get(PATH), 200, services("DISABLED"));
        let error = failure(
            &world.run("ocr update --enablement DISABLED", &[more, "airs"]),
            1,
        );
        assert!(error.contains("no change for this service"), "{error}");
        world.done();
    }
}

/// One object is what the vendor documents, and no list of all services.
#[test]
fn an_answer_that_is_no_list_is_an_error() {
    let world = World::new(1);
    world.expect(Expect::get(PATH), 200, service("ngfw", "ENABLED"));
    failure(&world.run("ocr list", &[]), 1);
    world.done();
}

#[test]
fn a_refusal_says_what_it_can_mean() {
    // The SDK signs in once more, in case the token was too old.
    let world = World::new(2);
    world.expect(Expect::get(PATH).times(2), 403, json!({}));
    let error = failure(&world.run("ocr list", &[]), 1);
    let said = "Enterprise DLP may not be licensed";
    assert!(error.contains(said), "{error}");
    world.done();
}
