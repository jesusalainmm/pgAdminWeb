mod common;

use pg_engine::server::databases::{self, LocaleProvider, NewDatabase};
use pg_engine::server::extensions::{self, NewExtension};
use pg_engine::server::roles::{self, Membership, Password, RoleSpec};
use pg_engine::server::{encodings, settings, tablespaces};
use pg_engine::{Client, ConnectionParams, Error, Secret, connect};

use common::servers;

async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

/// Names that belong to one test of one run, so parallel tests and leftovers never collide.
fn name(test: &str) -> String {
    format!("pgweb_{test}_{}", std::process::id())
}

fn db_code(error: Error) -> String {
    match error {
        Error::Db(db) => db.code,
        other => panic!("expected a database error, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_databases_with_their_properties() {
    for server in servers() {
        let client = open(&server.params).await;
        let list = databases::list(&client).await.unwrap();
        let postgres = list.iter().find(|entry| entry.name == "postgres").unwrap();

        assert_eq!(postgres.owner, "postgres", "{}", server.label);
        assert_eq!(postgres.encoding, "UTF8", "{}", server.label);
        assert_eq!(postgres.tablespace, "pg_default");
        assert!(postgres.size.is_some_and(|size| size > 0));
        assert!(postgres.can_connect && postgres.allow_connections && !postgres.is_template);
        assert!(postgres.connections >= 1, "this very connection");
        assert!(list.iter().any(|entry| entry.name == "template0" && entry.is_template));
        assert!(list.iter().any(|entry| entry.name == "template1"));

        let options = databases::options(&client).await.unwrap();

        assert!(options.owners.contains(&"postgres".to_owned()));
        assert!(!options.owners.iter().any(|owner| owner.starts_with("pg_")));
        assert!(options.templates.contains(&"template0".to_owned()));
        assert!(options.tablespaces.contains(&"pg_default".to_owned()));
        assert!(!options.tablespaces.contains(&"pg_global".to_owned()));
        assert!(options.encodings.contains(&"UTF8".to_owned()));
        assert!(!options.encodings.contains(&"GBK".to_owned()), "client-only encoding");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn creates_and_drops_a_database() {
    for server in servers() {
        let client = open(&server.params).await;
        let database = name("create");
        let spec = NewDatabase {
            name: database.clone(),
            owner: Some("postgres".to_owned()),
            template: Some("template0".to_owned()),
            encoding: Some("UTF8".to_owned()),
            locale_provider: Some(LocaleProvider::Libc),
            collation: Some("C".to_owned()),
            ctype: Some("C".to_owned()),
            connection_limit: Some(7),
            ..NewDatabase::default()
        };

        databases::create(&client, &spec).await.unwrap();

        let created = databases::list(&client)
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.name == database)
            .unwrap_or_else(|| panic!("{}: the database was not created", server.label));

        assert_eq!(created.connection_limit, 7, "{}", server.label);
        assert_eq!(created.collation.as_deref(), Some("C"));
        assert_eq!(created.locale_provider, "libc");

        let twice = databases::create(&client, &spec).await.unwrap_err();

        assert_eq!(db_code(twice), "42P04", "{}: duplicate database", server.label);

        databases::remove(&client, &database, false).await.unwrap();

        assert!(
            !databases::list(&client)
                .await
                .unwrap()
                .iter()
                .any(|entry| entry.name == database)
        );
        assert_eq!(
            db_code(databases::remove(&client, &database, false).await.unwrap_err()),
            "3D000",
            "{}: dropping what doesn't exist",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_encoding_that_does_not_fit_the_template_is_refused_by_the_server() {
    for server in servers() {
        let client = open(&server.params).await;
        let spec = NewDatabase {
            name: name("badenc"),
            encoding: Some("LATIN1".to_owned()),
            collation: Some("C".to_owned()),
            ctype: Some("C".to_owned()),
            ..NewDatabase::default()
        };
        let error = databases::create(&client, &spec).await.unwrap_err();

        // template1 is UTF8: the server's hint says to use template0 instead.
        assert!(
            matches!(&error, Error::Db(db) if db.code == "22023" && db.hint.as_deref().is_some_and(|hint| hint.contains("template0"))),
            "{}: {error:?}",
            server.label
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_a_database_in_use_needs_force() {
    for server in servers() {
        let client = open(&server.params).await;
        let database = name("inuse");

        databases::create(
            &client,
            &NewDatabase {
                name: database.clone(),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        let visitor = open(&server.params.with_database(&database)).await;

        assert_eq!(
            db_code(databases::remove(&client, &database, false).await.unwrap_err()),
            "55006",
            "{}: someone is connected",
            server.label
        );

        databases::remove(&client, &database, true).await.unwrap();

        assert!(
            visitor.simple_query("SELECT 1").await.is_err(),
            "the visitor was disconnected"
        );
    }
}

fn login(server: &ConnectionParams, role: &str, password: &str) -> ConnectionParams {
    ConnectionParams {
        user: role.to_owned(),
        password: Secret::new(password),
        ..server.clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn creates_a_role_that_can_log_in_with_its_password() {
    for server in servers() {
        let client = open(&server.params).await;
        let role = name("login");
        let group = name("group");

        // Leftovers from an interrupted run.
        for leftover in [&role, &group] {
            let _ = roles::remove(&client, leftover).await;
        }

        roles::create(
            &client,
            &RoleSpec {
                name: group.clone(),
                ..RoleSpec::default()
            },
        )
        .await
        .unwrap();
        roles::create(
            &client,
            &RoleSpec {
                name: role.clone(),
                login: true,
                inherit: true,
                create_db: true,
                connection_limit: Some(3),
                password: Password::Set("p'a\"ss\\word".to_owned()),
                valid_until: Some("2999-12-31T00:00:00Z".to_owned()),
                member_of: vec![Membership {
                    role: group.clone(),
                    admin: false,
                }],
                ..RoleSpec::default()
            },
        )
        .await
        .unwrap();

        let mine = open(&login(&server.params, &role, "p'a\"ss\\word")).await;

        assert_eq!(
            mine.info().session_user,
            role,
            "{}: the SCRAM verifier works",
            server.label
        );
        assert!(
            connect(&login(&server.params, &role, "wrong")).await.is_err(),
            "{}",
            server.label
        );

        let listed = roles::list(&client).await.unwrap();
        let created = listed.iter().find(|entry| entry.name == role).unwrap();

        assert!(created.login && created.create_db && !created.superuser && !created.system);
        assert_eq!(created.connection_limit, 3);
        assert_eq!(created.valid_until.as_deref(), Some("2999-12-31T00:00:00Z"));
        assert_eq!(
            created.member_of,
            vec![Membership {
                role: group.clone(),
                admin: false
            }]
        );
        assert!(
            listed
                .iter()
                .find(|entry| entry.name == group)
                .unwrap()
                .members
                .contains(&role)
        );
        assert!(
            listed
                .iter()
                .any(|entry| entry.name == "pg_read_all_data" && entry.system)
        );
        assert!(listed.iter().find(|entry| entry.name == "postgres").unwrap().current);

        roles::remove(&client, &role).await.unwrap();
        roles::remove(&client, &group).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn updates_attributes_password_and_memberships_together() {
    for server in servers() {
        let client = open(&server.params).await;
        let role = name("edit");
        let first = name("g1");
        let second = name("g2");

        for leftover in [&role, &first, &second] {
            let _ = roles::remove(&client, leftover).await;
        }

        for group in [&first, &second] {
            roles::create(
                &client,
                &RoleSpec {
                    name: group.clone(),
                    ..RoleSpec::default()
                },
            )
            .await
            .unwrap();
        }

        let base = RoleSpec {
            name: role.clone(),
            inherit: true,
            login: true,
            password: Password::Set("one".to_owned()),
            member_of: vec![Membership {
                role: first.clone(),
                admin: true,
            }],
            ..RoleSpec::default()
        };

        roles::create(&client, &base).await.unwrap();
        open(&login(&server.params, &role, "one")).await;

        roles::update(
            &client,
            &role,
            &RoleSpec {
                create_db: true,
                connection_limit: Some(2),
                password: Password::Set("two".to_owned()),
                valid_until: Some("2999-01-01T00:00:00Z".to_owned()),
                member_of: vec![Membership {
                    role: second.clone(),
                    admin: true,
                }],
                ..base.clone()
            },
        )
        .await
        .unwrap();

        assert!(connect(&login(&server.params, &role, "one")).await.is_err());
        open(&login(&server.params, &role, "two")).await;

        let edited = roles::list(&client)
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.name == role)
            .unwrap();

        assert!(edited.create_db, "{}", server.label);
        assert_eq!(edited.connection_limit, 2);
        assert_eq!(edited.valid_until.as_deref(), Some("2999-01-01T00:00:00Z"));
        assert_eq!(
            edited.member_of,
            vec![Membership {
                role: second.clone(),
                admin: true
            }],
            "{}: first revoked, second granted",
            server.label
        );

        // Downgrading the admin option, clearing the expiry and the password.
        roles::update(
            &client,
            &role,
            &RoleSpec {
                create_db: true,
                connection_limit: Some(2),
                password: Password::Remove,
                valid_until: None,
                member_of: vec![Membership {
                    role: second.clone(),
                    admin: false,
                }],
                ..base.clone()
            },
        )
        .await
        .unwrap();

        let edited = roles::list(&client)
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.name == role)
            .unwrap();

        assert_eq!(edited.valid_until.as_deref(), Some("infinity"), "{}", server.label);
        assert!(!edited.member_of[0].admin);
        assert!(
            connect(&login(&server.params, &role, "two")).await.is_err(),
            "password removed"
        );

        for gone in [&role, &first, &second] {
            roles::remove(&client, gone).await.unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_without_createrole_cannot_manage_roles() {
    for server in servers() {
        let admin = open(&server.params).await;
        let plain = name("plain");

        let _ = roles::remove(&admin, &plain).await;
        roles::create(
            &admin,
            &RoleSpec {
                name: plain.clone(),
                login: true,
                password: Password::Set("pw".to_owned()),
                ..RoleSpec::default()
            },
        )
        .await
        .unwrap();

        let client = open(&login(&server.params, &plain, "pw")).await;
        let denied = roles::create(
            &client,
            &RoleSpec {
                name: name("nope"),
                ..RoleSpec::default()
            },
        )
        .await
        .unwrap_err();

        assert_eq!(db_code(denied), "42501", "{}", server.label);
        assert_eq!(
            db_code(databases::remove(&client, "postgres", false).await.unwrap_err()),
            "42501",
            "{}",
            server.label
        );

        roles::remove(&admin, &plain).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_that_owns_objects_can_not_be_dropped() {
    for server in servers() {
        let client = open(&server.params).await;
        let role = name("owner");

        let _ = client.batch_execute(&format!("DROP OWNED BY \"{role}\"")).await;
        let _ = roles::remove(&client, &role).await;
        roles::create(
            &client,
            &RoleSpec {
                name: role.clone(),
                ..RoleSpec::default()
            },
        )
        .await
        .unwrap();

        let schema = name("ownerschema");

        client
            .batch_execute(&format!("CREATE SCHEMA \"{schema}\" AUTHORIZATION \"{role}\""))
            .await
            .unwrap();

        let refused = roles::remove(&client, &role).await.unwrap_err();

        assert_eq!(db_code(refused), "2BP01", "{}", server.label);

        client
            .batch_execute(&format!("DROP SCHEMA \"{schema}\""))
            .await
            .unwrap();
        roles::remove(&client, &role).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_settings_and_changes_them_with_alter_system() {
    for server in servers() {
        let client = open(&server.params).await;

        for parameter in ["work_mem", "search_path"] {
            settings::reset_system(&client, parameter).await.unwrap();
        }

        let all = settings::list(&client).await.unwrap();
        let work_mem = all.iter().find(|setting| setting.name == "work_mem").unwrap();

        assert_eq!(work_mem.kind, "integer", "{}", server.label);
        assert_eq!(work_mem.context, "user");
        assert_eq!(work_mem.unit.as_deref(), Some("kB"));
        assert!(work_mem.min.is_some() && work_mem.auto_value.is_none());
        assert!(all.len() > 200, "{}: {}", server.label, all.len());
        assert!(
            all.iter()
                .find(|setting| setting.name == "wal_level")
                .unwrap()
                .options
                .as_ref()
                .is_some_and(|options| options.contains(&"replica".to_owned()))
        );
        assert!(
            all.iter()
                .any(|setting| setting.name == "block_size" && setting.context == "internal"),
            "{}",
            server.label
        );

        settings::set_system(&client, "work_mem", "12MB").await.unwrap();

        let changed = settings::list(&client).await.unwrap();

        assert_eq!(
            changed
                .iter()
                .find(|setting| setting.name == "work_mem")
                .unwrap()
                .auto_value
                .as_deref(),
            Some("12MB"),
            "{}: the superuser sees postgresql.auto.conf",
            server.label
        );

        // The list parameters are stored as a list, not as one odd identifier.
        settings::set_system(&client, "search_path", "\"$user\", public, extra")
            .await
            .unwrap();

        let stored = settings::list(&client)
            .await
            .unwrap()
            .into_iter()
            .find(|setting| setting.name == "search_path")
            .unwrap()
            .auto_value;

        assert_eq!(stored.as_deref(), Some("\"$user\", public, extra"), "{}", server.label);

        assert!(settings::reload(&client).await.unwrap());

        for parameter in ["work_mem", "search_path"] {
            settings::reset_system(&client, parameter).await.unwrap();
        }

        assert!(
            settings::list(&client)
                .await
                .unwrap()
                .iter()
                .all(|setting| setting.auto_value.is_none()
                    || !["work_mem", "search_path"].contains(&setting.name.as_str())),
            "{}",
            server.label
        );
        settings::reload(&client).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_parameters_that_do_not_exist_or_are_fixed() {
    for server in servers() {
        let client = open(&server.params).await;

        for bad in ["no_such_parameter", "block_size", "work_mem\"; DROP TABLE x; --"] {
            assert!(
                matches!(settings::set_system(&client, bad, "1").await, Err(Error::Invalid(_))),
                "{}: {bad}",
                server.label
            );
        }

        let invalid = settings::set_system(&client, "work_mem", "not a number")
            .await
            .unwrap_err();

        assert_eq!(
            db_code(invalid),
            "22023",
            "{}: the server validates the value",
            server.label
        );

        let app_user = open(&login(&server.params, "app_user", "app_user")).await;
        let denied = settings::set_system(&app_user, "work_mem", "8MB").await.unwrap_err();

        assert_eq!(db_code(denied), "42501", "{}", server.label);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn installs_updates_and_removes_an_extension() {
    for server in servers() {
        let client = open(&server.params).await;
        let database = name("ext");

        let _ = databases::remove(&client, &database, true).await;
        databases::create(
            &client,
            &NewDatabase {
                name: database.clone(),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        let inside = open(&server.params.with_database(&database)).await;
        let before = extensions::list(&inside).await.unwrap();
        let trgm = before.iter().find(|entry| entry.name == "pg_trgm").unwrap();

        assert!(
            trgm.installed_version.is_none() && trgm.default_version.is_some(),
            "{}",
            server.label
        );
        assert!(trgm.trusted, "pg_trgm is trusted");
        assert!(!trgm.versions.is_empty());
        assert!(
            before
                .iter()
                .find(|entry| entry.name == "plpgsql")
                .unwrap()
                .installed_version
                .is_some()
        );

        extensions::create(
            &inside,
            &NewExtension {
                name: "pg_trgm".to_owned(),
                schema: Some("public".to_owned()),
                ..NewExtension::default()
            },
        )
        .await
        .unwrap();

        let after = extensions::list(&inside).await.unwrap();
        let installed = after.iter().find(|entry| entry.name == "pg_trgm").unwrap();

        assert_eq!(
            installed.installed_version, installed.default_version,
            "{}",
            server.label
        );
        assert_eq!(installed.schema.as_deref(), Some("public"));
        assert!(!installed.update_available);

        extensions::update(&inside, "pg_trgm").await.unwrap();
        extensions::remove(&inside, "pg_trgm").await.unwrap();

        let missing = extensions::create(
            &inside,
            &NewExtension {
                name: "no_such_extension".to_owned(),
                ..NewExtension::default()
            },
        )
        .await
        .unwrap_err();

        assert_eq!(db_code(missing), "0A000", "{}", server.label);

        drop(inside);
        databases::remove(&client, &database, true).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_tablespaces_encodings_and_collations() {
    for server in servers() {
        let client = open(&server.params).await;
        let spaces = tablespaces::list(&client).await.unwrap();
        let default = spaces.iter().find(|space| space.name == "pg_default").unwrap();

        assert!(spaces.iter().any(|space| space.name == "pg_global"), "{}", server.label);
        assert_eq!(default.owner, "postgres");
        assert!(default.location.is_empty());
        assert!(default.size.is_some_and(|size| size > 0));

        let all = encodings::list(&client).await.unwrap();
        let utf8 = all.iter().find(|encoding| encoding.name == "UTF8").unwrap();

        assert!(utf8.server && utf8.databases >= 1, "{}", server.label);
        assert!(
            all.iter()
                .any(|encoding| encoding.name == "SQL_ASCII" && encoding.server)
        );
        assert!(all.iter().any(|encoding| encoding.name == "GBK" && !encoding.server));
        assert!(all.iter().all(|encoding| !encoding.name.is_empty()));

        let page = encodings::collations(&client, None, 0, 10).await.unwrap();

        assert!(
            page.total > 3 && page.items.len() == 10,
            "{}: {}",
            server.label,
            page.total
        );

        let filtered = encodings::collations(&client, Some("posix"), 0, 50).await.unwrap();

        assert!(!filtered.items.is_empty());
        assert!(
            filtered
                .items
                .iter()
                .all(|entry| entry.name.to_lowercase().contains("posix"))
        );
        assert_eq!(filtered.total, i64::try_from(filtered.items.len()).unwrap());

        let literal_percent = encodings::collations(&client, Some("%"), 0, 50).await.unwrap();

        assert_eq!(literal_percent.total, 0, "{}: % is text, not a wildcard", server.label);
    }
}

/// `pg_database_size` fails for a database dropped while the query that asks for it runs.
#[tokio::test(flavor = "multi_thread")]
async fn listing_databases_survives_one_being_dropped_meanwhile() {
    for server in servers() {
        let admin = open(&server.params).await;
        let reader = open(&server.params).await;
        let name = format!("pgweb_vanishing_{}", std::process::id());
        let new = NewDatabase {
            name: name.clone(),
            ..NewDatabase::default()
        };
        let churn = async {
            for _ in 0..20 {
                databases::create(&admin, &new).await.unwrap();
                databases::remove(&admin, &name, true).await.unwrap();
            }
        };
        let read = async {
            loop {
                databases::list(&reader).await.expect("listing");
                databases::get(&reader, "postgres")
                    .await
                    .expect("reading one")
                    .expect("postgres is there");
            }
        };

        tokio::select! {
            () = churn => {}
            () = read => {}
        }
    }
}
