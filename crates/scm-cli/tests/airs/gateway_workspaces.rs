//! `scm airs gateway workspaces`, the AI Gateway's own view of them.

use scm_cli_test_harness::{Expect, Run};
use serde_json::{Value, json};

use super::{World, data, done, failure};

const DATA: &str = "/ai_gw/v2/workspaces";
const ADMIN: &str = "/ai_gw/admin/v2/workspaces";

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

fn workspace(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "slug": slug, "name": name, "icon": null, "description": "The shop",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "is_default": 0, "status": "active", "scope_name": "billing", "object": "workspace",
    })
}

/// What `get` returns, with settings that the list leaves out.
fn whole(number: usize, name: &str, slug: &str) -> Value {
    json!({
        "id": uuid(number), "slug": slug, "name": name, "icon": null, "description": "The shop",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
        "is_default": 0, "status": "active", "usage_limits": null, "rate_limits": null,
        "defaults": {"metadata": {"team": "web"}, "auth": {"api_key": "s3cret-default"}},
        "settings": {"region": "eu", "webhook": {"token": "s3cret-setting"}},
    })
}

fn listed(items: &[Value]) -> Value {
    json!({"object": "list", "total": items.len(), "has_more": false, "data": items})
}

/// Only `apps`: a request to the endpoint `sase` would leave this machine.
fn world(sign_ins: usize) -> World {
    done(World::new(&["apps"], sign_ins))
}

/// Runs `scm airs gateway workspaces <words>`.
#[track_caller]
fn run(world: &World, words: &str) -> Run {
    let args: Vec<&str> = "airs gateway workspaces --output json"
        .split(' ')
        .chain(words.split(' '))
        .collect();
    done(world.runner(&args).run())
}

#[test]
fn list_shows_the_slug() {
    let world = world(2);
    let all = [workspace(1, "web", "ws-web"), workspace(2, "db", "ws-db")];
    let list = Expect::get(DATA).header("x-tsg-id", &*world.tenant.tsg_id);
    world.expect(list.times(2), 200, listed(&all));
    assert_eq!(data(&run(&world, "list")), Value::from(all.to_vec()));
    let table = ["airs", "gateway", "workspaces", "list", "--output", "table"];
    let shown = done(world.runner(&table).run()).stdout_text().into_owned();
    for text in [
        "SLUG",
        "ws-web",
        "web",
        &uuid(1),
        "The shop",
        "billing",
        "active",
    ] {
        assert!(
            shown.to_uppercase().contains(&text.to_uppercase()),
            "{shown}"
        );
    }
    world.done();
}

/// The service applies the status, and its own choice without one is told by help.
#[test]
fn a_status_is_asked_for() {
    let world = world(2);
    for status in ["active", "archived"] {
        let list = Expect::get(DATA).query("status", status);
        world.expect(list, 200, listed(&[]));
        assert_eq!(
            data(&run(&world, &format!("list --status {status}"))),
            json!([])
        );
    }
    failure(&run(&world, "list --status s3cret"), 2);
    let help = done(
        world
            .runner(&["airs", "gateway", "workspaces", "list", "--help"])
            .run(),
    );
    let help = help.stdout_text().into_owned();
    assert!(help.contains("without it, only active ones"), "{help}");
    world.done();
}

#[test]
fn a_list_that_is_not_whole_is_an_error() {
    for (total, has_more) in [(1, json!(true)), (2, json!(false)), (2, Value::Null)] {
        let world = world(1);
        let mut answer = listed(&[workspace(1, "web", "ws-web")]);
        answer["total"] = total.into();
        if has_more.is_null() {
            answer.as_object_mut().unwrap().remove("has_more");
        } else {
            answer["has_more"] = has_more;
        }
        world.expect(Expect::get(DATA), 200, answer);
        let error = failure(&run(&world, "list"), 1);
        assert!(error.contains("than it"), "{error}");
        world.done();
    }
}

/// The service may stop at 100 itself, and `--all` could not get the rest either.
#[test]
fn a_limit_does_not_hide_that_a_list_is_not_whole() {
    let all: Vec<Value> = (1..=100)
        .map(|number| workspace(number, &format!("w{number}"), &format!("ws-{number}")))
        .collect();
    for (total, has_more) in [(100, true), (250, false)] {
        for words in ["list", "list --limit 1", "list --limit 1 --name w7"] {
            let world = world(1);
            let mut answer = listed(&all);
            answer["total"] = total.into();
            answer["has_more"] = has_more.into();
            world.expect(Expect::get(DATA), 200, answer);
            let error = failure(&run(&world, words), 1);
            assert!(error.contains("than it"), "{words}: {error}");
            assert!(!error.contains("--all"), "{words}: {error}");
            world.done();
        }
    }

    let world = world(2);
    world.expect(Expect::get(DATA).times(2), 200, listed(&all));
    let whole = run(&world, "list");
    assert_eq!(data(&whole).as_array().map(Vec::len), Some(100));
    assert_eq!(whole.stderr_text(), "");
    let first = run(&world, "list --limit 1");
    assert_eq!(data(&first), json!([all[0]]));
    assert!(first.stderr_text().contains("`--all`"));
    world.done();
}

