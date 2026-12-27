//! Remote networks and service connections. Both have BGP secrets, and nobody has seen what the service sends for one.
//! So these have the fields of the vendor's specification.

use scm_cli_test_harness::{Expect, Run, Runner};
use serde_json::{Value, json};

use super::NOT_LIVE;
use crate::{SCM, World, data, done, failure, id, page, sent};

const FIRST: &str = "invented-first-1";
const SECOND: &str = "invented-second-2";
const REDACTED: &str = "[redacted]";

/// What the two resources do not have in common.
#[derive(Clone, Copy)]
struct Kind {
    name: &'static str,
    path: &'static str,
    folder: &'static str,
    /// What each command that has no ID needs.
    flags: &'static str,
    /// Where the second BGP peer is.
    peer: &'static str,
}

const REMOTE: Kind = Kind {
    name: "remote-networks",
    path: "/sse/config/v1/remote-networks",
    folder: "Remote Networks",
    // `Kind::run` puts a space there.
    flags: " --folder Remote_Networks",
    peer: "/protocol/bgp_peer",
};
const SERVICE: Kind = Kind {
    name: "service-connections",
    path: "/config/deployment/v1/service-connections",
    folder: "Service Connections",
    flags: "",
    peer: "/bgp_peer",
};
const BOTH: [Kind; 2] = [REMOTE, SERVICE];

impl Kind {
    /// The tenant has only the endpoint of this resource. A request to another would leave this machine.
    fn world(self, sign_ins: usize) -> World {
        let world = done(World::new(sign_ins));
        let endpoint = if self.name == REMOTE.name {
            "sase"
        } else {
            "strata"
        };
        let file = format!(
            "name = \"lab\"\ntsg_id = \"{}\"\nclient_id = \"{}\"\nclient_secret = \"{}\"\n\
             [endpoints]\ntoken = \"{}\"\n{endpoint} = \"{}\"\n",
            world.tenant.tsg_id,
            world.tenant.client_id,
            world.tenant.client_secret,
            world.fixture.token_url(),
            world.fixture.url(),
        );
        done(world.sandbox.write_config("tenants/lab.toml", file));
        world
    }

    #[track_caller]
    fn run(self, world: &World, words: &str, stdin: &str) -> Run {
        let words = format!("sase deployment {} {words}", self.name);
        let words: Vec<String> = words
            .split_whitespace()
            .map(|word| word.replace("Remote_", "Remote "))
            .collect();
        done(
            Runner::new(&world.sandbox, SCM)
                .stdin(stdin)
                .args(words)
                .run(),
        )
    }

    fn list(self, limit: &str) -> Expect {
        Expect::get(self.path)
            .query("folder", self.folder)
            .query("limit", limit)
            .query("offset", "0")
    }

    fn one(self) -> Expect {
        Expect::get(format!("{}/{}", self.path, id(1)))
    }

    /// The item by its name, with what [`run`](Self::run) needs for that.
    fn it(self) -> String {
        format!("austin{}", self.flags)
    }

    /// Expects that `there` is looked up by its name. The service then answers with the item alone, not with a list.
    fn find(self, world: &World, there: &Value) {
        world.expect(self.list("200").query("name", "austin"), there.clone());
    }

    /// The same for a change or `get`, which also read the whole item.
    fn find_whole(self, world: &World, there: &Value) {
        self.find(world, there);
        world.expect(self.one(), there.clone());
    }

    fn put(self, body: &Value) -> Expect {
        Expect::put(format!("{}/{}", self.path, id(1))).json(self.sent(body))
    }

    /// What a request has of `item`. The service gives a service connection its folder.
    fn sent(self, item: &Value) -> Value {
        let mut body = sent(item);
        if self.name == SERVICE.name {
            body.as_object_mut().map(|fields| fields.remove("folder"));
        }
        body
    }

