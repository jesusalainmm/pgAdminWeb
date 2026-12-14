mod common;

use pg_engine::design::columns::NewColumn;
use pg_engine::design::tables::{self, NewTable};
use pg_engine::objects::Changes;
use pg_engine::objects::partitions::{self, Bound, BoundValue, Strategy};
use pg_engine::objects::policies::{self, Command, Rules};
use pg_engine::objects::routines::{self, RoutineKind};
use pg_engine::objects::sequences::{self, SequenceType, Settings};
use pg_engine::objects::triggers::{self, NewTrigger, Timing};
use pg_engine::objects::types::{self, Attribute, NewDomain, TypeKind};
use pg_engine::objects::views::{self, NewView};
use pg_engine::replication::{self, Members, NewSubscription, Operations, Remote, TableName};
use pg_engine::structure::TriggerState;
use pg_engine::{Client, Error, Secret, foreign};

use common::{Scratch, code, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TABLE shop.items (id int PRIMARY KEY, label text NOT NULL, price numeric(10,2));
    INSERT INTO shop.items VALUES (1, 'a', 1.5), (2, 'b', 2.5);";

async fn value(client: &Client, sql: &str) -> String {
    client
        .query_one(sql, &[])
        .await
        .unwrap_or_else(|error| panic!("{sql}\n{error:?}"))
        .get(0)
}

fn invalid<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("expected an invalid request, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn views_keep_their_options_and_materialized_ones_are_refreshed() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_views").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;

        let view = NewView {
            name: "Cheap Items".to_owned(),
            query: "SELECT id, label FROM shop.items WHERE price < 2;\n".to_owned(),
            ..NewView::default()
        };

        views::create(&mut scratch.client, "shop", &view).await.unwrap();
        scratch
            .run(r#"ALTER VIEW shop."Cheap Items" SET (security_invoker = true, check_option = local)"#)
            .await;
        views::replace(
            &mut scratch.client,
            "shop",
            "Cheap Items",
            "SELECT id, label, price FROM shop.items WHERE price < 3;",
        )
        .await
        .unwrap();

        let facts = views::get(&scratch.client, "shop", "Cheap Items")
            .await
            .unwrap()
            .unwrap();

        assert!(facts.definition.contains("price"), "{label}");
        assert!(!facts.materialized && !facts.concurrently, "{label}");
        // Replacing a view without its options would silently make it run as its owner again.
        assert_eq!(
            facts.options,
            ["security_invoker=true", "check_option=local"],
            "{label}"
        );

        // The query can't bring a second statement with it.
        let refused = views::replace(
            &mut scratch.client,
            "shop",
            "Cheap Items",
            "SELECT id, label, price FROM shop.items; DROP TABLE shop.items",
        )
        .await;

        assert_eq!(code(refused), "42601", "{label}");
        assert_eq!(
            value(&scratch.client, "SELECT count(*)::text FROM shop.items").await,
            "2"
        );

        let totals = NewView {
            name: "totals".to_owned(),
            query: "SELECT label, sum(price) AS total FROM shop.items GROUP BY label".to_owned(),
            materialized: true,
            with_data: false,
        };

        views::create(&mut scratch.client, "shop", &totals).await.unwrap();

        let facts = views::get(&scratch.client, "shop", "totals").await.unwrap().unwrap();

        assert!(facts.materialized && !facts.populated && !facts.concurrently, "{label}");
        invalid(views::replace(&mut scratch.client, "shop", "totals", "SELECT 1").await);
        invalid(views::refresh(&mut scratch.client, "shop", "totals", true, false).await);
        views::refresh(&mut scratch.client, "shop", "totals", false, true)
            .await
            .unwrap();
        assert_eq!(
            value(&scratch.client, "SELECT count(*)::text FROM shop.totals").await,
            "2"
        );

        scratch
            .run("CREATE UNIQUE INDEX totals_label ON shop.totals (label); INSERT INTO shop.items VALUES (3, 'c', 1)")
            .await;

        assert!(
            views::get(&scratch.client, "shop", "totals")
                .await
                .unwrap()
                .unwrap()
                .concurrently
        );
        views::refresh(&mut scratch.client, "shop", "totals", true, true)
            .await
            .unwrap();
        assert_eq!(
            value(&scratch.client, "SELECT count(*)::text FROM shop.totals").await,
            "3"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sequence_is_made_changed_and_restarted() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_sequences").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;

        let settings = Settings {
            data_type: Some(SequenceType::Integer),
            increment: Some(5),
            start: Some(100),
            min: Some(1),
            ..Settings::default()
        };

        sequences::create(&mut scratch.client, "shop", "Ticket", &settings)
            .await
            .unwrap();
        assert_eq!(
            value(&scratch.client, r#"SELECT nextval('shop."Ticket"')::text"#).await,
            "100"
        );

        let changes = Settings {
            increment: Some(10),
            cycle: Some(true),
            ..Settings::default()
        };

        sequences::alter(&mut scratch.client, "shop", "Ticket", &changes, Some(500))
            .await
            .unwrap();
        assert_eq!(
            value(&scratch.client, r#"SELECT nextval('shop."Ticket"')::text"#).await,
            "500"
        );
        assert_eq!(
            value(&scratch.client, r#"SELECT nextval('shop."Ticket"')::text"#).await,
            "510",
            "{label}"
        );

        // Nothing to change is not an empty statement.
        sequences::alter(&mut scratch.client, "shop", "Ticket", &Settings::default(), None)
            .await
            .unwrap();

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_routine_is_saved_from_its_definition_and_nothing_else_is_run() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_routines").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;

        let written = "CREATE FUNCTION shop.total(tax numeric DEFAULT 0) RETURNS numeric LANGUAGE sql\n\
                       AS $$ SELECT sum(price) * (1 + tax) FROM shop.items $$";
        let oid = routines::save(&mut scratch.client, written).await.unwrap().unwrap();
        let routine = routines::get(&scratch.client, oid).await.unwrap().unwrap();

        assert_eq!(routine.summary.name, "total", "{label}");
        assert_eq!(routine.summary.kind, RoutineKind::Function, "{label}");
        assert_eq!(routine.summary.returns.as_deref(), Some("numeric"), "{label}");
        assert_eq!(routine.signature, "tax numeric DEFAULT 0", "{label}");
        assert!(!routine.security_definer && !routine.strict, "{label}");
        assert!(
            routines::call(&routine)
                .unwrap()
                .ends_with("SELECT \"shop\".\"total\"();"),
            "{label}"
        );

        // The definition the server gives back saves again, over the same routine.
        let definition = routine.definition.unwrap();
        let again = routines::save(&mut scratch.client, &definition).await.unwrap();

        assert_eq!(again, Some(oid), "{label}");

        // A body written the SQL-standard way has semicolons of its own.
        let atomic = "CREATE OR REPLACE PROCEDURE shop.restock(amount int) LANGUAGE sql\n\
                      BEGIN ATOMIC\n  UPDATE shop.items SET price = price + amount;\n  SELECT 1;\nEND;";
        let procedure = routines::save(&mut scratch.client, atomic).await.unwrap().unwrap();

        assert_eq!(
            routines::get(&scratch.client, procedure)
                .await
                .unwrap()
                .unwrap()
                .summary
                .kind,
            RoutineKind::Procedure,
            "{label}"
        );

        // Only a statement that writes a routine, and only one.
        invalid(routines::save(&mut scratch.client, "DROP TABLE shop.items").await);

        let two = "CREATE OR REPLACE FUNCTION shop.one() RETURNS int LANGUAGE sql AS 'SELECT 1'; DROP TABLE shop.items";

        assert_eq!(code(routines::save(&mut scratch.client, two).await), "42601", "{label}");
        assert_eq!(
            value(&scratch.client, "SELECT count(*)::text FROM shop.items").await,
            "2"
        );
        assert_eq!(
            code(
                routines::save(
                    &mut scratch.client,
                    "CREATE FUNCTION shop.bad() RETURNS int LANGUAGE sql AS 'SELEC'"
                )
                .await
            ),
            "42601",
            "{label}"
        );

        // Overloads are told apart by their OID.
        let other = "CREATE FUNCTION shop.total(label text) RETURNS int LANGUAGE sql AS 'SELECT 1'";
        let second = routines::save(&mut scratch.client, other).await.unwrap().unwrap();

        assert_ne!(second, oid, "{label}");

        let page = routines::list(&scratch.client, Some("shop"), Some("tot"), 0, 50)
            .await
            .unwrap();

        assert_eq!(page.total, 2, "{label}");
        assert_eq!(
            routines::list(&scratch.client, None, None, 0, 50).await.unwrap().total,
            3,
            "{label}: the system's own are left out"
        );

        let changes = Changes {
            name: Some("Sum All".to_owned()),
            comment: Some(Some("it's the sum".to_owned())),
            ..Changes::default()
        };

        routines::alter(&mut scratch.client, oid, &changes).await.unwrap();

        let renamed = routines::get(&scratch.client, oid).await.unwrap().unwrap();

        assert_eq!(renamed.summary.name, "Sum All", "{label}");
        assert_eq!(renamed.comment.as_deref(), Some("it's the sum"), "{label}");

        routines::remove(&mut scratch.client, oid, false).await.unwrap();
        assert!(routines::get(&scratch.client, oid).await.unwrap().is_none(), "{label}");
        assert!(
            routines::get(&scratch.client, second).await.unwrap().is_some(),
            "{label}"
        );
        invalid(routines::remove(&mut scratch.client, oid, false).await);

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn enums_composites_and_domains_are_made_and_changed() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_types").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;

        let client = &mut scratch.client;
        let labels = ["sad".to_owned(), "happy".to_owned()];

        types::create_enum(client, "shop", "Mood", &labels).await.unwrap();
        types::create_composite(
            client,
            "shop",
            "money",
            &[Attribute {
                name: "amount".into(),
                data_type: "numeric(10,2)".into(),
            }],
        )
        .await
        .unwrap();
        types::create_domain(
            client,
            "shop",
            "positive",
            &NewDomain {
                base_type: "int".into(),
                not_null: true,
                default: Some("1".into()),
                check: Some("VALUE > 0".into()),
            },
        )
        .await
        .unwrap();

        let page = types::list(client, Some("shop"), None, 0, 50).await.unwrap();
        let found: Vec<(&str, TypeKind)> = page.items.iter().map(|item| (item.name.as_str(), item.kind)).collect();

        // The row type of `shop.items` is not one a person made.
        assert_eq!(
            found,
            [
                ("Mood", TypeKind::Enum),
                ("money", TypeKind::Composite),
                ("positive", TypeKind::Domain)
            ],
            "{label}"
        );

        let oid = |name: &str| page.items.iter().find(|item| item.name == name).unwrap().oid;
        let (mood, money, positive) = (oid("Mood"), oid("money"), oid("positive"));

        types::add_value(client, mood, "ok", Some("happy")).await.unwrap();
        types::rename_value(client, mood, "sad", "it's sad").await.unwrap();
        assert_eq!(
            types::get(client, mood).await.unwrap().unwrap().labels,
            ["it's sad", "ok", "happy"],
            "{label}"
        );

        client
            .batch_execute(r#"ALTER TABLE shop.items ADD COLUMN mood shop."Mood""#)
            .await
            .unwrap();

        let used = types::get(client, mood).await.unwrap().unwrap().used_by;

        assert_eq!(
            (used[0].relation.as_str(), used[0].column.as_str()),
            ("items", "mood"),
            "{label}"
        );

        types::add_attribute(
            client,
            money,
            &Attribute {
                name: "currency".into(),
                data_type: "text".into(),
            },
        )
        .await
        .unwrap();
        types::drop_attribute(client, money, "amount", false).await.unwrap();

        let attributes = types::get(client, money).await.unwrap().unwrap().attributes;

        assert_eq!(attributes.len(), 1, "{label}");
        assert_eq!(attributes[0].name, "currency", "{label}");

        types::alter_domain(client, positive, None, false).await.unwrap();
        types::add_check(client, positive, Some("small"), "VALUE < 100", true)
            .await
            .unwrap();

        let domain = types::get(client, positive).await.unwrap().unwrap().domain.unwrap();

        assert_eq!(domain.base_type, "integer", "{label}");
        assert!(!domain.not_null && domain.default.is_none(), "{label}");
        assert_eq!(domain.constraints.len(), 2, "{label}");
        assert!(
            domain.constraints.iter().any(|c| c.name == "small" && !c.validated),
            "{label}"
        );

        types::validate_check(client, positive, "small").await.unwrap();
        types::drop_check(client, positive, "small", false).await.unwrap();

        // A statement for another kind of type is refused before it is sent.
        invalid(types::add_value(client, positive, "x", None).await);
        invalid(types::drop_attribute(client, mood, "x", false).await);
        assert_eq!(
            code(types::add_check(client, positive, None, "true); DROP TABLE shop.items; --", false).await),
            "42601"
        );

        let changes = Changes {
            name: Some("feeling".to_owned()),
            comment: Some(Some("how it went".to_owned())),
            ..Changes::default()
        };

        types::alter(client, mood, &changes).await.unwrap();

        let renamed = types::get(client, mood).await.unwrap().unwrap();

        assert_eq!(renamed.summary.name, "feeling", "{label}");
        assert_eq!(renamed.summary.comment.as_deref(), Some("how it went"), "{label}");

        // It is in use: only `CASCADE` takes the column with it.
        assert_eq!(code(types::remove(client, mood, false).await), "2BP01", "{label}");
        types::remove(client, mood, true).await.unwrap();
        types::remove(client, positive, false).await.unwrap();
        assert!(types::get(client, mood).await.unwrap().is_none(), "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn triggers_and_row_security_are_switched_on_and_off() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_triggers").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;
        scratch
            .run(
                "CREATE TABLE shop.log (what text);
                 CREATE FUNCTION shop.note() RETURNS trigger LANGUAGE plpgsql AS $$
                 BEGIN INSERT INTO shop.log VALUES (TG_ARGV[0]); RETURN NEW; END $$",
            )
            .await;

        let client = &mut scratch.client;
        let functions = triggers::functions(client).await.unwrap();

        assert_eq!(functions[0].name, "note", "{label}: the database's own come first");

        let trigger = NewTrigger {
            name: "on change".into(),
            timing: Some(Timing::Before),
            update: true,
            update_columns: vec!["price".into()],
            for_each_row: true,
            function_schema: "shop".into(),
            function_name: "note".into(),
            arguments: vec!["it's cheaper".into()],
            when: Some("NEW.price < OLD.price".into()),
            ..NewTrigger::default()
        };

        triggers::create(client, "shop", "items", &trigger).await.unwrap();
        client
            .batch_execute("UPDATE shop.items SET price = 1 WHERE id = 1; UPDATE shop.items SET label = 'z'")
            .await
            .unwrap();
        assert_eq!(
            value(client, "SELECT string_agg(what, ',') FROM shop.log").await,
            "it's cheaper",
            "{label}"
        );

        triggers::set_state(client, "shop", "items", "on change", TriggerState::Disabled)
            .await
            .unwrap();
        client
            .batch_execute("UPDATE shop.items SET price = 0 WHERE id = 1")
            .await
            .unwrap();
        assert_eq!(
            value(client, "SELECT count(*)::text FROM shop.log").await,
            "1",
            "{label}"
        );
        triggers::set_state(client, "shop", "items", "on change", TriggerState::Enabled)
            .await
            .unwrap();
        triggers::remove(client, "shop", "items", "on change", false)
            .await
            .unwrap();
        assert_eq!(
            value(
                client,
                "SELECT count(*)::text FROM pg_trigger WHERE tgrelid = 'shop.items'::regclass"
            )
            .await,
            "0",
            "{label}"
        );

        policies::set_security(client, "shop", "items", true, true)
            .await
            .unwrap();

        let rules = Rules {
            roles: Vec::new(),
            using: Some("id > 1".into()),
            check: Some("price >= 0".into()),
        };

        policies::create(client, "shop", "items", "visible", true, Command::All, &rules)
            .await
            .unwrap();

        let changed = Rules {
            roles: vec!["postgres".into()],
            using: Some("id > 0".into()),
            check: None,
        };

        policies::alter(client, "shop", "items", "visible", "all of them", &changed)
            .await
            .unwrap();

        let security = policies::get(client, "shop", "items").await.unwrap().unwrap();

        assert!(security.enabled && security.forced, "{label}");

        let policy = &security.policies[0];

        assert_eq!(policy.name, "all of them", "{label}");
        assert_eq!(policy.roles, ["postgres"], "{label}");
        assert_eq!(policy.command, Command::All, "{label}");
        assert!(policy.permissive, "{label}");
        assert!(policy.using.as_deref().unwrap().contains("id > 0"), "{label}");
        // What was not given stays.
        assert!(policy.check.as_deref().unwrap().contains("price >= "), "{label}");

        invalid(policies::create(client, "shop", "items", "p", true, Command::Insert, &rules).await);

        policies::remove(client, "shop", "items", "all of them").await.unwrap();
        policies::set_security(client, "shop", "items", false, false)
            .await
            .unwrap();

        let security = policies::get(client, "shop", "items").await.unwrap().unwrap();

        assert!(
            !security.enabled && !security.forced && security.policies.is_empty(),
            "{label}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn partitions_are_made_detached_and_attached() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_partitions").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;

        let column = |name: &str, data_type: &str| NewColumn {
            name: name.to_owned(),
            data_type: data_type.to_owned(),
            ..NewColumn::default()
        };
        let parent = |name: &str, strategy: Strategy, key: &str| NewTable {
            name: name.to_owned(),
            columns: vec![column("day", "date"), column("country", "text"), column("id", "int")],
            partition_by: Some((strategy, vec![key.to_owned()])),
            ..NewTable::default()
        };
        let client = &mut scratch.client;

        tables::create(client, "shop", &parent("sales", Strategy::Range, "day"))
            .await
            .unwrap();
        tables::create(client, "shop", &parent("visits", Strategy::List, "country"))
            .await
            .unwrap();
        tables::create(client, "shop", &parent("events", Strategy::Hash, "id"))
            .await
            .unwrap();

        let value_of = |text: &str| BoundValue::Value(text.to_owned());
        let early = Bound::Range {
            from: vec![BoundValue::MinValue],
            to: vec![value_of("2026-01-01")],
        };

        partitions::create(client, "shop", "sales", "shop", "sales early", &early)
            .await
            .unwrap();
        partitions::create(client, "shop", "sales", "shop", "sales_rest", &Bound::Default)
            .await
            .unwrap();

        let iberia = Bound::List {
            values: vec![value_of("es"), value_of("pt"), BoundValue::Null],
        };

        partitions::create(client, "shop", "visits", "shop", "iberia", &iberia)
            .await
            .unwrap();

        let even = Bound::Hash {
            modulus: 2,
            remainder: 0,
        };

        partitions::create(client, "shop", "events", "shop", "even", &even)
            .await
            .unwrap();

        client
            .batch_execute("INSERT INTO shop.sales VALUES ('2025-05-05', 'es', 1), ('2026-05-05', 'es', 2)")
            .await
            .unwrap();

        let found = partitions::get(client, "shop", "sales").await.unwrap().unwrap();

        assert_eq!(found.strategy, Strategy::Range, "{label}");
        assert_eq!(found.key, "RANGE (day)", "{label}");
        assert_eq!(found.columns, 1, "{label}");
        assert_eq!(found.partitions.len(), 2, "{label}");
        // The default one comes last.
        assert_eq!(found.partitions[0].name, "sales early", "{label}");
        assert_eq!(found.partitions[1].bound, "DEFAULT", "{label}");
        assert_eq!(
            partitions::get(client, "shop", "visits")
                .await
                .unwrap()
                .unwrap()
                .partitions[0]
                .bound,
            "FOR VALUES IN ('es', 'pt', NULL)",
            "{label}"
        );
        assert!(
            partitions::get(client, "shop", "items").await.unwrap().is_none(),
            "{label}"
        );

        // With a default partition PostgreSQL won't detach concurrently.
        assert_eq!(
            code(partitions::detach(client, "shop", "sales", "shop", "sales early", true).await),
            "55000",
            "{label}"
        );
        partitions::detach(client, "shop", "sales", "shop", "sales early", false)
            .await
            .unwrap();
        assert_eq!(
            value(client, "SELECT count(*)::text FROM shop.\"sales early\"").await,
            "1",
            "{label}"
        );
        partitions::attach(client, "shop", "sales", "shop", "sales early", &early)
            .await
            .unwrap();
        partitions::detach(client, "shop", "visits", "shop", "iberia", true)
            .await
            .unwrap();
        assert!(
            partitions::get(client, "shop", "visits")
                .await
                .unwrap()
                .unwrap()
                .partitions
                .is_empty()
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn publications_and_subscriptions_never_show_a_password() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_replication").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;
        scratch
            .run("CREATE SCHEMA more; CREATE TABLE more.things (id int PRIMARY KEY)")
            .await;

        let client = &mut scratch.client;
        let members = Members {
            tables: vec![TableName {
                schema: "shop".into(),
                name: "items".into(),
            }],
            schemas: vec!["more".into()],
        };
        let all = Operations {
            insert: true,
            update: true,
            delete: true,
            truncate: true,
            via_root: false,
        };

        replication::create_publication(client, "Changes", false, &members, all)
            .await
            .unwrap();

        let only_new = Operations {
            update: false,
            delete: false,
            truncate: false,
            ..all
        };

        replication::alter_publication(client, "Changes", &members, only_new)
            .await
            .unwrap();

        let publication = replication::publications(client).await.unwrap().remove(0);

        assert_eq!(publication.name, "Changes", "{label}");
        assert_eq!(publication.tables, members.tables, "{label}");
        assert_eq!(publication.schemas, ["more"], "{label}");
        assert!(
            publication.insert && !publication.update && !publication.delete,
            "{label}"
        );

        // Emptied, not dropped.
        replication::alter_publication(client, "Changes", &Members::default(), only_new)
            .await
            .unwrap();

        let publication = replication::publications(client).await.unwrap().remove(0);

        assert!(
            publication.tables.is_empty() && publication.schemas.is_empty(),
            "{label}"
        );
        replication::drop_publication(client, "Changes").await.unwrap();

        let subscription = NewSubscription {
            name: format!("copy_{}", std::process::id()),
            remote: Remote {
                host: "elsewhere.invalid".into(),
                port: 5432,
                dbname: "source".into(),
                user: "replica".into(),
                password: Secret::new("s3cret'pass"),
                ssl_mode: "prefer".into(),
            },
            publications: vec!["Changes".into()],
            connect: false,
            copy_data: false,
            enabled: false,
        };

        replication::create_subscription(client, &subscription).await.unwrap();

        let found = replication::subscriptions(client).await.unwrap().remove(0);

        assert_eq!(found.publications, ["Changes"], "{label}");
        assert!(!found.enabled, "{label}");
        assert_eq!(
            found.connection.as_deref(),
            Some("host=elsewhere.invalid port=5432 dbname=source user=replica sslmode=prefer"),
            "{label}"
        );

        // A failure to reach the other server doesn't repeat the password.
        let unreachable = NewSubscription {
            name: format!("other_{}", std::process::id()),
            connect: true,
            ..subscription.clone()
        };
        let error = replication::create_subscription(client, &unreachable)
            .await
            .unwrap_err();

        assert!(!format!("{error:?}").contains("s3cret"), "{label}: {error:?}");

        replication::drop_subscription(client, &subscription.name, true)
            .await
            .unwrap();
        assert!(replication::subscriptions(client).await.unwrap().is_empty(), "{label}");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_server_is_made_its_tables_imported_and_its_password_kept() {
    for server in servers() {
        let mut scratch = Scratch::new(&server, "objects_foreign").await;
        let label = server.label.clone();

        scratch.run(SCHEMA).await;
        scratch.run("CREATE EXTENSION postgres_fdw; CREATE SCHEMA far").await;

        // The server reaches itself, at the port it listens on rather than the one mapped outside its container.
        let port = value(&scratch.client, "SELECT current_setting('port')").await;
        let client = &mut scratch.client;
        let options = [
            ("host".to_owned(), "127.0.0.1".to_owned()),
            ("port".to_owned(), port),
            ("dbname".to_owned(), scratch.name.clone()),
        ];

        foreign::create_server(client, "Loop Back", "postgres_fdw", &options)
            .await
            .unwrap();

        let password = scratch.params.password.expose().to_owned();
        let user = scratch.params.user.clone();
        let credentials = [("user".to_owned(), user), ("password".to_owned(), password)];

        foreign::create_mapping(client, "Loop Back", None, &credentials)
            .await
            .unwrap();
        foreign::import_schema(client, "Loop Back", "shop", "far", &["items".to_owned()])
            .await
            .unwrap();
        assert_eq!(
            value(client, "SELECT count(*)::text FROM far.items").await,
            "2",
            "{label}"
        );

        let overview = foreign::overview(client).await.unwrap();
        let found = &overview.servers[0];

        assert!(
            overview.wrappers.iter().any(|w| w.name == "postgres_fdw" && w.usable),
            "{label}"
        );
        assert_eq!((found.name.as_str(), found.tables), ("Loop Back", 1), "{label}");
        assert_eq!(found.mappings[0].user, "public", "{label}");

        let secret = found.mappings[0].options.iter().find(|o| o.name == "password").unwrap();

        assert_eq!(secret.value, None, "{label}");

        foreign::drop_mapping(client, "Loop Back", None).await.unwrap();
        assert_eq!(
            code(foreign::drop_server(client, "Loop Back", false).await),
            "2BP01",
            "{label}"
        );
        foreign::drop_server(client, "Loop Back", true).await.unwrap();
        assert!(foreign::overview(client).await.unwrap().servers.is_empty(), "{label}");

        scratch.finish().await;
    }
}