#[test]
fn an_item_is_a_uuid_a_slug_or_a_name() {
    let all = [workspace(1, "web", "ws-web"), workspace(2, "db", "ws-db")];
    for typed in ["web", "ws-web", &uuid(1)] {
        let world = world(1);
        world.expect(Expect::get(DATA), 200, listed(&all));
        let get = Expect::get(format!("{DATA}/{}", uuid(1)));
        world.expect(get, 200, whole(1, "web", "ws-web"));
        assert_eq!(
            data(&run(&world, &format!("get {typed}")))["slug"],
            "ws-web"
        );
        world.done();
    }

    let world = world(2);
    world.expect(Expect::get(DATA), 200, listed(&all));
    let error = failure(&run(&world, "get s3cret"), 1);
    let expected = "there is no workspace with that name, ID or slug";
    assert!(
        error.contains(expected) && !error.contains("s3cret"),
        "{error}"
    );
    // One that is archived may have it.
    let limit = "a name or a slug finds only active workspaces";
    assert!(error.contains(limit), "{error}");
    let get = ["airs", "gateway", "workspaces", "get", "--help"];
    let help = done(world.runner(&get).run()).stdout_text().into_owned();
    assert!(help.contains("can also be given by its slug"), "{help}");
    assert!(help.contains(limit), "{help}");
    // The name of one and the slug of another.
    let crossed = [workspace(1, "web", "a"), workspace(2, "db", "web")];
    world.expect(Expect::get(DATA), 200, listed(&crossed));
    let error = failure(&run(&world, "get web"), 1);
    assert!(
        error.contains(&uuid(1)) && error.contains(&uuid(2)),
        "{error}"
    );
    world.done();
}

#[test]
fn all_in_tenant_asks_the_admin_plane() {
    let world = world(2);
    let list = Expect::get(ADMIN).times(2);
    world.expect(list, 200, listed(&[workspace(1, "web", "ws-web")]));
    let shown = data(&run(&world, "list --all-in-tenant"));
    assert_eq!(shown.as_array().map(Vec::len), Some(1));
    let get = Expect::get(format!("{ADMIN}/{}", uuid(1)));
    world.expect(get, 200, whole(1, "web", "ws-web"));
    let shown = data(&run(&world, "get ws-web --all-in-tenant"));
    assert_eq!(shown["id"], uuid(1));
    world.done();
}

/// `defaults` and `settings` can hold anything.
#[test]
fn what_looks_like_a_secret_in_an_open_map_is_hidden() {
    for output in ["json", "pretty"] {
        let world = world(1);
        let mut item = whole(1, "s3cret-setting", "ws-web");
        item["data_plane_security_settings"] = json!({"client_secret": "s3cret-plane"});
        world.expect(
            Expect::get(format!("{DATA}/{}", uuid(1))),
            200,
            item.clone(),
        );
        world.expect(Expect::get(DATA), 200, listed(&[]));
        let id = uuid(1);
        let get = [
            "airs",
            "gateway",
            "workspaces",
            "get",
            &id,
            "--output",
            output,
        ];
        let run = done(world.runner(&get).run());
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let shown = run.stdout_text();
        assert!(!shown.contains("s3cret"), "{shown}");
        if output == "json" {
            let shown = data(&run);
            assert_eq!(shown["settings"]["region"], "eu");
            assert_eq!(shown["defaults"]["metadata"]["team"], "web");
            for hidden in [
                "/settings/webhook/token",
                "/defaults/auth/api_key",
                "/data_plane_security_settings/client_secret",
            ] {
                assert_eq!(shown.pointer(hidden).unwrap(), "[redacted]");
            }
        }
        world.done();
    }
}

#[test]
fn nothing_can_be_changed() {
    let world = world(0);
    let help = done(
        world
            .runner(&["airs", "gateway", "workspaces", "--help"])
            .run(),
    );
    let help = help.stdout_text().into_owned();
    assert!(help.contains("\n  list "), "{help}");
    for verb in ["create", "update", "replace", "delete", "export", "import"] {
        assert!(!help.contains(&format!("\n  {verb} ")), "{help}");
    }
    world.done();
}
