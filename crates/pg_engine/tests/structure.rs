mod common;

use pg_engine::catalog::Kind;
use pg_engine::ddl::{self, Script};
use pg_engine::privileges::{self, Grant, PUBLIC, Target};
use pg_engine::relations::{self, TruncateOptions};
use pg_engine::schemas;
use pg_engine::server::databases::{self, NewDatabase};
use pg_engine::{Client, ConnectionParams, Error, Secret, connect};

use common::servers;

async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

/// A database of its own, so the schemas and tables a test makes never meet another test's.
struct Scratch {
    admin: Client,
    name: String,
    client: Client,
    params: ConnectionParams,
}

impl Scratch {
    async fn new(server: &common::TestServer, test: &str) -> Self {
        let admin = open(&server.params).await;
        let name = format!("pgweb_{test}_{}", std::process::id());

        databases::remove(&admin, &name, true).await.ok();
        databases::create(
            &admin,
            &NewDatabase {
                name: name.clone(),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        let params = server.params.with_database(&name);
        let client = open(&params).await;

        Self {
            admin,
            name,
            client,
            params,
        }
    }

    async fn run(&self, sql: &str) {
        self.client
            .batch_execute(sql)
            .await
            .unwrap_or_else(|error| panic!("{sql}\n{error}"));
    }

    async fn finish(self) {
        drop(self.client);
        databases::remove(&self.admin, &self.name, true).await.unwrap();
    }
}

fn code<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Db(db)) => db.code,
        other => panic!("expected a database error, got {other:?}"),
    }
}

/// The privileges `who` has in `privileges`, or `None` if it isn't listed.
fn entry<'a>(privileges: &'a privileges::Privileges, who: &str) -> Option<Vec<&'a str>> {
    privileges
        .entries
        .iter()
        .find(|entry| entry.grantee == who)
        .map(|entry| entry.grants.iter().map(|grant| grant.privilege.as_str()).collect())
}

