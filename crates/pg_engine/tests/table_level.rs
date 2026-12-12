mod common;

use pg_engine::catalog::Kind;
use pg_engine::operations::{self, Changes, Maintenance};
use pg_engine::structure::{self, ConstraintKind, Generated, Identity, Storage, TriggerState};

use common::{Scratch, code, servers};

const SCHEMA: &str = "
    CREATE SCHEMA shop;
    CREATE TABLE shop.customers (
        id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        email text NOT NULL COLLATE \"C\",
        name varchar(40) DEFAULT 'anonymous',
        CONSTRAINT customers_email_key UNIQUE (email)
    );
    COMMENT ON COLUMN shop.customers.email IS 'where we write';
    CREATE TABLE shop.orders (
        id bigserial PRIMARY KEY,
        customer_id int NOT NULL REFERENCES shop.customers (id) ON DELETE CASCADE,
        net numeric(10,2) NOT NULL CHECK (net >= 0),
        gross numeric(10,2) GENERATED ALWAYS AS (net * 1.21) STORED,
        placed timestamptz DEFAULT now()
    );
    CREATE INDEX orders_by_customer ON shop.orders (customer_id) WHERE net > 0;
    CREATE INDEX orders_by_double ON shop.orders ((net * 2));
    CREATE FUNCTION shop.touch() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
    CREATE TRIGGER orders_touch BEFORE UPDATE ON shop.orders FOR EACH ROW EXECUTE FUNCTION shop.touch();
    CREATE VIEW shop.big_orders AS SELECT id, net FROM shop.orders WHERE net > 100;
    CREATE MATERIALIZED VIEW shop.totals AS SELECT customer_id, sum(net) AS net FROM shop.orders GROUP BY 1;
    CREATE INDEX totals_by_customer ON shop.totals (customer_id);
    CREATE SEQUENCE shop.tickets AS int START 10 INCREMENT 5 MINVALUE 10 MAXVALUE 1000 CYCLE CACHE 3;
    INSERT INTO shop.customers (email) VALUES ('a@example.com');
    INSERT INTO shop.orders (customer_id, net) VALUES (1, 150), (1, 20);";

