use super::*;

const PATH: &str = "/v2/api/dictionaries";
const PRIVATE: &str = "bluebird-merger";

fn path(number: usize) -> String {
    format!("{PATH}/{}", id(number))
}

/// As the list has it, without the keywords.
fn short(number: usize) -> Value {
    json!({
        "id": id(number), "name": format!("projects {number:03}"), "type": "custom", "category": "Confidential",
        "description": "Projects", "region_name": "United States", "is_case_sensitive": false, "keywords": null,
        "dictionary_metadata": {
            "number_of_keywords": 2, "original_file_name": "projects.csv", "original_file_size_in_byte": 20,
        },
        "tags": {"team": ["legal"]}, "is_parent_managed": false,
    })
}

fn whole(number: usize) -> Value {
    let mut item = short(number);
    item["keywords"] = json!([PRIVATE, "greenfinch"]);
    item
}

fn get(number: usize) -> Expect {
    Expect::get(path(number)).query("keywords", "true")
}

/// The two parts of an upload. A program sends one form, so its boundary is always the first one of the SDK.
fn form(expect: Expect, metadata: &Value, file_name: &str, keywords: &str) -> Expect {
    let edge = "scm-sdk-0000000000000000";
    let body = format!(
        "--{edge}\r\nContent-Disposition: form-data; name=\"json\"; filename=\"metadata.json\"\r\n\
         Content-Type: application/json\r\n\r\n{metadata}\r\n\
         --{edge}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\
         Content-Type: text/plain\r\n\r\n{keywords}\r\n--{edge}--\r\n"
    );
    expect
        .header(
            "content-type",
            format!("multipart/form-data; boundary={edge}"),
        )
        .bytes(body)
}

fn metadata(file_name: &str) -> Value {
    json!({
        "category": "Confidential", "name": "projects 007", "original_file_name": file_name,
        "region_name": "United States", "description": "Projects", "is_case_sensitive": false,
    })
}

// The list.

fn pages(world: &World, total: &Value, name: &str, keep: bool) {
    for (number, range) in [(0, 0..50), (1, 50..100), (2, 100..120)] {
        let items: Vec<Value> = range.map(short).collect();
        let mut answer = json!({"content": items, "size": 50});
        answer[name] = total.clone();
        world.expect(page(PATH, number), 200, answer);
        if !keep {
            return;
        }
    }
}

#[test]
fn a_list_reads_every_page_and_takes_both_spellings_of_the_total() {
    for name in ["total_elements", "totalElements"] {
        let world = World::new(1);
        pages(&world, &json!(120), name, true);
        let run = world.run("dictionaries list --all --output json", &[]);
        assert_eq!(data(&run).as_array().map(Vec::len), Some(120));
        world.done();
    }
}

#[test]
fn a_list_that_may_not_be_whole_is_an_error() {
    // No total at all.
    let world = World::new(1);
    pages(&world, &Value::Null, "total_elements", false);
    let error = failure(&world.run("dictionaries list --all", &[]), 1);
    assert!(
        error.contains("nobody knows whether the list is complete"),
        "{error}"
    );
    world.done();

    // More than there are.
    let world = World::new(1);
    pages(&world, &json!(121), "total_elements", true);
    world.expect(
        page(PATH, 3),
        200,
        json!({"content": [], "total_elements": 121}),
    );
    failure(&world.run("dictionaries list --all", &[]), 1);
    world.done();

    // The same page twice.
    let world = World::new(1);
    let items: Vec<Value> = (0..50).map(short).collect();
    let answer = json!({"content": items, "total_elements": 120});
    world.expect(page(PATH, 0), 200, answer.clone());
    world.expect(page(PATH, 1), 200, answer);
    failure(&world.run("dictionaries list --all", &[]), 1);
    world.done();
}

// The keywords.

