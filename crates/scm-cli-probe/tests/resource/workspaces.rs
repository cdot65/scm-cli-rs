//! `--workspace`: one lookup turns a name, a UUID or a slug into what a call takes. `apps` needs the UUID,
//! in a header, and `reports` the slug, in the query.

use super::*;

const SERVICE: &str = "/airs/workspace/v1/workspaces";
const GATEWAY: &str = "/ai_gw/v2/workspaces";

/// A workspace of the Workspace Service, which knows no slug.
fn in_service(number: u32, name: &str) -> Value {
    json!({
        "id": uuid(number), "name": name, "description": null, "scope_name": "billing",
        "is_default": false, "status": "active", "tsg_id": "1", "created_at": "2026-12-01T10:00:00Z",
        "updated_at": null, "created_by": "ops@example.test",
    })
}

/// The same as the gateway lists it.
fn in_gateway(number: u32, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "slug": slug, "name": name, "icon": null, "description": null,
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "is_default": 0, "status": "active", "scope_name": "billing", "object": "workspace",
    })
}

fn page_of_service(name: &str, offset: usize) -> Expect {
    Expect::get(SERVICE)
        .query("limit", "100")
        .query("offset", offset.to_string())
        .query("exact_name", name)
}

fn service_answer(items: &[Value], total: usize) -> Value {
    json!({"workspaces": items, "total_count": total, "limit": 100, "offset": 0})
}

fn gateway_answer(items: &[Value]) -> Value {
    json!({"object": "list", "total": items.len(), "has_more": false, "data": items})
}

/// Expects both requests of a lookup by a word that is no UUID.
fn expect_lookup(world: &World, typed: &str, service: &[Value], gateway: &[Value]) {
    let answer = service_answer(service, service.len());
    world.expect(page_of_service(typed, 0), 200, answer);
    world.expect(Expect::get(GATEWAY), 200, gateway_answer(gateway));
}

/// Expects the requests of `airs apps list` in the workspace with this UUID.
fn expect_apps(world: &World, id: &str) {
    let request = Expect::get("/apps")
        .query("page", "1")
        .query("size", "2")
        .header("x-workspace", id);
    world.expect(request, 200, json!({"data": []}));
}

fn expect_reports(world: &World, slug: &str) {
    let request = Expect::get("/reports")
        .query("offset", "0")
        .query("limit", "3")
        .query("workspace_slug", slug);
    world.expect(request, 200, json!({"data": []}));
}

fn list(world: &World, resource: &str, workspace: &str) -> Run {
    let list = ["airs", resource, "list", "--output", "json", "--workspace"];
    world.run(&[&list[..], &[workspace]].concat())
}

/// The workspaces of most tests: `web` has the slug `ws-web`.
fn two() -> ([Value; 1], [Value; 2]) {
    let gateway = [
        in_gateway(1, "web", "ws-web"),
        in_gateway(2, "shop", "ws-shop"),
    ];
    ([in_service(1, "web")], gateway)
}

#[test]
fn a_name_or_a_slug_becomes_the_uuid_or_the_slug() {
    let (web, both) = two();
    for (typed, service) in [("web", &web[..]), ("ws-web", &[])] {
        let world = World::new(1);
        expect_lookup(&world, typed, service, &both);
        expect_apps(&world, &uuid(1));
        assert_eq!(data(&list(&world, "apps", typed)), json!([]));
        world.done();

        let world = World::new(1);
        expect_lookup(&world, typed, service, &both);
        expect_reports(&world, "ws-web");
        assert_eq!(data(&list(&world, "reports", typed)), json!([]));
        world.done();
    }
}

#[test]
fn a_uuid_needs_no_lookup_where_the_call_takes_one() {
    let world = World::new(1);
    let typed = "ABCDEF00-0000-4000-8000-00000000000A";
    expect_apps(&world, typed);
    data(&list(&world, "apps", typed));
    world.done();
}

/// Only the gateway knows the slug, and the case of a UUID does not matter.
#[test]
fn a_uuid_becomes_the_slug() {
    let mut web = in_gateway(1, "web", "ws-web");
    web["id"] = "abcdef00-0000-4000-8000-00000000000a".into();
    let world = World::new(1);
    let both = [web, in_gateway(2, "shop", "ws-shop")];
    world.expect(Expect::get(GATEWAY), 200, gateway_answer(&both));
    expect_reports(&world, "ws-web");
    let typed = "ABCDEF00-0000-4000-8000-00000000000A";
    data(&list(&world, "reports", typed));
    world.done();
}

