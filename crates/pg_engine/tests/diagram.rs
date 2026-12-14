mod common;

use pg_engine::builder::{self, Selection};
use pg_engine::diagram::{Diagram, diagram};
use pg_engine::{Client, ConnectionParams, connect};

use common::servers;

async fn open(params: &ConnectionParams) -> Client {
    connect(params).await.unwrap_or_else(|error| {
        panic!("{error}; start the servers with docker compose -f docker/compose.yml up -d --wait")
    })
}

fn table<'a>(diagram: &'a Diagram, name: &str) -> &'a pg_engine::diagram::Table {
    diagram
        .tables
        .iter()
        .find(|table| table.name == name)
        .unwrap_or_else(|| panic!("no table {name}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn draws_tables_keys_and_foreign_keys_without_partitions() {
    for server in servers() {
        let client = open(&server.params).await;
        let schema = format!("pgweb_diagram_{}", std::process::id());

        client
            .batch_execute(&format!(
                r#"DROP SCHEMA IF EXISTS {schema} CASCADE;
                   CREATE SCHEMA {schema};
                   CREATE TABLE {schema}."Buyers" (region int, id int, name text NOT NULL, gone int,
                                                   PRIMARY KEY (region, id));
                   ALTER TABLE {schema}."Buyers" DROP COLUMN gone;
                   CREATE TABLE {schema}.orders (
                       id bigint GENERATED ALWAYS AS IDENTITY, placed date NOT NULL, buyer int, area int,
                       amount numeric(10, 2),
                       FOREIGN KEY (area, buyer) REFERENCES {schema}."Buyers" (region, id)
                           ON DELETE CASCADE ON UPDATE SET NULL,
                       PRIMARY KEY (id, placed)
                   ) PARTITION BY RANGE (placed);
                   CREATE TABLE {schema}.orders_2026 PARTITION OF {schema}.orders
                       FOR VALUES FROM ('2026-01-01') TO ('2027-01-01');
                   CREATE TABLE {schema}.lines (
                       order_id bigint, placed date, FOREIGN KEY (order_id, placed) REFERENCES {schema}.orders
                   );
                   CREATE VIEW {schema}.a_view AS SELECT 1 AS one;"#
            ))
            .await
            .unwrap();

        let found = diagram(&client, Some(&schema)).await.unwrap();

        assert!(found.schemas.contains(&schema) && found.schemas.contains(&"public".to_owned()));
        assert!(
            !found
                .schemas
                .iter()
                .any(|name| name.starts_with("pg_") || name == "information_schema")
        );
        assert_eq!(
            found.tables.iter().map(|table| table.name.as_str()).collect::<Vec<_>>(),
            ["Buyers", "lines", "orders"],
            "{}: neither the partition nor the view",
            server.label
        );
        assert!(!found.truncated);

        let buyers = table(&found, "Buyers");

        assert_eq!(buyers.kind, "tables");
        assert_eq!(
            buyers
                .columns
                .iter()
                .map(|column| (column.name.as_str(), column.primary_key, column.not_null))
                .collect::<Vec<_>>(),
            [("region", true, true), ("id", true, true), ("name", false, true)]
        );
        assert_eq!(table(&found, "orders").columns[4].type_name, "numeric(10,2)");

        assert_eq!(
            found.foreign_keys.len(),
            2,
            "{}: not the partition's copies",
            server.label
        );

        let key = found.foreign_keys.iter().find(|key| key.table == "orders").unwrap();

        // In the order the key was written, not the table's.
        assert_eq!(key.columns, ["area", "buyer"]);
        assert_eq!(key.target_table, "Buyers");
        assert_eq!(key.target_columns, ["region", "id"]);
        assert_eq!(
            (key.on_delete.as_str(), key.on_update.as_str()),
            ("CASCADE", "SET NULL")
        );

        client
            .batch_execute(&format!(
                r#"INSERT INTO {schema}."Buyers" VALUES (1, 1, 'Ana'), (1, 2, 'O''Hara \ Co');
                   INSERT INTO {schema}.orders (placed, area, buyer, amount) VALUES ('2026-05-01', 1, 2, 12.5)"#
            ))
            .await
            .unwrap();

        let selection: Selection = serde_json::from_value(serde_json::json!({
            "tables": [
                { "schema": schema, "name": "Buyers" },
                { "schema": schema, "name": "orders",
                  "join": { "from": 0, "constraint": key.name, "toParent": false, "left": true } },
                { "schema": schema, "name": "lines",
                  "join": { "from": 1, "constraint": found.foreign_keys[0].name, "toParent": false, "left": true } },
            ],
            "columns": [
                { "table": 0, "column": "name", "sort": "ascending" },
                { "table": 1, "column": null, "aggregate": "count" },
                { "table": 1, "column": "amount", "aggregate": "sum", "alias": "Total \"sum\"" },
                { "table": 1, "column": "id", "aggregate": "countDistinct" },
                { "table": 2, "column": "order_id", "aggregate": "maximum" },
            ],
            "filters": [
                { "table": 0, "column": "name", "operator": "in", "value": "Ana, O'Hara \\ Co" },
                { "table": 0, "column": "id", "operator": "ilike", "value": "%" },
                { "table": 1, "column": "placed", "operator": "greaterOrEqual", "value": "2026-01-01" },
                { "table": 1, "column": "placed", "operator": "isNull" },
            ],
            "matchAny": true,
            "limit": 10,
        }))
        .unwrap();
        let script = builder::build(&found, &selection).unwrap();
        let rows = client
            .query(&script, &[])
            .await
            .unwrap_or_else(|error| panic!("{error}\n{script}"));

        assert_eq!(rows.len(), 2, "{}\n{script}", server.label);
        assert_eq!(rows[1].get::<_, String>(0), "O'Hara \\ Co", "{}", server.label);
        assert_eq!(rows[1].columns()[2].name(), "Total \"sum\"");

        let everything = diagram(&client, None).await.unwrap();

        assert!(everything.tables.iter().any(|table| table.schema == schema));
        assert!(!everything.tables.iter().any(|table| table.schema == "pg_catalog"));
        assert!(
            diagram(&client, Some("no such schema"))
                .await
                .unwrap()
                .tables
                .is_empty()
        );

        client
            .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
            .await
            .unwrap();
    }
}