#[test]
fn the_keywords_are_only_in_json() {
    let world = World::new(3);
    world.expect(get(7).times(3), 200, whole(7));
    for format in ["pretty", "table"] {
        let run = world.run("dictionaries get --debug --output", &[format, &id(7)]);
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        assert!(shown.contains("projects 007"), "{shown}");
        assert!(!shown.contains(PRIVATE), "{shown}");
        assert!(!run.stderr_text().contains(PRIVATE));
    }
    let run = world.run("dictionaries get --debug --output json", &[&id(7)]);
    assert_eq!(data(&run)["keywords"][0], PRIVATE);
    assert!(!world.traced().contains(PRIVATE));
    world.done();
}

#[test]
fn a_new_dictionary_is_an_upload() {
    let world = World::new(1);
    let file = world.file("list.txt", &format!("\u{feff}{PRIVATE}\r\n\ngreenfinch"));
    let metadata = json!({
        "category": "Confidential", "name": "projects 007", "original_file_name": "keywords.txt",
        "region_name": "United States",
    });
    let expect = form(
        Expect::post(PATH),
        &metadata,
        "keywords.txt",
        &format!("{PRIVATE}\ngreenfinch\n"),
    );
    world.expect(expect, 200, short(7));
    world.expect(get(7), 200, whole(7));
    let words = "dictionaries create --category Confidential --keywords-file";
    let more = [
        &file[..],
        "--name",
        "projects 007",
        "--region-name",
        "United States",
    ];
    let run = world.run(words, &more);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("2 keywords"), "{status}");
    assert!(!status.contains(PRIVATE) && !run.stdout_text().contains(PRIVATE));

    let run = world.run(words, &[&more[..], &["--dry-run"]].concat());
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("2 keywords"), "{status}");
    assert!(!status.contains(PRIVATE) && !run.stdout_text().contains(PRIVATE));
    world.done();
}

#[test]
fn keywords_that_would_get_lost_or_split_are_refused() {
    let base = "name: birds\ncategory: Legal\nregion_name: United States\nkeywords: ";
    for (keywords, said) in [
        ("[\"a\\nbluebird\"]", "line break"),
        ("[12]", "only texts"),
        ("[' ']", "empty text"),
        ("bluebird", "a list"),
    ] {
        let world = World::new(0);
        let file = world.file("birds.yaml", &format!("{base}{keywords}\n"));
        let error = failure(
            &world.run("dictionaries create --dry-run --file", &[&file]),
            1,
        );
        assert!(error.contains(said), "{error}");
        assert!(!error.contains("bluebird"), "{error}");
        world.done();
    }
    let world = World::new(0);
    let file = world.file("birds.CSV", "bluebird\n");
    let words = "dictionaries update --dry-run --keywords-file";
    let run = world.run(words, &[&file, &id(7)]);
    let error = failure(&run, 1);
    assert!(error.contains("CSV"), "{error}");
    world.done();
}

