//! What `scm workflows gateway-provider-onboard` asks for in the shipped `scm`, answered on a terminal. Everything
//! else is tested in `crates/scm-cli/tests/gateway_provider_onboard.rs`.

use scm_cli_test_harness::{Expect, Fixture, HarnessError, Reply, Runner, Sandbox, TestTenant};
use serde_json::{Value, json};

const SCM: &str = env!("CARGO_BIN_EXE_whole-scm");
const IN_TERMINAL: &str = env!("CARGO_BIN_EXE_in-terminal");
const GATEWAY: &str = "/ai_gw/admin/v2";
const PIER: &str = "1a000000-0000-4000-8000-000000000001";
const LOFT: &str = "5e000000-0000-4000-8000-00000000000a";
const ATTIC: &str = "5e000000-0000-4000-8000-00000000000b";
const KEY: &str = "zebra-crossing-key-5521";

#[track_caller]
fn done<T>(result: Result<T, HarnessError>) -> T {
    result.unwrap_or_else(|error| panic!("{error}"))
}

struct World {
    sandbox: Sandbox,
    fixture: Fixture,
    tenant: TestTenant,
}

impl World {
    fn new() -> Self {
        let (sandbox, fixture) = (done(Sandbox::new()), done(Fixture::start()));
        let tenant = fixture.tenant();
        fixture.secret(KEY);
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\napps = \"{url}\"\nsase = \"{url}\"\n",
            tenant.tsg_id,
            tenant.client_id,
            tenant.client_secret,
            fixture.token_url(),
            url = fixture.url(),
        );
        done(sandbox.write_config("tenants/lab.toml", file));
        done(sandbox.write_config("selected-tenant", "lab\n"));
        fixture.expect_token(&tenant);
        Self {
            sandbox,
            fixture,
            tenant,
        }
    }

    fn expect(&self, expect: Expect, status: u16, answer: Value) {
        let expect = expect.bearer(&self.tenant.access_token);
        self.fixture.expect(expect, Reply::json(status, answer));
    }

    fn integrations(&self, items: &[Value]) {
        let page = Expect::get(format!("{GATEWAY}/integrations"))
            .query("current_page", "0")
            .query("page_size", "100");
        let answer = json!({"object": "list", "total": items.len(), "data": items});
        self.expect(page, 200, answer);
    }

    fn workspaces(&self) {
        let both = [(LOFT, "ws-loft", "Loft"), (ATTIC, "ws-attic", "Attic")];
        let both = both.map(|(id, slug, name)| {
            json!({
                "id": id, "slug": slug, "name": name, "icon": null, "description": null,
                "created_at": "2026-12-01T10:00:00Z", "last_updated_at": "2026-12-01T10:00:00Z",
                "is_default": 0, "status": "active", "scope_name": "house", "object": "workspace",
            })
        });
        let answer = json!({"object": "list", "total": 2, "has_more": false, "data": both});
        self.expect(Expect::get("/ai_gw/v2/workspaces"), 200, answer);
    }

    fn providers(&self, workspace: &str) {
        let path = Expect::get("/ai_gw/v2/providers").query("workspace_id", workspace);
        self.expect(path, 200, json!({"object": "list", "total": 0, "data": []}));
    }

    /// Types `typed` on the terminal, and returns the exit code and what the terminal shows.
    fn run(self, words: &[&str], typed: &str) -> (Option<i32>, String) {
        let run = Runner::new(&self.sandbox, IN_TERMINAL)
            .args([SCM, "workflows", "gateway-provider-onboard"])
            .args(words)
            .stdin(typed)
            .run();
        let run = done(run);
        let shown = run.stdout_text().into_owned();
        let checked = self.fixture.verify();
        checked.unwrap_or_else(|error| panic!("{error}: {shown}"));
        (run.code(), shown)
    }
}

fn pier() -> Value {
    json!({
        "id": PIER, "name": "Pier", "slug": "pier", "owner_id": PIER, "status": "active",
        "created_at": "2026-12-01T10:00:00Z", "last_updated_at": null, "description": null,
        "workspace_id": null, "ai_provider_id": PIER, "object": "integration",
    })
}

