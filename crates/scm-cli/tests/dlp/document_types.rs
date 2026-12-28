use super::*;

const PATH: &str = "/v2/api/document-types";

fn path(number: usize) -> String {
    format!("{PATH}/{}", id(number))
}

fn document_type(number: usize) -> Value {
    json!({
        "id": id(number), "name": "blueprints", "description": null, "category": "Confidential", "type": "custom",
        "detection_technique": "document_fingerprint", "status": "inProgress", "metadata": null, "version": 1,
        "supported_confidence_levels": ["high", "low"], "license_type": null,
        "audit_metadata": {"created_at": 1767000000000_i64, "created_by": null},
    })
}

/// The form of an upload: its metadata, and then the name of each part, that of its file, and what is in it.
fn form(metadata: &Value, parts: &[(&str, &str, &str)]) -> Expect {
    let edge = "scm-cli-form";
    let mut body = format!(
        "--{edge}\r\nContent-Disposition: form-data; name=\"json\"; filename=\"metadata.json\"\r\n\
         Content-Type: application/json\r\n\r\n{metadata}\r\n"
    );
    for (name, file_name, text) in parts {
        body += &format!(
            "--{edge}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{file_name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n{text}\r\n"
        );
    }
    let kind = format!("multipart/form-data; boundary={edge}");
    let body = format!("{body}--{edge}--\r\n");
    Expect::post(PATH).header("content-type", kind).bytes(body)
}

#[test]
fn a_list_can_leave_out_the_ones_of_the_vendor() {
    let world = World::new(1);
    let mut predefined = document_type(2);
    predefined["type"] = "predefined".into();
    world.expect(page(PATH, 0), 200, listed(&[document_type(1), predefined]));
    let run = world.run("document-types list --type custom --output json", &[]);
    assert_eq!(data(&run).as_array().map(Vec::len), Some(1));
    world.done();
}

#[test]
fn a_new_type_is_an_upload_of_its_sample() {
    let world = World::new(1);
    let sample = world.file("plan.pdf", "the plan");
    let metadata = json!({
        "name": "blueprints", "category": "Confidential", "detection_technique": "document_fingerprint",
        "original_file_name": "plan.pdf",
    });
    world.expect(
        form(&metadata, &[("file", "plan.pdf", "the plan")]),
        200,
        json!({"id": id(7)}),
    );
    world.expect(Expect::get(path(7)), 200, document_type(7));
    let words = "document-types create --name blueprints --category Confidential --technique document_fingerprint \
                 --output json --sample-file";
    let run = world.run(words, &[&sample]);
    assert_eq!(data(&run)["status"], "inProgress");
    let status = run.stderr_text();
    assert!(status.contains("`get` shows the status"), "{status}");
    world.done();
}

#[test]
fn a_classifier_gets_the_files_to_learn_from() {
    let world = World::new(2);
    let positive = world.file("yes.zip", "yes");
    let negative = world.file("no.zip", "no");
    let metadata = json!({
        "name": "blueprints", "category": "Confidential", "detection_technique": "trainable_classifier",
        "original_file_name": "yes.zip",
    });
    let parts = [("positive", "yes.zip", "yes"), ("negative", "no.zip", "no")];
    let mut made = document_type(7);
    made["detection_technique"] = "trainable_classifier".into();
    made["status"] = "failed".into();
    world.expect(form(&metadata, &parts), 200, made.clone());
    world.expect(Expect::get(path(7)).times(2), 200, made);
    let definition = json!({
        "name": "blueprints", "category": "Confidential", "detection_technique": "trainable_classifier",
        "positive_file": positive, "negative_file": negative,
    });
    let file = world.file("type.json", &definition.to_string());
    let run = world.run("document-types create --file", &[&file]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(run.stdout_text().contains("failed"), "{status}");
    let run = world.run("document-types get", &[&id(7)]);
    let status = run.stderr_text();
    assert!(status.contains("failed to learn"), "{status}");
    world.done();
}

#[test]
fn a_dry_run_names_the_sample_and_shows_nothing_of_it() {
    let world = World::new(0);
    let sample = world.file("plan.pdf", "the secret plan");
    let words = "document-types create --name blueprints --category Confidential --technique document_fingerprint \
                 --output json --dry-run --sample-file";
    let run = world.run(words, &[&sample]);
    assert_eq!(data(&run)["sample_file"], *sample);
    assert!(!run.stdout_text().contains("secret plan"));
    world.done();
}

#[test]
fn what_cannot_be_uploaded_is_refused_before_a_request() {
    for (technique, flag, said) in [
        ("document_fingerprint", "", "needs `--sample-file`"),
        (
            "document_fingerprint",
            "--positive-file",
            "needs `--sample-file`",
        ),
        ("trainable_classifier", "", "needs `--positive-file`"),
        (
            "trainable_classifier",
            "--negative-file",
            "needs `--positive-file`",
        ),
    ] {
        let world = World::new(0);
        let file = world.file("plan.pdf", "plan");
        let words =
            "document-types create --dry-run --name blueprints --category Confidential --technique";
        let more = [technique, flag, &file];
        let more = if flag.is_empty() { &more[..1] } else { &more };
        let error = failure(&world.run(words, more), 1);
        assert!(error.contains(said), "{error}");
        world.done();
    }
    let world = World::new(0);
    let large = world.file("large.pdf", &"x".repeat(8 << 20));
    let missing = format!("{large}.not");
    let folder = world.sandbox.home().to_string_lossy().into_owned();
    for (sample, said) in [
        (&large, "8 MiB"),
        (&missing, "`sample_file`"),
        (&folder, "`sample_file`"),
    ] {
        let words = "document-types create --dry-run --name blueprints --category Confidential \
                     --technique document_fingerprint --sample-file";
        let error = failure(&world.run(words, &[sample]), 1);
        assert!(error.contains(said), "{error}");
    }
    world.done();
}

#[test]
fn a_type_can_be_deleted_and_not_changed() {
    let world = World::new(2);
    failure(
        &world.run("document-types update --description x", &[&id(7)]),
        2,
    );
    world.expect(Expect::get(path(7)), 200, document_type(7));
    world.reply(Expect::delete(path(7)), Reply::empty(204));
    let run = world.run("document-types delete --force", &[&id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    world.done();

    let world = World::new(1);
    let mut predefined = document_type(7);
    predefined["type"] = "predefined".into();
    world.expect(Expect::get(path(7)), 200, predefined);
    let error = failure(&world.run("document-types delete --force", &[&id(7)]), 1);
    assert!(error.contains("one of Palo Alto Networks"), "{error}");
    world.done();
}