    /// An item with every field that the vendor documents, and with one that `scm` does not know.
    fn item(self) -> Value {
        let mut item = json!({
            "id": id(1), "name": "austin", "folder": self.folder, "region": "us-west-1", "ipsec_tunnel": "austin-1",
            "secondary_ipsec_tunnel": "austin-2", "subnets": ["192.0.2.0/24", "$lab"], "not_known_to_scm": [1],
            "protocol": {"bgp": {
                "enable": true, "summarize_mobile_user_routes": true, "originate_default_route": false,
                "do_not_export_routes": false, "peer_ip_address": "198.51.100.1", "peer_as": "65001",
                "local_ip_address": "198.51.100.2", "secret": FIRST,
            }},
        });
        let more = if self.name == REMOTE.name {
            json!({
                "description": "the site", "license_type": "FWAAS-AGGREGATE", "spn_name": "us-sw-fig",
                "ecmp_load_balancing": "disable", "rn_ipv6": true,
            })
        } else {
            json!({
                "onboarding_type": "classic", "backup_SC": "dallas", "nat_pool": "203.0.113.0/24",
                "no_export_community": "Enabled-In", "source_nat": true,
                "qos": {"enable": true, "qos_profile": "gold"},
            })
        };
        for (name, value) in more.as_object().into_iter().flatten() {
            item[name] = value.clone();
        }
        let peer = json!({
            "peer_ip_address": "198.51.100.5", "local_ip_address": "198.51.100.6", "peer_ipv6_address": "2001:db8::1",
            "local_ipv6_address": "2001:db8::2", "secret": SECOND,
        });
        if self.name == REMOTE.name {
            item["protocol"]["bgp"]["peering_type"] = "exchange-v4-over-v4".into();
            item["protocol"]["bgp"]["peer_ipv6_address"] = "2001:db8::3".into();
            item["protocol"]["bgp_peer"] = peer;
            item["protocol"]["bgp_peer"]["same_as_primary"] = false.into();
        } else {
            item["protocol"]["bgp"]["fast_failover"] = true.into();
            item["bgp_peer"] = peer;
        }
        item
    }

    /// One that has no BGP.
    fn plain(self) -> Value {
        let mut item = self.item();
        for field in ["protocol", "bgp_peer"] {
            item.as_object_mut().map(|fields| fields.remove(field));
        }
        item
    }

    /// The pointers of both secrets of [`item`](Self::item).
    fn secrets(self) -> [String; 2] {
        ["/protocol/bgp", self.peer].map(|holder| format!("{holder}/secret"))
    }

    /// `item` with this in the place of each secret, or without them.
    fn with_secrets(self, item: &Value, secret: Option<&Value>) -> Value {
        let mut item = item.clone();
        for pointer in self.secrets() {
            let (holder, name) = pointer.rsplit_once('/').unwrap_or_default();
            let Some(Value::Object(holder)) = item.pointer_mut(holder) else {
                continue;
            };
            match secret {
                Some(secret) => holder.insert(name.into(), secret.clone()),
                None => holder.remove(name),
            };
        }
        item
    }

    fn hidden(self, item: &Value) -> Value {
        self.with_secrets(item, Some(&REDACTED.into()))
    }

    /// Imports `file` where the service has `there`, which must be refused before anything is sent.
    #[track_caller]
    fn refused_import(self, world: &World, there: &Value, file: &Value) -> String {
        world.expect(self.list("200"), all(there));
        let run = self.run(world, "import --file - --output json", &file.to_string());
        assert_eq!(run.code(), Some(1), "{}", run.stdout_text());
        shows_none(&run);
        format!("{}{}", run.stdout_text(), run.stderr_text())
    }

    /// Imports `changed` where the service has `there`.
    #[track_caller]
    fn imported(self, world: &World, there: &Value, changed: &Value) -> Run {
        world.expect(self.list("200"), all(there));
        world.expect(self.one(), there.clone());
        world.expect(self.put(changed), changed.clone());
        let run = self.run(world, "import --file - --output json", &changed.to_string());
        assert_eq!(data(&run)[0]["result"], "updated", "{changed}");
        shows_none(&run);
        run
    }
}

fn all(item: &Value) -> Value {
    page(0, std::slice::from_ref(item), 1)
}

#[track_caller]
fn shows_none(run: &Run) {
    let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
    for secret in [FIRST, SECOND, "****"] {
        assert!(!shown.contains(secret), "{shown}");
    }
}