/// It may be in use elsewhere, so a yes has to know what is lost there.
#[test]
fn it_asks_before_it_switches_models_off_and_names_them() {
    for (typed, agrees) in [("n\n", false), ("y\n", true)] {
        let world = World::new();
        world.integrations(&[pier()]);
        world.workspaces();
        let model = |slug: &str, enabled: bool| {
            json!({
                "slug": slug, "name": slug, "enabled": enabled, "is_custom": false, "is_finetune": null,
                "base_model_slug": null, "pricing_config": null,
            })
        };
        let all = [
            model("wren", false),
            model("rook", true),
            model("lark", true),
        ];
        let models = json!({"object": "list", "models": all, "allow_all_models": true});
        let path = format!("{GATEWAY}/integrations/{PIER}/models");
        world.expect(Expect::get(&*path), 200, models.clone());
        world.providers(LOFT);
        let access = json!({
            "object": "list", "workspaces": [], "global_workspace_access": {"enabled": true},
        });
        let of_access = format!("{GATEWAY}/integrations/{PIER}/workspaces");
        world.expect(Expect::get(of_access), 200, access);
        if agrees {
            world.fixture.expect_token(&world.tenant);
            world.expect(Expect::get(&*path), 200, models);
            let set = |slug: &str, enabled: bool| json!({"slug": slug, "enabled": enabled, "is_custom": false});
            let body = json!({
                "models": [set("wren", true), set("rook", false), set("lark", false)],
                "allow_all_models": false,
            });
            // The yes was read, and that is all there is to see here.
            let request = Expect::put(&*path).json(body);
            world.expect(request, 400, json!({"message": "no"}));
        }
        let words = [
            "--existing-integration",
            "pier",
            "--bind-workspace",
            LOFT,
            "--model",
            "wren",
        ];
        let (ended, shown) = world.run(&words, typed);
        assert_eq!(ended, Some(1), "{shown}");
        for part in [
            &*format!("Change the integration Pier (ID {PIER}): "),
            "disable the model rook; disable the model lark",
            "no longer allow all models that the AI provider adds later",
            "enable the model wren",
            &format!("enable the workspace {LOFT}"),
            "? [y/N]",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert_eq!(shown.contains("nothing changed"), !agrees, "{shown}");
        assert_eq!(shown.contains("not tried"), agrees, "{shown}");
    }
}

/// The change for each workspace turns it off, but it is one loss.
#[test]
fn it_names_the_loss_of_global_access_once() {
    let world = World::new();
    world.integrations(&[pier()]);
    world.workspaces();
    world.workspaces();
    world.providers(LOFT);
    world.providers(ATTIC);
    let access = json!({
        "object": "list", "workspaces": [], "global_workspace_access": {"enabled": true},
    });
    let of_access = format!("{GATEWAY}/integrations/{PIER}/workspaces");
    world.expect(Expect::get(of_access), 200, access);
    let words = [
        "--existing-integration",
        "pier",
        "--bind-workspace",
        LOFT,
        "--bind-workspace",
        ATTIC,
        "--keep-catalog-models",
        "--global-access",
        "false",
    ];
    let (ended, shown) = world.run(&words, "n\n");
    assert_eq!(ended, Some(1), "{shown}");
    assert_eq!(
        shown.matches("turn off global access").count(),
        1,
        "{shown}"
    );
    for id in [LOFT, ATTIC] {
        let enable = format!("enable the workspace {id}");
        assert!(shown.contains(&enable), "{shown}");
    }
    assert!(shown.contains("? [y/N]"), "{shown}");
}

/// The key comes after everything that is looked up. The command that is printed can be typed on a terminal again.
#[test]
fn it_asks_for_the_key_and_does_not_show_it() {
    let world = World::new();
    let lumen = json!({"id": PIER, "slug": "lumen", "name": "Lumen", "status": "active"});
    let catalog = format!("{GATEWAY}/utils/static-resources/ai-providers");
    let answer = json!({"success": true, "data": [lumen]});
    world.expect(Expect::get(catalog), 200, answer);
    world.integrations(&[]);
    world.workspaces();
    world.providers(LOFT);
    world.fixture.expect_token(&world.tenant);
    let body = json!({
        "organisation_id": world.tenant.tsg_id, "ai_provider_id": PIER, "name": "Pier", "slug": "pier",
        "key": KEY, "create_default_provider": false,
    });
    let make = Expect::post(format!("{GATEWAY}/integrations")).json(body);
    world.expect(make, 400, json!({"message": "no"}));
    let words = [
        "--ai-provider",
        "Lumen",
        "--integration-name",
        "Pier",
        "--slug",
        "pier",
        "--bind-workspace",
        LOFT,
        "--model",
        "wren",
        "--tenant",
        "lab",
    ];
    let (ended, shown) = world.run(&words, &format!("{KEY}\n"));
    assert_eq!(ended, Some(1), "{shown}");
    let again = format!(
        "`scm workflows gateway-provider-onboard {}`",
        words.join(" ")
    );
    for part in ["Key: ", &*again, "asks for the key"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains(KEY), "{shown}");
}