/// The PATCH cannot touch the keywords.
#[test]
fn a_change_without_keywords_uploads_nothing() {
    let world = World::new(1);
    let mut after = whole(7);
    after["description"] = "All projects".into();
    world.expect(get(7), 200, whole(7));
    let body = json!({
        "description": "All projects", "name": "projects 007", "category": "Confidential",
        "original_file_name": "projects.csv",
    });
    let expect = Expect::patch(path(7))
        .header("content-type", "application/merge-patch+json")
        .json(body);
    world.expect(expect, 200, after.clone());
    world.expect(get(7), 200, after);
    let words = "dictionaries update --description";
    let run = world.run(words, &["All projects", &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The service can answer the upload with nothing, so the dictionary is read again.
#[test]
fn new_keywords_are_an_upload_of_everything() {
    let world = World::new(1);
    let file = world.file("list.txt", "greenfinch\nredstart\n");
    let mut after = whole(7);
    after["keywords"] = json!(["redstart", "greenfinch"]);
    world.expect(get(7), 200, whole(7));
    let expect = form(
        Expect::put(path(7)),
        &metadata("projects.txt"),
        "projects.txt",
        "greenfinch\nredstart\n",
    );
    world.reply(expect, Reply::empty(204));
    world.expect(get(7), 200, after);
    let words = "dictionaries update --keywords-file";
    let run = world.run(words, &[&file, &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn an_upload_that_clears_the_tags_is_a_failure() {
    let world = World::new(1);
    let file = world.file("list.txt", "redstart\n");
    let mut after = whole(7);
    after["keywords"] = json!(["redstart"]);
    after["tags"] = Value::Null;
    world.expect(get(7), 200, whole(7));
    world.reply(Expect::put(path(7)).any_body(), Reply::empty(204));
    world.expect(get(7), 200, after);
    let words = "dictionaries update --keywords-file";
    let error = failure(&world.run(words, &[&file, &id(7)]), 1);
    assert!(error.contains("`tags`"), "{error}");
    world.done();
}

fn count(mut item: Value, number: usize) -> Value {
    item["dictionary_metadata"]["number_of_keywords"] = number.into();
    item
}

/// `tags` cannot be sent, so a definition need not have them, and the dictionary has to keep them all the same.
#[test]
fn a_replacement_without_tags_has_to_keep_them() {
    let mut definition = metadata("projects.txt");
    definition["keywords"] = json!(["redstart"]);
    definition["original_file_name"].take();
    for (tags, code) in [(json!({"team": ["legal"]}), 0), (Value::Null, 1)] {
        let world = World::new(1);
        let file = world.file("projects.json", &definition.to_string());
        let mut after = count(whole(7), 1);
        after["keywords"] = json!(["redstart"]);
        after["tags"] = tags;
        world.expect(get(7), 200, whole(7));
        let expect = form(
            Expect::put(path(7)),
            &metadata("projects.txt"),
            "projects.txt",
            "redstart\n",
        );
        world.reply(expect, Reply::empty(204));
        world.expect(get(7), 200, after);
        let run = world.run("dictionaries replace --file", &[&file, &id(7)]);
        let status = run.stderr_text();
        assert_eq!(run.code(), Some(code), "{status}");
        assert_eq!(status.contains("`tags`"), code == 1, "{status}");
        assert!(status.contains("goes from 2 to 1"), "{status}");
        world.done();
    }
}

#[test]
fn the_same_keywords_in_another_order_are_no_change() {
    let world = World::new(1);
    let file = world.file("list.txt", &format!("greenfinch\n{PRIVATE}\ngreenfinch\n"));
    world.expect(get(7), 200, whole(7));
    let words = "dictionaries update --keywords-file";
    let run = world.run(words, &[&file, &id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("no change needed"), "{status}");
    world.done();
}

/// The dictionary has more keywords than the service sent, so the list of the user is a change although it has just
/// what was read.
#[test]
fn keywords_that_were_not_read_are_never_taken_for_equal() {
    let world = World::new(3);
    let list = format!("{PRIVATE}\ngreenfinch\n");
    let file = world.file("list.txt", &list);
    let partial = count(whole(7), 5);
    world.expect(get(7), 200, partial.clone());
    let expect = form(
        Expect::put(path(7)),
        &metadata("projects.txt"),
        "projects.txt",
        &list,
    );
    world.reply(expect, Reply::empty(204));
    world.expect(get(7), 200, whole(7));
    let words = "dictionaries update --keywords-file";
    let run = world.run(words, &[&file, &id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("goes from 5 to 2"), "{status}");

    // `get` says that it is not whole, and so does a replacement with what it showed.
    world.expect(get(7).times(2), 200, partial);
    let run = world.run("dictionaries get --output json", &[&id(7)]);
    assert_eq!(data(&run)["keywords"][0], PRIVATE);
    let status = run.stderr_text();
    assert!(status.contains("not the whole list"), "{status}");
    assert!(
        status.contains("2 keywords") && status.contains("has 5"),
        "{status}"
    );
    assert!(!status.contains(PRIVATE), "{status}");
    let file = world.file("projects.json", &run.stdout_text());
    let words = "dictionaries replace --dry-run --file";
    let run = world.run(words, &[&file, &id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(status.contains("goes from 5 to 2"), "{status}");
    world.done();
}

#[test]
fn a_file_name_that_cannot_be_sent_is_replaced() {
    let world = World::new(1);
    let file = world.file("list.txt", "redstart\n");
    let mut item = whole(7);
    item["dictionary_metadata"]["original_file_name"] = "a\"b.csv".into();
    let mut after = count(item.clone(), 1);
    after["keywords"] = json!(["redstart"]);
    world.expect(get(7), 200, item);
    let expect = form(
        Expect::put(path(7)),
        &metadata("keywords.txt"),
        "keywords.txt",
        "redstart\n",
    );
    world.reply(expect, Reply::empty(204));
    world.expect(get(7), 200, after);
    let words = "dictionaries update --keywords-file";
    let run = world.run(words, &[&file, &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

#[test]
fn what_is_too_large_is_refused_before_it_is_sent() {
    let words = "dictionaries create --dry-run --category Legal --region-name x --name birds --keywords-file";
    let long = "x".repeat(8 << 20);
    let many: String = (0..=399_000).map(|number| format!("{number}\n")).collect();
    for (text, said) in [(long, "up to 8 MiB"), (many, "has 399001 texts")] {
        let world = World::new(0);
        let file = world.file("list.txt", &text);
        let error = failure(&world.run(words, &[&file]), 1);
        assert!(error.contains(said), "{error}");
        world.done();
    }
}

/// The most keywords that `scm` uploads, in an answer of more than the 8 MiB that the SDK reads by itself.
#[test]
fn a_dictionary_as_large_as_scm_makes_one_can_be_read() {
    let world = World::new(1);
    let mut item = count(whole(7), 399_000);
    let keywords = (0..399_000).map(|number| format!("keyword number {number:09}"));
    item["keywords"] = keywords.collect();
    assert!(item.to_string().len() > 8 << 20);
    world.expect(get(7), 200, item);
    let run = world.run("dictionaries get --output table", &[&id(7)]);
    let status = run.stderr_text();
    assert_eq!(run.code(), Some(0), "{status}");
    assert!(!status.contains("not the whole list"), "{status}");
    assert!(run.stdout_text().contains("399000"));
    world.done();
}

/// Without the name of a file the PATCH is impossible, and then the keywords have to go back.
#[test]
fn keywords_go_back_only_if_all_of_them_were_read() {
    let mut unnamed = whole(7);
    unnamed["dictionary_metadata"]["original_file_name"] = "".into();
    let world = World::new(1);
    let mut after = unnamed.clone();
    after["description"] = "All projects".into();
    let mut sent = metadata("keywords.txt");
    sent["description"] = "All projects".into();
    world.expect(get(7), 200, unnamed.clone());
    let keywords = format!("{PRIVATE}\ngreenfinch\n");
    let expect = form(Expect::put(path(7)), &sent, "keywords.txt", &keywords);
    world.reply(expect, Reply::empty(204));
    world.expect(get(7), 200, after);
    let words = "dictionaries update --description";
    let run = world.run(words, &["All projects", &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();

    unnamed["dictionary_metadata"]["number_of_keywords"] = 3.into();
    let world = World::new(1);
    world.expect(get(7), 200, unnamed);
    let error = failure(&world.run(words, &["All projects", &id(7)]), 1);
    assert!(error.contains("nothing changed"), "{error}");
    assert!(error.contains("2 keywords"), "{error}");
    assert!(!error.contains(PRIVATE), "{error}");
    world.done();
}

#[test]
fn a_dictionary_of_somebody_else_is_never_changed() {
    let mut predefined = whole(7);
    predefined["type"] = "predefined".into();
    for words in [
        "dictionaries update --description x --dry-run",
        "dictionaries delete --force",
    ] {
        let world = World::new(1);
        world.expect(get(7), 200, predefined.clone());
        let error = failure(&world.run(words, &[&id(7)]), 1);
        assert!(error.contains("one of Palo Alto Networks"), "{error}");
        world.done();
    }
}

// Files.

#[test]
fn an_export_has_the_keywords_and_import_takes_it() {
    let world = World::new(2);
    let mut predefined = short(9);
    predefined["type"] = "predefined".into();
    world.expect(page(PATH, 0).times(2), 200, listed(&[short(7), predefined]));
    world.expect(get(7).times(2), 200, whole(7));
    let run = world.run("dictionaries export", &[]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stdout_text().contains(PRIVATE));
    assert!(run.stderr_text().contains("left out 1 dictionary"));
    let file = world.file("dictionaries.yaml", &run.stdout_text());
    let run = world.run("dictionaries import --output json --file", &[&file]);
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

#[test]
fn an_export_without_all_keywords_is_none() {
    let world = World::new(1);
    let mut item = whole(7);
    item["dictionary_metadata"]["number_of_keywords"] = 5.into();
    world.expect(page(PATH, 0), 200, listed(&[short(7)]));
    world.expect(get(7), 200, item);
    let error = failure(&world.run("dictionaries export", &[]), 1);
    assert!(error.contains("nothing was exported"), "{error}");
    assert!(error.contains("projects 007"), "{error}");
    assert!(!error.contains("--keywords-file"), "{error}");
    world.done();
}

#[test]
fn a_refused_upload_names_the_region() {
    let world = World::new(1);
    let file = world.file("list.txt", "redstart\n");
    world.expect(Expect::post(PATH).any_body(), 415, json!({}));
    let words =
        "dictionaries create --category Legal --region-name us --name birds --keywords-file";
    let error = failure(&world.run(words, &[&file]), 1);
    assert!(error.contains("`United States`"), "{error}");
    world.done();
}

/// It did not send one.
#[test]
fn a_refused_change_of_the_description_does_not_name_the_region() {
    let world = World::new(1);
    world.expect(get(7), 200, whole(7));
    world.expect(Expect::patch(path(7)).any_body(), 400, json!({}));
    let words = "dictionaries update --description x";
    let error = failure(&world.run(words, &[&id(7)]), 1);
    assert!(error.contains("HTTP 400"), "{error}");
    assert!(!error.contains("region"), "{error}");
    world.done();
}

/// The service keeps the old name and still answers with success.
#[test]
fn another_name_is_refused_before_anything_is_sent() {
    let world = World::new(1);
    let mut definition = whole(7);
    definition["name"] = "other".into();
    let file = world.file("dictionary.json", &definition.to_string());
    world.expect(get(7), 200, whole(7));
    let error = failure(
        &world.run("dictionaries replace --file", &[&file, &id(7)]),
        1,
    );
    assert!(error.contains("name"), "{error}");
    failure(&world.run("dictionaries update --name other", &[&id(7)]), 2);
    world.done();
}

/// Without a word on it, the service puts false in the place of true.
#[test]
fn a_replacement_that_does_not_say_whether_capital_letters_matter_says_no() {
    let world = World::new(1);
    let mut before = whole(7);
    before["is_case_sensitive"] = true.into();
    let mut after = whole(7);
    after["is_case_sensitive"] = false.into();
    let mut definition = whole(7);
    definition["is_case_sensitive"] = Value::Null;
    let file = world.file("dictionary.json", &definition.to_string());
    world.expect(get(7), 200, before);
    world.expect(Expect::put(path(7)).any_body(), 200, after.clone());
    world.expect(get(7), 200, after);
    let run = world.run("dictionaries replace --file", &[&file, &id(7)]);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