#[tokio::test(flavor = "multi_thread")]
async fn a_table_describes_its_columns_indexes_constraints_and_triggers() {
    for server in servers() {
        let scratch = Scratch::new(&server, "table_structure").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let customers = structure::get(&scratch.client, "shop", "customers")
            .await
            .unwrap()
            .unwrap();
        let id = &customers.columns[0];

        assert_eq!(
            (id.name.as_str(), id.data_type.as_str(), id.not_null, id.identity),
            ("id", "integer", true, Some(Identity::Always)),
            "{label}"
        );
        assert_eq!(customers.columns[1].collation.as_deref(), Some("C"), "{label}");
        assert_eq!(
            customers.columns[1].comment.as_deref(),
            Some("where we write"),
            "{label}"
        );
        assert_eq!(customers.columns[2].data_type, "character varying(40)", "{label}");
        assert_eq!(
            customers.columns[2].default.as_deref(),
            Some("'anonymous'::character varying"),
            "{label}"
        );
        assert!(
            customers.columns[0].collation.is_none(),
            "{label}: the type's own collation isn't shown"
        );

        let primary = customers
            .constraints
            .iter()
            .find(|constraint| constraint.kind == ConstraintKind::PrimaryKey)
            .unwrap();

        assert_eq!(primary.columns, ["id"], "{label}");
        assert_eq!(customers.constraints[1].kind, ConstraintKind::Unique, "{label}");
        assert_eq!(
            customers.indexes[0].name, primary.name,
            "{label}: the primary key goes first"
        );
        assert!(customers.indexes[0].primary && customers.indexes[0].unique, "{label}");
        assert_eq!(
            customers.indexes[0].constraint.as_deref(),
            Some(primary.name.as_str()),
            "{label}"
        );
        assert_eq!(customers.indexes[0].method, "btree", "{label}");
        assert_eq!(
            customers
                .referenced_by
                .iter()
                .map(|referrer| (referrer.schema.as_str(), referrer.table.as_str()))
                .collect::<Vec<_>>(),
            [("shop", "orders")],
            "{label}"
        );
        assert!(customers.sizes.total > 0 && customers.sizes.indexes > 0, "{label}");
        assert_eq!(
            customers.sizes.total,
            customers.sizes.table + customers.sizes.indexes,
            "{label}"
        );
        assert!(customers.activity.is_some(), "{label}");

        let orders = structure::get(&scratch.client, "shop", "orders")
            .await
            .unwrap()
            .unwrap();
        let gross = orders.columns.iter().find(|column| column.name == "gross").unwrap();

        assert!(gross.default.is_none(), "{label}: a generated column has no default");
        assert!(
            matches!(&gross.generated, Some(Generated { storage: Storage::Stored, expression }) if expression.contains("1.21")),
            "{label}: {:?}",
            gross.generated
        );
        assert!(
            orders.columns[0].default.as_deref().unwrap().starts_with("nextval("),
            "{label}"
        );

        let foreign = orders
            .constraints
            .iter()
            .find(|constraint| constraint.kind == ConstraintKind::Foreign)
            .unwrap();
        let target = foreign.references.as_ref().unwrap();

        assert_eq!(foreign.columns, ["customer_id"], "{label}");
        assert_eq!(
            (target.schema.as_str(), target.table.as_str(), &target.columns[..]),
            ("shop", "customers", &["id".to_owned()][..]),
            "{label}"
        );
        assert!(foreign.definition.contains("ON DELETE CASCADE"), "{label}");
        assert!(foreign.validated && foreign.enforced && !foreign.deferrable, "{label}");
        assert!(
            orders.constraints.iter().any(
                |constraint| constraint.kind == ConstraintKind::Check && constraint.definition.contains("net >= 0")
            ),
            "{label}"
        );
        assert!(
            orders
                .constraints
                .iter()
                .all(|constraint| !constraint.name.ends_with("_not_null")),
            "{label}: PostgreSQL 18's NOT NULL constraints are not listed"
        );

        let partial = orders
            .indexes
            .iter()
            .find(|index| index.name == "orders_by_customer")
            .unwrap();
        let expression = orders
            .indexes
            .iter()
            .find(|index| index.name == "orders_by_double")
            .unwrap();

        assert_eq!(partial.predicate.as_deref(), Some("(net > (0)::numeric)"), "{label}");
        assert!(
            !partial.unique && partial.valid && partial.constraint.is_none(),
            "{label}"
        );
        assert_eq!(expression.columns, ["(net * 2::numeric)"], "{label}");

        assert_eq!(
            orders.triggers.len(),
            1,
            "{label}: the foreign key's own triggers stay out"
        );
        assert_eq!(orders.triggers[0].name, "orders_touch", "{label}");
        assert_eq!(orders.triggers[0].state, TriggerState::Enabled, "{label}");
        assert!(orders.triggers[0].definition.contains("BEFORE UPDATE"), "{label}");

        scratch
            .run("ALTER TABLE shop.orders DISABLE TRIGGER orders_touch")
            .await;

        let orders = structure::get(&scratch.client, "shop", "orders")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(orders.triggers[0].state, TriggerState::Disabled, "{label}");
        assert_eq!(
            structure::clusterable_indexes(&scratch.client, "shop", "orders")
                .await
                .unwrap(),
            ["orders_by_double", "orders_pkey"],
            "{label}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn views_materialized_views_and_sequences_have_what_applies_to_them() {
    for server in servers() {
        let scratch = Scratch::new(&server, "other_structure").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let view = structure::get(&scratch.client, "shop", "big_orders")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(
            view.columns
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>(),
            ["id", "net"],
            "{label}"
        );
        assert!(
            view.indexes.is_empty() && view.constraints.is_empty() && view.triggers.is_empty(),
            "{label}"
        );
        assert_eq!(
            (view.sizes.table, view.sizes.total),
            (0, 0),
            "{label}: a view has no file"
        );
        assert!(view.activity.is_none(), "{label}");

        let totals = structure::get(&scratch.client, "shop", "totals")
            .await
            .unwrap()
            .unwrap();

        assert_eq!(totals.columns.len(), 2, "{label}");
        assert_eq!(totals.indexes.len(), 1, "{label}");
        assert!(totals.sizes.table > 0, "{label}");

        let tickets = structure::get(&scratch.client, "shop", "tickets")
            .await
            .unwrap()
            .unwrap();
        let facts = tickets.sequence.unwrap();

        assert!(tickets.columns.is_empty(), "{label}");
        assert_eq!(
            (
                facts.data_type.as_str(),
                facts.start,
                facts.min,
                facts.max,
                facts.increment,
                facts.cycle,
                facts.cache
            ),
            ("integer", 10, 10, 1000, 5, true, 3),
            "{label}"
        );
        assert_eq!(facts.last_value, None, "{label}: nextval hasn't been called");

        scratch.run("SELECT nextval('shop.tickets')").await;

        let facts = structure::get(&scratch.client, "shop", "tickets")
            .await
            .unwrap()
            .unwrap()
            .sequence
            .unwrap();

        assert!(
            facts.last_value.is_some_and(|value| value >= 10),
            "{label}: {:?}",
            facts.last_value
        );
        assert!(
            structure::get(&scratch.client, "shop", "nope").await.unwrap().is_none(),
            "{label}"
        );
        assert!(
            structure::get(&scratch.client, "nope", "customers")
                .await
                .unwrap()
                .is_none(),
            "{label}"
        );

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_table_is_renamed_moved_given_away_and_commented() {
    for server in servers() {
        let scratch = Scratch::new(&server, "table_operations").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;
        scratch.run("CREATE SCHEMA archive").await;

        let client = &scratch.client;

        operations::alter(
            client,
            Kind::Tables,
            "shop",
            "orders",
            &Changes {
                comment: Some(Some("it's \"all\" of them".to_owned())),
                name: Some("sales".to_owned()),
                schema: Some("archive".to_owned()),
                ..Changes::default()
            },
        )
        .await
        .unwrap();

        let row = client
            .query_one(
                "SELECT n.nspname::text, obj_description(c.oid, 'pg_class')
                   FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relname = 'sales'",
                &[],
            )
            .await
            .unwrap();
        let (schema, comment): (String, Option<String>) = (row.get(0), row.get(1));

        assert_eq!(
            (schema.as_str(), comment.as_deref()),
            ("archive", Some("it's \"all\" of them")),
            "{label}"
        );

        let alone = |name: &str| Changes {
            name: Some(name.to_owned()),
            ..Changes::default()
        };

        operations::alter(
            client,
            Kind::Tables,
            "archive",
            "sales",
            &Changes {
                comment: Some(None),
                ..Changes::default()
            },
        )
        .await
        .unwrap();
        operations::alter(client, Kind::Views, "shop", "big_orders", &alone("large"))
            .await
            .unwrap();
        operations::alter(client, Kind::Sequences, "shop", "tickets", &alone("passes"))
            .await
            .unwrap();
        operations::alter(client, Kind::MaterializedViews, "shop", "totals", &alone("sums"))
            .await
            .unwrap();

        let comment: Option<String> = client
            .query_one("SELECT obj_description('archive.sales'::regclass, 'pg_class')", &[])
            .await
            .unwrap()
            .get(0);

        assert_eq!(comment, None, "{label}");

        operations::alter(
            client,
            Kind::Tables,
            "archive",
            "sales",
            &Changes {
                owner: Some("app_user".to_owned()),
                ..Changes::default()
            },
        )
        .await
        .unwrap();

        let owner: String = client
            .query_one(
                "SELECT pg_get_userbyid(relowner)::text FROM pg_class WHERE relname = 'sales'",
                &[],
            )
            .await
            .unwrap()
            .get(0);
        let renamed: Vec<String> = client
            .query(
                "SELECT relname::text FROM pg_class WHERE relname IN ('large', 'passes', 'sums') ORDER BY 1",
                &[],
            )
            .await
            .unwrap()
            .iter()
            .map(|row| row.get(0))
            .collect();

        assert_eq!(owner, "app_user", "{label}");
        assert_eq!(renamed, ["large", "passes", "sums"], "{label}");
        assert_eq!(
            code(operations::alter(client, Kind::Tables, "shop", "customers", &alone("large")).await),
            "42P07",
            "{label}: the name is taken"
        );

        // The comment is applied first, but the move is refused, so nothing of it stays.
        let refused = Changes {
            comment: Some(Some("never".to_owned())),
            name: Some("clients".to_owned()),
            schema: Some("nowhere".to_owned()),
            ..Changes::default()
        };

        assert_eq!(
            code(operations::alter(client, Kind::Tables, "shop", "customers", &refused).await),
            "3F000",
            "{label}: there is no such schema"
        );

        let untouched = client
            .query_one("SELECT obj_description('shop.customers'::regclass, 'pg_class')", &[])
            .await
            .unwrap();

        assert_eq!(untouched.get::<_, Option<String>>(0), None, "{label}: all or nothing");

        scratch.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn maintenance_runs_outside_a_transaction() {
    for server in servers() {
        let scratch = Scratch::new(&server, "maintenance").await;
        let label = &server.label;

        scratch.run(SCHEMA).await;

        let client = &scratch.client;
        let tasks = [
            Maintenance::Vacuum {
                full: false,
                freeze: false,
                analyze: false,
            },
            Maintenance::Vacuum {
                full: true,
                freeze: true,
                analyze: true,
            },
            Maintenance::Analyze,
            Maintenance::Reindex { concurrently: false },
            Maintenance::Reindex { concurrently: true },
            Maintenance::Cluster {
                index: "orders_pkey".into(),
            },
        ];

        for task in &tasks {
            operations::maintain(client, Kind::Tables, "shop", "orders", task)
                .await
                .unwrap_or_else(|error| panic!("{label}: {task:?}: {error}"));
        }

        operations::maintain(
            client,
            Kind::MaterializedViews,
            "shop",
            "totals",
            &Maintenance::Reindex { concurrently: true },
        )
        .await
        .unwrap();

        let clustered = structure::get(client, "shop", "orders").await.unwrap().unwrap();

        assert!(
            clustered
                .indexes
                .iter()
                .any(|index| index.name == "orders_pkey" && index.clustered),
            "{label}"
        );

        assert_eq!(
            code(
                operations::maintain(
                    client,
                    Kind::Tables,
                    "shop",
                    "orders",
                    &Maintenance::Cluster { index: "nope".into() }
                )
                .await
            ),
            "42704",
            "{label}: an index that doesn't exist"
        );
        assert!(
            operations::maintain(client, Kind::Views, "shop", "big_orders", &Maintenance::Analyze)
                .await
                .is_err(),
            "{label}"
        );

        scratch.finish().await;
    }
}