#[test]
fn each_service_is_asked_on_its_own_host_before_anything_else() {
    let (web, both) = two();
    let world = World::new(1);
    let apps = Fixture::start().unwrap();
    let file = tenant_file("lab", &world.fixture, &world.tenant);
    let one_host = format!("apps = \"{}\"", world.fixture.url());
    let file = file.replace(&one_host, &format!("apps = \"{}\"", apps.url()));
    world
        .sandbox
        .write_config("tenants/lab.toml", file)
        .unwrap();

    world.expect(page_of_service("web", 0), 200, service_answer(&web, 1));
    let bearer = |expect: Expect| expect.bearer(&world.tenant.access_token);
    let gateway = Expect::get(GATEWAY).header("x-tsg-id", &*world.tenant.tsg_id);
    apps.expect(bearer(gateway), Reply::json(200, gateway_answer(&both)));
    let request = Expect::get("/apps")
        .query("page", "1")
        .query("size", "2")
        .header("x-workspace", uuid(1));
    apps.expect(bearer(request), Reply::json(200, json!({"data": []})));
    data(&list(&world, "apps", "web"));
    let requests = apps.requests();
    let paths: Vec<&str> = requests.iter().map(|request| request.path()).collect();
    assert_eq!(paths, [GATEWAY, "/apps"]);
    apps.verify().unwrap();
    world.done();
}

/// A service that ignores the filter by name still finds the right one, however far away it is.
#[test]
fn a_match_on_the_second_page_counts() {
    let first: Vec<Value> = (10..110).map(|n| in_service(n, "other")).collect();
    let second = [in_service(1, "web")];

    let world = World::new(1);
    world.expect(page_of_service("web", 0), 200, service_answer(&first, 101));
    world.expect(
        page_of_service("web", 100),
        200,
        service_answer(&second, 101),
    );
    world.expect(Expect::get(GATEWAY), 200, gateway_answer(&[]));
    expect_apps(&world, &uuid(1));
    data(&list(&world, "apps", "web"));
    world.done();

    // The first match is not the only one.
    let mut first = first;
    first[0] = in_service(9, "web");
    let world = World::new(1);
    world.expect(page_of_service("web", 0), 200, service_answer(&first, 101));
    world.expect(
        page_of_service("web", 100),
        200,
        service_answer(&second, 101),
    );
    world.expect(Expect::get(GATEWAY), 200, gateway_answer(&[]));
    let error = failure(&list(&world, "apps", "web"), 1);
    assert!(error.contains("2 items match"), "{error}");
    world.done();
}

#[test]
fn an_ambiguous_word_lists_the_matches_with_their_ids() {
    let twins = [in_service(1, "web"), in_service(2, "web")];
    let twins_in_gateway = [in_gateway(1, "web", "a"), in_gateway(2, "web", "b")];
    // The name of one workspace and the slug of another.
    let crossed = [in_gateway(1, "web", "a"), in_gateway(2, "shop", "web")];
    for (service, gateway, second) in [
        (&twins[..], &twins_in_gateway[..], "web"),
        // The gateway leaves out what the service account may not use.
        (&twins[..], &twins_in_gateway[..1], "web"),
        (&twins[..1], &crossed[..], "shop"),
    ] {
        for resource in ["apps", "reports"] {
            let world = World::new(1);
            expect_lookup(&world, "web", service, gateway);
            let error = failure(&list(&world, resource, "web"), 1);
            let (one, two) = (uuid(1), uuid(2));
            let expected = format!(
                "2 items match, so give an ID that only one of them has: \
                 the workspace web (ID {one}); the workspace {second} (ID {two})"
            );
            assert!(error.contains(&expected), "{error}");
            world.done();
        }
    }
}

#[test]
fn a_name_from_the_service_is_escaped_and_redacted() {
    let world = World::new(1);
    let other = format!("a\u{1b}[31m {}", world.tenant.client_secret);
    expect_lookup(
        &world,
        "ws-x",
        &[in_service(1, "ws-x")],
        &[in_gateway(2, &other, "ws-x")],
    );
    let error = failure(&list(&world, "apps", "ws-x"), 1);
    assert!(error.contains("2 items match"), "{error}");
    assert!(error.contains("[redacted]"), "{error}");
    assert!(!error.contains('\u{1b}'), "{error}");
    assert!(!error.contains(&world.tenant.client_secret), "{error}");
    world.done();
}