fn grant(privilege: &str, grant_option: bool) -> Grant {
    Grant {
        privilege: privilege.to_owned(),
        grant_option,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_schema_is_created_described_renamed_and_dropped() {
    for server in servers() {
        let scratch = Scratch::new(&server, "schemas").await;
        let label = &server.label;

        schemas::create(&scratch.client, "sales", Some("postgres"))
            .await
            .unwrap();
        scratch
            .run("CREATE TABLE sales.orders (id int); INSERT INTO sales.orders VALUES (1); CREATE VIEW sales.recent AS SELECT * FROM sales.orders; CREATE SEQUENCE sales.ids")
            .await;

        let sales = schemas::get(&scratch.client, "sales").await.unwrap().unwrap();

        assert_eq!(
            (
                sales.owner.as_str(),
                sales.system,
                sales.tables,
                sales.views,
                sales.sequences
            ),
            ("postgres", false, 1, 1, 1),
            "{label}"
        );
        assert!(sales.size > 0 && sales.can_use && sales.can_create, "{label}");

        let all = schemas::list(&scratch.client).await.unwrap();

        assert!(all.iter().any(|schema| schema.name == "pg_catalog" && schema.system));
        assert!(all.iter().any(|schema| schema.name == "public" && !schema.system));
        assert!(!all.iter().any(|schema| schema.name.starts_with("pg_toast")));
        assert!(all.iter().any(|schema| schema.name == "sales"));
        assert!(
            all.iter().position(|schema| schema.name == "sales")
                < all.iter().position(|schema| schema.name == "pg_catalog"),
            "user schemas come before the system ones"
        );

        schemas::set_comment(&scratch.client, "sales", Some("it's \"sales\""))
            .await
            .unwrap();
        assert_eq!(
            schemas::get(&scratch.client, "sales")
                .await
                .unwrap()
                .unwrap()
                .comment
                .as_deref(),
            Some("it's \"sales\""),
            "{label}"
        );
        schemas::set_comment(&scratch.client, "sales", None).await.unwrap();
        assert!(
            schemas::get(&scratch.client, "sales")
                .await
                .unwrap()
                .unwrap()
                .comment
                .is_none()
        );

        schemas::set_owner(&scratch.client, "sales", "app_user").await.unwrap();
        assert_eq!(
            schemas::get(&scratch.client, "sales").await.unwrap().unwrap().owner,
            "app_user"
        );

        schemas::rename(&scratch.client, "sales", "ventas").await.unwrap();
        assert!(schemas::get(&scratch.client, "sales").await.unwrap().is_none());
        assert_eq!(
            schemas::get(&scratch.client, "ventas").await.unwrap().unwrap().tables,
            1
        );

        // The same name twice, and a schema that still holds objects, are refused with the server's codes.
        assert_eq!(
            code(schemas::create(&scratch.client, "ventas", None).await),
            "42P06",
            "{label}"
        );
        assert_eq!(
            code(schemas::remove(&scratch.client, "ventas", false).await),
            "2BP01",
            "{label}"
        );

        schemas::remove(&scratch.client, "ventas", true).await.unwrap();
        assert!(schemas::get(&scratch.client, "ventas").await.unwrap().is_none());

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn relations_are_listed_with_their_facts_filtered_and_paged() {
    for server in servers() {
        let scratch = Scratch::new(&server, "relations").await;
        let label = &server.label;

        scratch
            .run(
                "CREATE SCHEMA s;
                 CREATE TABLE s.a (id int PRIMARY KEY); INSERT INTO s.a SELECT generate_series(1, 3); ANALYZE s.a;
                 CREATE TABLE s.b (id int);
                 COMMENT ON TABLE s.b IS 'the b table';
                 CREATE TABLE \"s\".\"we\"\"ird%\" (id int);
                 CREATE VIEW s.v AS SELECT * FROM s.a;
                 CREATE MATERIALIZED VIEW s.m AS SELECT * FROM s.a;
                 CREATE SEQUENCE s.q;
                 CREATE TABLE s.p (d date) PARTITION BY RANGE (d);
                 CREATE TABLE s.p1 PARTITION OF s.p FOR VALUES FROM ('2024-01-01') TO ('2025-01-01')",
            )
            .await;

        let page = relations::list(&scratch.client, "s", None, None, 0, 100).await.unwrap();
        let by_name = |name: &str| page.items.iter().find(|entry| entry.name == name).unwrap();

        assert_eq!(page.total, 8, "{label}");
        assert_eq!(by_name("a").kind, Kind::Tables);
        assert_eq!(by_name("a").estimated_rows, Some(3), "{label}");
        assert!(by_name("a").size.unwrap() > 0);
        assert_eq!(by_name("b").comment.as_deref(), Some("the b table"));
        assert_eq!(by_name("v").kind, Kind::Views);
        assert!(by_name("v").size.is_none() && by_name("v").estimated_rows.is_none());
        assert_eq!(by_name("m").kind, Kind::MaterializedViews);
        assert!(by_name("m").size.unwrap() > 0);
        assert_eq!(by_name("q").kind, Kind::Sequences);
        assert_eq!(by_name("p").kind, Kind::Tables);
        assert_eq!(by_name("p1").partition_of.as_deref(), Some("p"), "{label}");
        assert!(by_name("p").partition_of.is_none());
        // Index relations are not listed.
        assert!(!page.items.iter().any(|entry| entry.name.ends_with("_pkey")));

        let views = relations::list(&scratch.client, "s", Some(Kind::Views), None, 0, 100)
            .await
            .unwrap();

        assert_eq!(
            views.items.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
            ["v"]
        );

        let functions = relations::list(&scratch.client, "s", Some(Kind::Functions), None, 0, 100)
            .await
            .unwrap();

        assert_eq!(functions.total, 0, "only relations are listed here");

        // The filter matches text: `%` is a percent sign, not a wildcard.
        let percent = relations::list(&scratch.client, "s", None, Some("%"), 0, 100)
            .await
            .unwrap();

        assert_eq!(percent.items.len(), 1, "{label}");
        assert_eq!(percent.items[0].name, "we\"ird%");

        let paged = relations::list(&scratch.client, "s", None, None, 2, 3).await.unwrap();

        assert_eq!((paged.items.len(), paged.total), (3, 8), "{label}");

        // Past the last page there is no row to carry the total, and it is still the number that match.
        let beyond = relations::list(&scratch.client, "s", None, None, 40, 3).await.unwrap();

        assert_eq!((beyond.items.len(), beyond.total), (0, 8), "{label}");
        assert_eq!(paged.items[0].name, page.items[2].name);

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tables_are_truncated_and_relations_dropped_all_or_nothing() {
    for server in servers() {
        let scratch = Scratch::new(&server, "batches").await;
        let label = &server.label;

        scratch
            .run(
                "CREATE SCHEMA s;
                 CREATE TABLE s.parent (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY);
                 CREATE TABLE s.child (parent_id int REFERENCES s.parent(id));
                 CREATE TABLE s.loose (id serial);
                 INSERT INTO s.parent DEFAULT VALUES; INSERT INTO s.parent DEFAULT VALUES;
                 INSERT INTO s.child VALUES (1);
                 INSERT INTO s.loose DEFAULT VALUES;
                 CREATE VIEW s.v AS SELECT * FROM s.parent;
                 CREATE VIEW s.w AS SELECT * FROM s.loose",
            )
            .await;

        let count = async |table: &str| -> i64 {
            scratch
                .client
                .query_one(&format!("SELECT count(*) FROM s.{table}"), &[])
                .await
                .unwrap()
                .get(0)
        };
        let names = |values: &[&str]| values.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>();

        // A table another one references can't be emptied alone; nothing changes when it is refused.
        assert_eq!(
            code(relations::truncate(&scratch.client, "s", &names(&["parent"]), TruncateOptions::default()).await),
            "0A000",
            "{label}"
        );
        assert_eq!(count("parent").await, 2);

        // Listing both makes it work, and the identity starts again only when asked.
        relations::truncate(
            &scratch.client,
            "s",
            &names(&["parent", "child", "loose"]),
            TruncateOptions::default(),
        )
        .await
        .unwrap();
        assert_eq!(
            (count("parent").await, count("child").await, count("loose").await),
            (0, 0, 0)
        );

        scratch.run("INSERT INTO s.parent DEFAULT VALUES").await;
        assert_eq!(
            scratch
                .client
                .query_one("SELECT max(id) FROM s.parent", &[])
                .await
                .unwrap()
                .get::<_, i32>(0),
            3,
            "the identity kept counting"
        );

        let restart = TruncateOptions {
            restart_identity: true,
            cascade: true,
        };

        relations::truncate(&scratch.client, "s", &names(&["parent"]), restart)
            .await
            .unwrap();
        scratch.run("INSERT INTO s.parent DEFAULT VALUES").await;
        assert_eq!(
            scratch
                .client
                .query_one("SELECT max(id) FROM s.parent", &[])
                .await
                .unwrap()
                .get::<_, i32>(0),
            1,
            "{label}"
        );

        // A view isn't a table.
        assert_eq!(
            code(relations::truncate(&scratch.client, "s", &names(&["v"]), TruncateOptions::default()).await),
            "42809",
            "{label}"
        );

        let target = |kind, name: &str| relations::Target {
            kind,
            name: name.to_owned(),
        };

        // Dropping a table a view reads is refused, and takes nothing else with it.
        assert_eq!(
            code(
                relations::remove(
                    &scratch.client,
                    "s",
                    &[target(Kind::Tables, "parent"), target(Kind::Tables, "loose")],
                    false
                )
                .await
            ),
            "2BP01",
            "{label}"
        );
        assert_eq!(count("loose").await, 0, "all or nothing");

        // Choosing the view too puts it first, so no cascade is needed.
        relations::remove(
            &scratch.client,
            "s",
            &[
                target(Kind::Tables, "child"),
                target(Kind::Tables, "parent"),
                target(Kind::Views, "v"),
            ],
            false,
        )
        .await
        .unwrap();

        let left = relations::list(&scratch.client, "s", None, None, 0, 100).await.unwrap();

        assert_eq!(
            left.items.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
            ["loose", "loose_id_seq", "w"],
            "{label}"
        );

        // The sequence a serial column owns goes with its table, so dropping it too finds it already gone.
        relations::remove(
            &scratch.client,
            "s",
            &[
                target(Kind::Sequences, "loose_id_seq"),
                target(Kind::Views, "w"),
                target(Kind::Tables, "loose"),
            ],
            false,
        )
        .await
        .unwrap();
        assert_eq!(
            relations::list(&scratch.client, "s", None, None, 0, 100)
                .await
                .unwrap()
                .total,
            0,
            "{label}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn privileges_are_read_and_set_on_databases_and_schemas() {
    for server in servers() {
        let scratch = Scratch::new(&server, "privileges").await;
        let label = &server.label;
        let database = Target::Database(&scratch.name);

        let before = privileges::list(&scratch.admin, database).await.unwrap().unwrap();
        // Nobody has changed the ACL, so these are the defaults: the owner can do everything, PUBLIC can connect.
        assert_eq!(before.owner, "postgres");
        assert_eq!(before.entries[0].grantee, PUBLIC, "public comes first");
        assert_eq!(entry(&before, PUBLIC), Some(vec!["CONNECT", "TEMPORARY"]), "{label}");
        assert_eq!(
            entry(&before, "postgres"),
            Some(vec!["CONNECT", "CREATE", "TEMPORARY"]),
            "{label}"
        );
        assert_eq!(before.applicable, ["CONNECT", "CREATE", "TEMPORARY"]);

        privileges::apply(
            &scratch.admin,
            database,
            "app_user",
            &[grant("connect", true), grant("CREATE", false)],
        )
        .await
        .unwrap();

        let after = privileges::list(&scratch.admin, database).await.unwrap().unwrap();
        let app = after.entries.iter().find(|entry| entry.grantee == "app_user").unwrap();

        assert_eq!(app.grants, [grant("CONNECT", true), grant("CREATE", false)], "{label}");

        // Changing one privilege touches only that one.
        privileges::apply(&scratch.admin, database, "app_user", &[grant("CONNECT", false)])
            .await
            .unwrap();
        assert_eq!(
            privileges::list(&scratch.admin, database)
                .await
                .unwrap()
                .unwrap()
                .entries
                .iter()
                .find(|entry| entry.grantee == "app_user")
                .unwrap()
                .grants,
            [grant("CONNECT", false)]
        );

        privileges::apply(&scratch.admin, database, "app_user", &[])
            .await
            .unwrap();
        assert!(
            entry(
                &privileges::list(&scratch.admin, database).await.unwrap().unwrap(),
                "app_user"
            )
            .is_none()
        );

        // PUBLIC loses its default privileges the same way.
        privileges::apply(&scratch.admin, database, PUBLIC, &[grant("CONNECT", false)])
            .await
            .unwrap();
        assert_eq!(
            entry(
                &privileges::list(&scratch.admin, database).await.unwrap().unwrap(),
                PUBLIC
            ),
            Some(vec!["CONNECT"]),
            "{label}"
        );

        // Text that isn't a privilege of the object never reaches the server.
        assert!(matches!(
            privileges::apply(&scratch.admin, database, "app_user", &[grant("ALL", false)]).await,
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            privileges::apply(
                &scratch.admin,
                Target::Schema("public"),
                "app_user",
                &[grant("CONNECT", false)]
            )
            .await,
            Err(Error::Invalid(_))
        ));

        // A schema has its own two.
        scratch.run("CREATE SCHEMA s").await;

        let schema = Target::Schema("s");

        privileges::apply(&scratch.client, schema, "app_user", &[grant("USAGE", false)])
            .await
            .unwrap();

        let listed = privileges::list(&scratch.client, schema).await.unwrap().unwrap();

        assert_eq!(entry(&listed, "app_user"), Some(vec!["USAGE"]), "{label}");
        assert_eq!(entry(&listed, "postgres"), Some(vec!["USAGE", "CREATE"]), "{label}");
        assert!(
            privileges::list(&scratch.client, Target::Schema("nope"))
                .await
                .unwrap()
                .is_none()
        );

        // A role that can't change them gets told, instead of a success that changed nothing.
        let mut app = scratch.params.clone();

        app.user = "app_user".to_owned();
        app.password = Secret::new("app_user");

        let as_app = open(&app).await;

        assert_eq!(
            code(privileges::apply(&as_app, schema, "certuser", &[grant("USAGE", false)]).await),
            "01007",
            "{label}"
        );

        drop(as_app);
        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_database_is_commented_given_away_renamed_and_copied() {
    for server in servers() {
        let admin = open(&server.params).await;
        let label = &server.label;
        let source = format!("pgweb_dbops_{}", std::process::id());
        let renamed = format!("{source}_new");
        let copy = format!("{source}_copy");

        for name in [&source, &renamed, &copy] {
            databases::remove(&admin, name, true).await.ok();
        }

        databases::create(
            &admin,
            &NewDatabase {
                name: source.clone(),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        {
            let inside = open(&server.params.with_database(&source)).await;

            inside
                .batch_execute("CREATE TABLE marker (id int); INSERT INTO marker VALUES (42)")
                .await
                .unwrap();
        }

        databases::set_comment(&admin, &source, Some("the \"source\""))
            .await
            .unwrap();
        databases::set_owner(&admin, &source, "app_user").await.unwrap();

        let entry = databases::get(&admin, &source).await.unwrap().unwrap();

        assert_eq!(entry.comment.as_deref(), Some("the \"source\""), "{label}");
        assert_eq!(entry.owner, "app_user");
        assert!(databases::get(&admin, "no_such_database").await.unwrap().is_none());

        // A copy takes the contents, and the template can't have anybody connected.
        databases::create(
            &admin,
            &NewDatabase {
                name: copy.clone(),
                template: Some(source.clone()),
                owner: Some("postgres".to_owned()),
                ..NewDatabase::default()
            },
        )
        .await
        .unwrap();

        let in_copy = open(&server.params.with_database(&copy)).await;

        assert_eq!(
            in_copy
                .query_one("SELECT id FROM marker", &[])
                .await
                .unwrap()
                .get::<_, i32>(0),
            42,
            "{label}"
        );
        drop(in_copy);

        databases::rename(&admin, &source, &renamed).await.unwrap();
        assert!(databases::get(&admin, &source).await.unwrap().is_none());
        assert_eq!(
            databases::get(&admin, &renamed).await.unwrap().unwrap().owner,
            "app_user"
        );

        databases::set_comment(&admin, &renamed, None).await.unwrap();
        assert!(
            databases::get(&admin, &renamed)
                .await
                .unwrap()
                .unwrap()
                .comment
                .is_none()
        );

        // The name is taken.
        assert_eq!(
            code(databases::rename(&admin, &copy, &renamed).await),
            "42P04",
            "{label}"
        );

        for name in [&renamed, &copy] {
            databases::remove(&admin, name, true).await.unwrap();
        }
    }
}

/// The script of each relation of `src`, in the order a person would choose them.
async fn scripts_of(client: &Client, names: &[(&str, &str)]) -> Vec<Script> {
    let mut scripts = Vec::new();

    for (schema, name) in names {
        scripts.push(
            ddl::relation(client, schema, name)
                .await
                .unwrap()
                .unwrap_or_else(|| panic!("{schema}.{name} has no script")),
        );
    }

    scripts
}

#[tokio::test(flavor = "multi_thread")]
async fn show_create_writes_what_recreates_the_same_objects() {
    for server in servers() {
        let scratch = Scratch::new(&server, "ddl").await;
        let label = &server.label;
        let major = scratch.client.info().version.major();

        scratch
            .run(
                "CREATE SCHEMA fn; CREATE SCHEMA src;
                 CREATE FUNCTION fn.touch() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NEW; END $$;
                 CREATE TABLE src.parent (
                     id integer GENERATED ALWAYS AS IDENTITY (START WITH 10 INCREMENT BY 5) PRIMARY KEY,
                     name text NOT NULL DEFAULT 'it''s',
                     code varchar(10) COLLATE \"C\",
                     total numeric(10, 2) GENERATED ALWAYS AS (id * 2) STORED,
                     note text
                 ) WITH (fillfactor = 80);
                 CREATE TABLE src.child (
                     id serial PRIMARY KEY,
                     parent_id integer NOT NULL REFERENCES src.parent (id) ON DELETE CASCADE,
                     qty integer CONSTRAINT qty_positive CHECK (qty > 0),
                     UNIQUE (parent_id, qty)
                 );
                 CREATE INDEX child_qty_idx ON src.child (qty) WHERE qty > 5;
                 CREATE TRIGGER child_touch BEFORE INSERT ON src.child FOR EACH ROW EXECUTE FUNCTION fn.touch();
                 CREATE TRIGGER child_touch_off AFTER DELETE ON src.child FOR EACH ROW EXECUTE FUNCTION fn.touch();
                 ALTER TABLE src.child DISABLE TRIGGER child_touch_off;
                 CREATE VIEW src.v WITH (security_barrier = true) AS SELECT id, name FROM src.parent WHERE id > 1;
                 CREATE MATERIALIZED VIEW src.m AS SELECT count(*) AS n FROM src.child;
                 CREATE INDEX m_idx ON src.m (n);
                 CREATE SEQUENCE src.q AS integer INCREMENT BY 2 MINVALUE 5 MAXVALUE 100 START 7 CACHE 3 CYCLE;
                 CREATE TABLE src.part (id int, d date) PARTITION BY RANGE (d);
                 CREATE TABLE src.part_2024 PARTITION OF src.part FOR VALUES FROM ('2024-01-01') TO ('2025-01-01');
                 CREATE TABLE src.kid () INHERITS (src.parent);
                 CREATE UNLOGGED TABLE src.scratch (x int);
                 COMMENT ON TABLE src.parent IS 'it''s the parent';
                 COMMENT ON COLUMN src.parent.note IS 'a ''note''';
                 COMMENT ON VIEW src.v IS 'a view';
                 ALTER TABLE src.parent ENABLE ROW LEVEL SECURITY;
                 CREATE POLICY readable ON src.parent FOR SELECT USING (id > 0);
                 CREATE POLICY writable ON src.parent AS RESTRICTIVE FOR UPDATE TO app_user USING (true) WITH CHECK (id > 0)",
            )
            .await;

        if major >= 18 {
            scratch
                .run("ALTER TABLE src.parent ADD COLUMN half numeric GENERATED ALWAYS AS (id / 2.0) VIRTUAL")
                .await;
        }

        let order = [
            ("src", "child_id_seq"),
            ("src", "q"),
            ("src", "parent"),
            ("src", "child"),
            ("src", "part"),
            ("src", "part_2024"),
            ("src", "kid"),
            ("src", "scratch"),
            ("src", "v"),
            ("src", "m"),
        ];
        let first = scripts_of(&scratch.client, &order).await;
        let text = Script::combine(&first);

        // What was written is what PostgreSQL has.
        let has = |fragment: &str| assert!(text.contains(fragment), "{label}: missing {fragment:?} in\n{text}");

        has("CREATE TABLE src.parent (");
        has("id integer GENERATED ALWAYS AS IDENTITY (INCREMENT BY 5 START WITH 10) NOT NULL");
        has("name text DEFAULT 'it''s'::text NOT NULL");
        has("code character varying(10) COLLATE pg_catalog.\"C\"");
        has("total numeric(10,2) GENERATED ALWAYS AS (id * 2) STORED");
        has("CONSTRAINT parent_pkey PRIMARY KEY (id)");
        has("WITH (fillfactor=80);");
        has("CONSTRAINT qty_positive CHECK (qty > 0)");
        has(
            "ALTER TABLE ONLY src.child ADD CONSTRAINT child_parent_id_fkey FOREIGN KEY (parent_id) REFERENCES src.parent(id) ON DELETE CASCADE;",
        );
        has("CREATE INDEX child_qty_idx ON src.child USING btree (qty) WHERE qty > 5;");
        has("CREATE TRIGGER child_touch BEFORE INSERT ON src.child FOR EACH ROW EXECUTE FUNCTION fn.touch();");
        has("ALTER TABLE src.child DISABLE TRIGGER child_touch_off;");
        has("CREATE OR REPLACE VIEW src.v\nWITH (security_barrier=true) AS");
        has("CREATE MATERIALIZED VIEW src.m AS");
        has("WITH DATA;");
        has("CREATE INDEX m_idx ON src.m USING btree (n);");
        has(
            "CREATE SEQUENCE src.q\n    AS integer\n    INCREMENT BY 2\n    MINVALUE 5\n    MAXVALUE 100\n    START WITH 7\n    CACHE 3\n    CYCLE;",
        );
        has("CREATE SEQUENCE src.child_id_seq\n    AS integer");
        has("ALTER SEQUENCE src.child_id_seq OWNED BY src.child.id;");
        has("CREATE TABLE src.part (");
        has("PARTITION BY RANGE (d);");
        has("CREATE TABLE src.part_2024 PARTITION OF src.part\n    FOR VALUES FROM ('2024-01-01') TO ('2025-01-01');");
        has("INHERITS (src.parent);");
        has("CREATE UNLOGGED TABLE src.scratch");
        has("COMMENT ON TABLE src.parent IS 'it''s the parent';");
        has("COMMENT ON COLUMN src.parent.note IS 'a ''note''';");
        has("COMMENT ON VIEW src.v IS 'a view';");
        has("ALTER TABLE src.parent ENABLE ROW LEVEL SECURITY;");
        has("CREATE POLICY readable ON src.parent FOR SELECT USING ((id > 0));");
        has(
            "CREATE POLICY writable ON src.parent AS RESTRICTIVE FOR UPDATE TO app_user USING (true) WITH CHECK ((id > 0));",
        );
        has("ALTER TABLE src.parent OWNER TO postgres;");

        if major >= 18 {
            has("half numeric GENERATED ALWAYS AS (id::numeric / 2.0),");
            assert!(
                !text.contains("half numeric GENERATED ALWAYS AS (id::numeric / 2.0) STORED"),
                "{label}: virtual"
            );
        }

        // The partition and the child are written after the tables they come from.
        assert!(text.find("CREATE TABLE src.parent").unwrap() < text.find("CREATE TABLE src.part_2024").unwrap());
        assert!(text.find("CREATE SEQUENCE src.child_id_seq").unwrap() < text.find("CREATE TABLE src.child").unwrap());

        // And it runs: drop everything, run the script, and the script of the result is the same.
        scratch.run("DROP SCHEMA src CASCADE; CREATE SCHEMA src").await;
        scratch
            .client
            .batch_execute(&text)
            .await
            .unwrap_or_else(|error| panic!("{label}: the script doesn't run: {error}\n{text}"));

        let second = Script::combine(&scripts_of(&scratch.client, &order).await);

        assert_eq!(second, text, "{label}: the script of the recreated objects differs");

        assert!(ddl::relation(&scratch.client, "src", "nope").await.unwrap().is_none());

        scratch.finish().await;
    }
}
