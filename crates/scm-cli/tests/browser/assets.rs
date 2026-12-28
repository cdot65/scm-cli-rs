use super::*;

/// Writes a file, and returns its path.
fn file(world: &World, name: &str, size: usize) -> String {
    let path = world.sandbox.home().join(name);
    fs::write(&path, vec![b'q'; size]).unwrap_or_else(|error| panic!("{error}"));
    path.display().to_string()
}

#[test]
fn each_kind_goes_to_its_own_place() {
    for (kind, name, key) in [
        ("background-image", "quay.svg", "backgroundImageId"),
        ("browser-icon", "quay.PNG", "browserIconId"),
        ("company-logo", "quay.png", "companyLogoId"),
        ("eula", "terms.html", "eulaId"),
        ("pac-file", "proxy", "pacFileId"),
        ("web-app-icon", "quay.gif", "webAppIconId"),
    ] {
        let world = World::new(1);
        let mut request = Expect::post(format!("/seb-api/v1/assets/{kind}")).any_body();
        if kind == "eula" {
            request = request.header("x-prisma-browser-preview", "eula-upload");
        }
        world.expect(request, 201, json!({key: "7f3a.x"}));
        let run = world.run(
            &format!("assets create --kind {kind} --output json --file"),
            &[&file(&world, name, 20)],
        );
        assert_eq!(data(&run), json!({"id": "7f3a.x", "kind": kind}), "{kind}");
        world.done();
    }
}

/// The service judges a file by its name.
#[test]
fn the_name_of_the_file_is_sent() {
    let world = World::new(1);
    let form = "--scm-sdk-0000000000000000\r\nContent-Disposition: form-data; name=\"file\"; \
                filename=\"proxy.pac\"\r\nContent-Type: application/octet-stream\r\n\r\nqq\r\n\
                --scm-sdk-0000000000000000--\r\n";
    let request = Expect::post("/seb-api/v1/assets/pac-file").bytes(form);
    world.expect(request, 201, json!({"pacFileId": "7f3a.pac"}));
    let path = file(&world, "proxy.pac", 2);
    data(&world.run(
        "assets create --kind pac-file --output json --file",
        &[&path],
    ));
    world.done();
}

#[test]
fn an_answer_without_an_id_is_an_error() {
    let world = World::new(1);
    let request = Expect::post("/seb-api/v1/assets/pac-file").any_body();
    world.expect(request, 201, json!({"url": "x"}));
    let path = file(&world, "proxy.pac", 2);
    let error = failure(
        &world.run("assets create --kind pac-file --file", &[&path]),
        1,
    );
    assert!(error.contains("no ID"), "{error}");
    world.done();
}

#[test]
fn a_file_that_the_service_refuses_is_not_sent() {
    let world = World::new(0);
    let large = file(&world, "large.png", 200 * 1024 + 1);
    let text = file(&world, "logo.txt", 2);
    let empty = file(&world, "empty.png", 0);
    for (kind, path, why) in [
        ("web-app-icon", &*large, "200 KiB"),
        ("company-logo", &text, "`.png`"),
        ("company-logo", &empty, "empty"),
        ("company-logo", "-", "standard input"),
    ] {
        for dry_run in [true, false] {
            let mut more = vec![kind, "--file", path];
            more.extend(dry_run.then_some("--dry-run"));
            let error = failure(&world.run("assets create --kind", &more), 1);
            assert!(error.contains(why), "{error}");
            // The path can be private.
            assert!(!error.contains("logo.txt"), "{error}");
        }
    }
    let run = world.run(
        "assets create --kind web-app-icon --dry-run --file",
        &[&file(&world, "right.jpg", 200 * 1024)],
    );
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(run.stderr_text().contains("nothing changed"));
    world.done();
}