#[test]
fn an_unknown_workspace_is_an_error_that_does_not_repeat_it() {
    let (_, both) = two();
    for typed in ["s3cret-name", ""] {
        for resource in ["apps", "reports"] {
            let world = World::new(1);
            if typed.is_empty() {
                // The SDK sends no empty filter.
                let all = Expect::get(SERVICE)
                    .query("limit", "100")
                    .query("offset", "0");
                world.expect(all, 200, service_answer(&[in_service(1, "web")], 1));
                world.expect(Expect::get(GATEWAY), 200, gateway_answer(&both));
            } else {
                expect_lookup(&world, typed, &[], &both);
            }
            let error = failure(&list(&world, resource, typed), 1);
            let expected = "there is no workspace with that name, ID or slug";
            assert!(error.contains(expected), "{error}");
            assert!(error.contains("lists only active workspaces"), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
            world.done();
        }
    }
    let world = World::new(1);
    world.expect(Expect::get(GATEWAY), 200, gateway_answer(&both));
    let error = failure(&list(&world, "reports", &uuid(7)), 1);
    assert!(
        error.contains("the AI Gateway lists no workspace with that ID"),
        "{error}"
    );
    assert!(!error.contains(&uuid(7)), "{error}");
    world.done();
}

/// Such as one that is still pending.
#[test]
fn a_workspace_that_the_gateway_does_not_list_has_no_slug() {
    let world = World::new(1);
    expect_lookup(&world, "web", &[in_service(1, "web")], &[]);
    let error = failure(&list(&world, "reports", "web"), 1);
    let expected = format!("does not list the workspace web (ID {})", uuid(1));
    assert!(error.contains(&expected), "{error}");
    world.done();
}

#[test]
fn a_part_of_a_list_decides_nothing() {
    let (web, both) = two();
    let mut more = gateway_answer(&both);
    more["has_more"] = true.into();
    let mut fewer = gateway_answer(&both);
    fewer["total"] = 3.into();
    for answer in [more, fewer] {
        let world = World::new(1);
        world.expect(page_of_service("web", 0), 200, service_answer(&web, 1));
        world.expect(Expect::get(GATEWAY), 200, answer);
        let error = failure(&list(&world, "apps", "web"), 1);
        assert!(
            error.contains("the workspace could not be looked up"),
            "{error}"
        );
        world.done();
    }
}

#[test]
fn a_lookup_that_is_refused_says_that_it_was_the_lookup() {
    let world = World::new(1);
    world.expect(page_of_service("web", 0), 404, json!({}));
    let error = failure(&list(&world, "apps", "web"), 1);
    assert!(
        error.contains("the workspace could not be looked up: ") && error.contains("(HTTP 404)"),
        "{error}"
    );
    world.done();
}

/// A dry run refuses the same, also where it would need no other request.
#[test]
fn a_dry_run_looks_up_too() {
    let (web, both) = two();
    let create = [
        "airs",
        "apps",
        "create",
        "--name",
        "a",
        "--dry-run",
        "--workspace",
    ];

    let world = World::new(1);
    expect_lookup(&world, "s3cret", &[], &both);
    let error = failure(&world.run(&[&create[..], &["s3cret"]].concat()), 1);
    assert!(error.contains("there is no workspace"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");
    world.done();

    let world = World::new(1);
    expect_lookup(&world, "web", &web, &both);
    let run = world.run(&[&create[..], &["web"]].concat());
    assert!(
        run.stderr_text().contains("nothing changed"),
        "{}",
        run.stderr_text()
    );
    assert_eq!(run.code(), Some(0));
    world.done();

    // Neither a UUID nor a command without a workspace needs a request.
    let world = World::new(0);
    let id = uuid(1);
    for more in [&["--workspace", &id][..], &[]] {
        let run = world.run(&[&create[..6], more].concat());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    }
    world.done();
}

/// The deletion after the question acts in the same workspace, without a second lookup.
#[test]
fn the_lookup_runs_once_for_a_command() {
    let (web, both) = two();
    let world = World::new(2);
    expect_lookup(&world, "web", &web, &both);
    let app = json!({"app_id": "7", "title": "a"});
    let in_web = |expect: Expect| expect.header("x-workspace", uuid(1));
    for (page, items) in [("1", vec![app]), ("2", vec![])] {
        let request = in_web(Expect::get("/apps").query("page", page).query("size", "2"));
        // An ID of any form is looked for in the whole list.
        world.expect(request, 200, json!({"data": items}));
    }
    world.expect_empty(in_web(Expect::delete("/apps/7")));
    let delete = "airs apps delete a --force --workspace web";
    let run = world.run(&args(delete, &[]));
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}