#[test]
fn both_have_every_everyday_command() {
    for kind in BOTH {
        // A deletion signs in again after the question.
        let world = kind.world(8);
        let there = kind.item();
        let flags = kind.flags;
        let run =
            |words: &str, stdin: &str| kind.run(&world, &format!("{words} --output json"), stdin);

        world.expect(kind.list("100"), all(&there));
        let list = run(&format!("list{flags}"), "");
        assert_eq!(data(&list), json!([kind.hidden(&there)]));
        kind.find_whole(&world, &there);
        let got = run(&format!("get austin{flags}"), "");
        assert_eq!(data(&got), kind.hidden(&there));

        world.expect(
            Expect::post(kind.path).json(kind.sent(&there)),
            there.clone(),
        );
        let created = run("create --file -", &there.to_string());
        assert_eq!(data(&created), kind.hidden(&there));

        let mut changed = there.clone();
        changed["subnets"] = json!(["192.0.2.0/25"]);
        kind.find_whole(&world, &there);
        world.expect(kind.put(&changed), changed.clone());
        let replaced = run(
            &format!("replace {} --file -", kind.it()),
            &changed.to_string(),
        );
        assert_eq!(data(&replaced), kind.hidden(&changed));

        let imported = kind.imported(&world, &there, &changed);

        kind.find(&world, &there);
        world.expect_empty(Expect::delete(format!("{}/{}", kind.path, id(1))));
        let deleted = run(&format!("delete austin{flags} --force"), "");
        assert_eq!(deleted.code(), Some(0), "{}", deleted.stderr_text());
        for run in [created, replaced, imported, deleted] {
            let said = run.stderr_text();
            assert!(said.ends_with(NOT_LIVE), "{said}");
            shows_none(&run);
        }

        // As a real tenant answers for other configuration.
        world.expect_status(
            kind.list("200").query("name", "nowhere"),
            404,
            json!({"_errors": [{"code": "API_I00013", "message": "Your configuration is not valid"}]}),
        );
        let error = failure(&run(&format!("get nowhere{flags}"), ""), 1);
        assert!(error.contains("there is no"), "{error}");
        world.done();
    }
}

#[test]
fn flags_make_and_change_one_without_bgp() {
    for kind in BOTH {
        let world = kind.world(2);
        let mut new = kind.plain();
        for field in ["not_known_to_scm", "rn_ipv6"] {
            new.as_object_mut().unwrap().remove(field);
        }
        let own = if kind.name == REMOTE.name {
            "--description site --license-type FWAAS-AGGREGATE --spn-name us-sw-fig --ecmp-load-balancing disable"
        } else {
            "--onboarding-type classic --backup-sc dallas --nat-pool 203.0.113.0/24 --no-export-community Enabled-In \
             --source-nat true --qos-enable true --qos-profile gold"
        };
        if kind.name == REMOTE.name {
            new["description"] = "site".into();
        }
        world.expect(Expect::post(kind.path).json(kind.sent(&new)), new.clone());
        let created = kind.run(
            &world,
            &format!(
                "create --name austin{} --location-region us-west-1 --ipsec-tunnel austin-1 --secondary-ipsec-tunnel \
                 austin-2 --subnet 192.0.2.0/24 --subnet $lab {own} --output json",
                kind.flags
            ),
            "",
        );
        assert_eq!(data(&created), new);

        // A change sends the whole item, also what scm does not know.
        let there = kind.plain();
        let mut changed = there.clone();
        changed["region"] = "us-east-1".into();
        changed["ipsec_tunnel"] = "austin-3".into();
        kind.find_whole(&world, &there);
        world.expect(kind.put(&changed), changed.clone());
        let update = format!(
            "update {} --location-region us-east-1 --ipsec-tunnel austin-3 --output json",
            kind.it()
        );
        assert_eq!(data(&kind.run(&world, &update, "")), changed);

        let error = failure(
            &kind.run(
                &world,
                "update austin --subnet 192.0.2.0/24,192.0.2.0/25",
                "",
            ),
            2,
        );
        assert!(error.contains("comma"), "{error}");
        // It is the region of the commands that need one with each request.
        let error = failure(&kind.run(&world, "update austin --region us-east-1", ""), 2);
        assert!(error.contains("unexpected argument"), "{error}");
        world.done();
    }
}

#[test]
fn a_remote_network_needs_its_folder_and_a_service_connection_has_one() {
    let world = REMOTE.world(0);
    for words in ["list", "get austin", "export"] {
        let error = failure(&REMOTE.run(&world, words, ""), 2);
        assert!(error.contains("--folder"), "{words}: {error}");
    }
    let error = failure(&REMOTE.run(&world, "list --snippet office", ""), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    world.done();

    let world = SERVICE.world(0);
    let error = failure(&SERVICE.run(&world, "list --folder Texas", ""), 2);
    assert!(error.contains("unexpected argument"), "{error}");
    let mut elsewhere = SERVICE.plain();
    elsewhere["folder"] = "Texas".into();
    let create = SERVICE.run(&world, "create --file - --dry-run", &elsewhere.to_string());
    let error = failure(&create, 1);
    assert!(error.contains("`Service Connections`"), "{error}");
    world.done();
}

/// Also under a name that nobody has told `scm` of.
#[test]
fn no_secret_ever_comes_out() {
    const UNKNOWN: [&str; 3] = ["invented-key-3", "invented-pin-4", "invented-deep-5"];
    for kind in BOTH {
        let world = kind.world(7);
        let mut there = kind.item();
        there["protocol"]["bgp"]["md5"] = UNKNOWN[0].into();
        there.pointer_mut(kind.peer).unwrap()["pin"] = UNKNOWN[1].into();
        there["protocol"]["other"] = json!({"entries": [UNKNOWN[2]]});
        let flags = kind.flags;
        world.expect(kind.list("100"), all(&there));
        world.expect(kind.list("100"), all(&there));
        kind.find_whole(&world, &there);
        kind.find_whole(&world, &there);
        world.expect(kind.list("200"), all(&there));
        world.expect(
            Expect::post(kind.path).json(kind.sent(&there)),
            there.clone(),
        );
        let echo = json!({"_errors": [{"code": "E1", "message": format!("bad value {FIRST}")}]});
        world.expect_status(Expect::post(kind.path).json(kind.sent(&there)), 400, echo);
        let (file, get) = (there.to_string(), format!("get {}", kind.it()));
        let runs: [(&str, &str, i32); 8] = [
            (&format!("list{flags} --output json"), "", 0),
            (&format!("list{flags} --debug"), "", 0),
            (&format!("{get} --output json"), "", 0),
            (&format!("{get} --output pretty"), "", 0),
            (&format!("export{flags}"), "", 0),
            ("create --file - --output json --debug", &file, 0),
            ("create --file - --output json --dry-run", &file, 0),
            ("create --file - --debug", &file, 1),
        ];
        for (words, stdin, code) in runs {
            let run = kind.run(&world, words, stdin);
            assert_eq!(run.code(), Some(code), "{words}: {}", run.stderr_text());
            shows_none(&run);
            let shown = format!("{}{}", run.stdout_text(), run.stderr_text());
            for secret in UNKNOWN {
                assert!(!shown.contains(secret), "{words}: {shown}");
            }
        }
        world.done();
    }
}

#[test]
fn a_change_needs_both_secrets_again() {
    for kind in BOTH {
        let world = kind.world(8);
        let there = kind.item();
        let update = format!("update {} --subnet 192.0.2.0/25", kind.it());

        kind.find_whole(&world, &there);
        let run = kind.run(&world, &update, "");
        let error = failure(&run, 1);
        assert!(
            error.contains("would lose `protocol.bgp.secret`"),
            "{error}"
        );
        assert!(error.contains("--bgp-secret-stdin"), "{error}");
        shows_none(&run);
        kind.find_whole(&world, &there);
        let error = failure(
            &kind.run(&world, &format!("{update} --bgp-secret-stdin"), "other"),
            1,
        );
        assert!(error.contains("--bgp-peer-secret-file"), "{error}");

        let mut changed = there.clone();
        changed["subnets"] = json!(["192.0.2.0/25"]);
        changed["protocol"]["bgp"]["secret"] = "invented-new-7".into();
        changed.pointer_mut(kind.peer).unwrap()["secret"] = "invented-new-8".into();
        let file = done(world.sandbox.write_config("peer", "invented-new-8"));
        kind.find_whole(&world, &there);
        world.expect(kind.put(&changed), changed.clone());
        let run = kind.run(
            &world,
            &format!(
                "{update} --bgp-secret-stdin --bgp-peer-secret-file {} --output json",
                file.display()
            ),
            "invented-new-7",
        );
        assert_eq!(data(&run), kind.hidden(&changed));
        for secret in ["invented-new-7", "invented-new-8"] {
            assert!(!run.stderr_text().contains(secret));
        }

        // The same for a file, where null says that there is none.
        let mut file = there.clone();
        file["subnets"] = json!([]);
        let bare = kind.with_secrets(&file, None);
        let error = kind.refused_import(&world, &there, &bare);
        assert!(error.contains("secret"), "{error}");
        kind.find_whole(&world, &there);
        let replace = format!("replace {} --file -", kind.it());
        let run = kind.run(&world, &replace, &bare.to_string());
        assert!(failure(&run, 1).contains("the definition has no `protocol.bgp.secret`"));
        shows_none(&run);
        kind.imported(
            &world,
            &there,
            &kind.with_secrets(&file, Some(&Value::Null)),
        );

        // A command line is no place for one.
        let run = kind.run(&world, &format!("{update} --bgp-secret {FIRST}"), "");
        failure(&run, 2);
        shows_none(&run);

        // Without BGP there is nothing to miss.
        let plain = kind.plain();
        let mut named = plain.clone();
        named["name"] = "hub".into();
        kind.find_whole(&world, &plain);
        world.expect(kind.put(&named), named.clone());
        let run = kind.run(
            &world,
            &format!("update {} --name hub --output json", kind.it()),
            "",
        );
        assert_eq!(data(&run), named);
        // Another name cuts nothing off.
        assert!(!run.stderr_text().contains("cut off"));

        // The flag cannot make BGP of nothing.
        kind.find_whole(&world, &kind.plain());
        let update = format!("update {} --bgp-secret-stdin", kind.it());
        let error = failure(&kind.run(&world, &update, "other"), 1);
        assert!(
            error.contains("`protocol.bgp` has only a secret"),
            "{error}"
        );
        world.done();
    }
}

/// The service adds this to the BGP of a remote network by itself.
#[test]
fn the_interval_of_bgp_is_no_secret() {
    let world = REMOTE.world(3);
    let mut there = REMOTE.item();
    there["protocol"]["bgp"]["min_route_adv_interval"] = "30".into();
    let protocol = there["protocol"].as_object_mut().unwrap();
    protocol.remove("bgp_peer");
    REMOTE.find_whole(&world, &there);
    let get = format!("get {} --output json", REMOTE.it());
    let shown = data(&REMOTE.run(&world, &get, ""));
    assert_eq!(shown["protocol"]["bgp"]["min_route_adv_interval"], "30");

    // Only the secret is asked for again.
    let mut changed = there.clone();
    changed["subnets"] = json!(["192.0.2.0/25"]);
    REMOTE.find_whole(&world, &there);
    world.expect(REMOTE.put(&changed), changed.clone());
    let update = format!(
        "update {} --subnet 192.0.2.0/25 --bgp-secret-stdin",
        REMOTE.it()
    );
    let run = REMOTE.run(&world, &update, FIRST);
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    shows_none(&run);

    // A file that was made before the service added it does not take it out.
    let mut file = there.clone();
    let bgp = file["protocol"]["bgp"].as_object_mut().unwrap();
    bgp.remove("min_route_adv_interval");
    world.expect(REMOTE.list("200"), all(&there));
    let same = REMOTE.run(&world, "import --file - --output json", &file.to_string());
    assert_eq!(data(&same)[0]["result"], "unchanged");
    world.done();
}

/// Whatever the service shows in place of a secret, it is never sent.
#[test]
fn a_mask_and_a_mark_are_never_sent() {
    for kind in BOTH {
        let world = kind.world(4);
        let there = kind.with_secrets(&kind.item(), Some(&"ab****yz".into()));
        kind.find_whole(&world, &there);
        let run = kind.run(&world, &format!("update {} --name hub", kind.it()), "");
        assert!(failure(&run, 1).contains("would lose"));
        shows_none(&run);
        let run = kind.run(&world, "import --file -", &there.to_string());
        assert!(failure(&run, 1).contains("has a mask"));
        shows_none(&run);

        // An export says what it needs, before anything is asked of the service.
        let there = kind.item();
        let export = format!("export{} --output json", kind.flags);
        world.expect(kind.list("200"), all(&there));
        let file = data(&kind.run(&world, &export, "")).to_string();
        let error = failure(&kind.run(&world, "import --file -", &file), 1);
        assert!(
            error.contains("`protocol.bgp.secret` is `[redacted]`"),
            "{error}"
        );

        // The service may leave the secrets out. Then the file has none, and says nothing new.
        let bare = kind.with_secrets(&there, None);
        world.expect(kind.list("200"), all(&bare));
        let file = data(&kind.run(&world, &export, "")).to_string();
        world.expect(kind.list("200"), all(&bare));
        let same = kind.run(&world, "import --file - --output json", &file);
        assert_eq!(data(&same)[0]["result"], "unchanged");
        world.done();
    }
}

/// An export can lack the secrets, and then a copy would have none either.
#[test]
fn a_new_one_needs_a_word_on_each_secret() {
    for kind in BOTH {
        let world = kind.world(3);
        let there = kind.item();
        for (index, pointer) in kind.secrets().iter().enumerate() {
            let name = pointer[1..].replace('/', ".");
            let mut file = there.clone();
            let holder = pointer.rsplit_once('/').unwrap().0;
            for secret in [None, Some(json!(""))] {
                let fields = file.pointer_mut(holder).and_then(Value::as_object_mut);
                let fields = fields.unwrap();
                match secret {
                    None => fields.remove("secret"),
                    Some(secret) => fields.insert("secret".into(), secret),
                };
                let run = kind.run(&world, "create --file - --dry-run", &file.to_string());
                let error = failure(&run, 1);
                let needs = format!("what is new here needs `{name}`");
                assert!(error.contains(&needs), "{index}: {error}");
            }
        }
        let none = kind.with_secrets(&there, Some(&Value::Null));
        world.expect(Expect::post(kind.path).json(kind.sent(&none)), none.clone());
        let run = kind.run(&world, "create --file - --output json", &none.to_string());
        assert_eq!(data(&run), none);

        // New BGP of one that is there already.
        let bare = kind.with_secrets(&there, None);
        let error = kind.refused_import(&world, &kind.plain(), &bare);
        assert!(error.contains("what is new here needs"), "{error}");
        kind.imported(&world, &kind.plain(), &there);

        let create = format!(
            "create --name austin{} --location-region a --ipsec-tunnel b --bgp-secret-stdin --dry-run",
            kind.flags
        );
        let error = failure(&kind.run(&world, &create, "other"), 1);
        assert!(
            error.contains("`protocol.bgp` has only a secret"),
            "{error}"
        );
        world.done();
    }
}

/// With several tunnels. The SDK has BGP in the tunnel itself, the vendor below `protocol`.
fn several(is_sdk_form: bool) -> Value {
    let tunnel = |name: &str, secret: &str| {
        let bgp = json!({"peer_as": "65001", "peer_ip_address": "198.51.100.1", "secret": secret});
        let mut tunnel = if is_sdk_form {
            bgp
        } else {
            json!({"protocol": {"bgp": bgp}})
        };
        tunnel["name"] = name.into();
        tunnel["ipsec_tunnel"] = name.into();
        tunnel
    };
    let mut item = REMOTE.plain();
    item["ecmp_load_balancing"] = "enable".into();
    item["ecmp_tunnels"] = json!([tunnel("one", FIRST), tunnel("two", SECOND)]);
    item
}

fn bgp_of(tunnel: &mut Value) -> &mut Value {
    if tunnel["protocol"].is_object() {
        &mut tunnel["protocol"]["bgp"]
    } else {
        tunnel
    }
}

/// `item` with this in the place of the secret of each tunnel, or without them.
fn with_tunnel_secrets(item: &Value, secret: Option<&Value>) -> Value {
    let mut item = item.clone();
    for tunnel in item["ecmp_tunnels"].as_array_mut().into_iter().flatten() {
        let Some(bgp) = bgp_of(tunnel).as_object_mut() else {
            continue;
        };
        match secret {
            Some(secret) => bgp.insert("secret".into(), secret.clone()),
            None => bgp.remove("secret"),
        };
    }
    item
}

#[test]
fn several_tunnels_keep_both_forms_and_each_needs_its_secret() {
    for (is_sdk_form, name) in [
        (true, "ecmp_tunnels.*.secret"),
        (false, "ecmp_tunnels.*.protocol.bgp.secret"),
    ] {
        let world = REMOTE.world(9);
        let there = several(is_sdk_form);
        let hidden = with_tunnel_secrets(&there, Some(&REDACTED.into()));
        let bare = with_tunnel_secrets(&there, None);

        for output in ["json", "pretty"] {
            REMOTE.find_whole(&world, &there);
            let run = REMOTE.run(
                &world,
                &format!("get {} --output {output}", REMOTE.it()),
                "",
            );
            shows_none(&run);
            if output == "json" {
                assert_eq!(data(&run), hidden);
            }
        }

        REMOTE.find_whole(&world, &there);
        let run = REMOTE.run(&world, &format!("update {} --name hub", REMOTE.it()), "");
        let error = failure(&run, 1);
        assert!(error.contains(&format!("would lose `{name}`")), "{error}");
        shows_none(&run);

        // The order says nothing of which is which, and no secret goes to another tunnel.
        let mut turned = there.clone();
        turned["ecmp_tunnels"].as_array_mut().unwrap().reverse();
        REMOTE.imported(&world, &there, &turned);
        let mut one_lacks = turned.clone();
        let bgp = bgp_of(&mut one_lacks["ecmp_tunnels"][1]);
        bgp.as_object_mut().unwrap().remove("secret");
        let error = REMOTE.refused_import(&world, &there, &one_lacks);
        assert!(error.contains(name), "{error}");

        // Also if the service leaves the secrets out.
        let mut changed = bare.clone();
        changed["ecmp_tunnels"][0]["ipsec_tunnel"] = "three".into();
        let error = REMOTE.refused_import(&world, &bare, &changed);
        assert!(error.contains(name), "{error}");
        world.expect(REMOTE.list("200"), all(&bare));
        let file = bare.to_string();
        let same = REMOTE.run(&world, "import --file - --output json", &file);
        assert_eq!(data(&same)[0]["result"], "unchanged");

        // A new one, and new tunnels of one that is there.
        let needs = format!("what is new here needs `{name}`");
        let error = failure(&REMOTE.run(&world, "create --file - --dry-run", &file), 1);
        assert!(error.contains(&needs), "{error}");
        let error = REMOTE.refused_import(&world, &REMOTE.plain(), &bare);
        assert!(error.contains(&needs), "{error}");
        let none = with_tunnel_secrets(&bare, Some(&Value::Null));
        world.expect(Expect::post(REMOTE.path).json(sent(&none)), none.clone());
        let run = REMOTE.run(&world, "create --file - --output json", &none.to_string());
        assert_eq!(data(&run), none);
        world.done();
    }
}

/// The service may show an empty text in place of a secret that it has. An export then has that, and says nothing of it.
#[test]
fn an_empty_text_is_no_word_on_a_secret() {
    let empty = json!("");
    let mut cases = Vec::new();
    for kind in BOTH {
        for pointer in kind.secrets() {
            let name = pointer[1..].replace('/', ".");
            let there = kind.item();
            let mut one = there.clone();
            *one.pointer_mut(&pointer).unwrap() = empty.clone();
            cases.push((kind, name, there, one));
        }
    }
    for (is_sdk_form, name) in [
        (true, "ecmp_tunnels.*.secret"),
        (false, "ecmp_tunnels.*.protocol.bgp.secret"),
    ] {
        let there = several(is_sdk_form);
        let blank = with_tunnel_secrets(&there, Some(&empty));
        cases.push((REMOTE, name.into(), there, blank));
    }
    for (kind, name, there, blank) in cases {
        let world = kind.world(5);
        let mut file = blank.clone();
        file["subnets"] = json!(["192.0.2.0/25"]);
        let replace = format!("replace {} --file -", kind.it());
        for there in [&there, &blank] {
            let error = kind.refused_import(&world, there, &file);
            assert!(error.contains(&format!("would lose `{name}`")), "{error}");
            // `replace` sends also what is the same.
            kind.find_whole(&world, there);
            let run = kind.run(&world, &replace, &blank.to_string());
            let error = failure(&run, 1);
            let needs = format!("the definition has no `{name}`");
            assert!(error.contains(&needs), "{error}");
            shows_none(&run);
        }
        world.expect(kind.list("200"), all(&blank));
        let same = kind.run(&world, "import --file - --output json", &blank.to_string());
        assert_eq!(data(&same)[0]["result"], "unchanged", "{name}");
        world.done();
    }
}

/// It is hidden, and a change needs it again.
#[test]
fn a_text_of_a_tunnel_that_scm_does_not_know_can_be_a_secret() {
    const UNKNOWN: &str = "invented-md5-6";
    let world = REMOTE.world(2);
    let mut there = several(false);
    there["ecmp_tunnels"][0]["protocol"]["bgp"]["md5"] = UNKNOWN.into();
    REMOTE.find_whole(&world, &there);
    let run = REMOTE.run(&world, &format!("get {} --output json", REMOTE.it()), "");
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    assert!(!run.stdout_text().contains(UNKNOWN));

    let error = REMOTE.refused_import(&world, &there, &several(false));
    assert!(error.contains("ecmp_tunnels.*.protocol.bgp.md5"), "{error}");
    assert!(!error.contains(UNKNOWN), "{error}");
    world.done();
}

/// Then nobody has to say that a tunnel has no secret, which the vendor's form does not have there.
#[test]
fn a_tunnel_without_bgp_needs_no_secret() {
    let world = REMOTE.world(2);
    let mut there = several(true);
    there["ecmp_tunnels"] = json!([{"name": "one", "ipsec_tunnel": "one"}]);
    let mut named = there.clone();
    named["name"] = "hub".into();
    REMOTE.find_whole(&world, &there);
    world.expect(REMOTE.put(&named), named.clone());
    let update = format!("update {} --name hub --output json", REMOTE.it());
    assert_eq!(data(&REMOTE.run(&world, &update, "")), named);

    world.expect(Expect::post(REMOTE.path).json(sent(&there)), there.clone());
    let run = REMOTE.run(&world, "create --file - --output json", &there.to_string());
    assert_eq!(data(&run), there);
    world.done();
}

#[test]
fn a_change_and_a_deletion_say_what_they_can_cut_off() {
    for (kind, lost) in [
        (REMOTE, "the site behind it loses its connection"),
        (SERVICE, "can no longer be reached"),
    ] {
        let world = kind.world(3);
        let there = kind.plain();
        kind.find_whole(&world, &there);
        let update = format!(
            "update {} --subnet 192.0.2.0/25 --ipsec-tunnel austin-9 --dry-run",
            kind.it()
        );
        let run = kind.run(&world, &update, "");
        assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
        let said = run.stderr_text();
        assert!(
            said.contains("this changes `ipsec_tunnel`, `subnets`, which can cut off"),
            "{said}"
        );

        // Without a terminal nobody can answer the question.
        for flag in ["--dry-run", ""] {
            kind.find(&world, &there);
            let run = kind.run(&world, &format!("delete {} {flag}", kind.it()), "");
            let said = run.stderr_text();
            if flag.is_empty() {
                assert!(failure(&run, 1).contains("--force"), "{said}");
                continue;
            }
            for text in ["austin", "`192.0.2.0/24`, `$lab`", lost] {
                assert!(said.contains(text), "{text}: {said}");
            }
        }
        world.done();
    }
}

#[test]
fn the_name_of_a_remote_network_has_at_most_63_characters() {
    let world = REMOTE.world(0);
    let mut file = REMOTE.plain();
    file["name"] = "a".repeat(64).into();
    let create = "create --file - --dry-run";
    let error = failure(&REMOTE.run(&world, create, &file.to_string()), 1);
    assert!(error.contains("63 characters"), "{error}");
    file["name"] = "a".repeat(63).into();
    let run = REMOTE.run(&world, create, &file.to_string());
    assert_eq!(run.code(), Some(0), "{}", run.stderr_text());
    world.done();
}

/// The service may know more than the vendor's list, and an export has to come back.
#[test]
fn a_file_takes_a_word_that_the_vendor_does_not_document() {
    let world = SERVICE.world(1);
    let mut there = SERVICE.plain();
    there["no_export_community"] = "Later".into();
    there["onboarding_type"] = "novel".into();
    world.expect(SERVICE.list("200"), all(&there));
    let run = SERVICE.run(&world, "import --file - --output json", &there.to_string());
    assert_eq!(data(&run)[0]["result"], "unchanged");
    world.done();
}

/// The SDK cannot read one, and its own error does not say why.
#[test]
fn one_without_an_id_makes_the_list_fail_with_the_known_cause() {
    for kind in BOTH {
        let world = kind.world(1);
        world.expect(kind.list("100"), page(0, &[sent(&kind.item())], 1));
        let run = kind.run(&world, &format!("list{}", kind.flags), "");
        assert!(failure(&run, 1).contains("an item without an ID"));
        shows_none(&run);
        world.done();
    }
}

#[test]
fn help_says_what_was_tried_and_an_old_wording_names_the_new_form() {
    let world = done(World::new(0));
    for kind in BOTH {
        let help = kind.run(&world, "list --help", "");
        let help = help.stdout_text();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "On a real tenant the list worked and was empty",
            "`locations list`",
        ] {
            assert!(help.contains(text), "{text}: {help}");
        }
        let old = format!("strata deployment {} backup --file x", kind.name);
        let error = failure(&world.run(&old), 2);
        let now = format!(
            "is now `scm sase deployment {} export`; `--file`",
            kind.name
        );
        assert!(error.contains(&now), "{error}");
    }
    world.done();
}
