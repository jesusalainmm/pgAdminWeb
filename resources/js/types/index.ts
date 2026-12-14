/** The connection the session is working on, as the server shares it with every page. */
export interface ConnectionView {
    name: string;
    profileId: number | null;
    host: string;
    port: number;
    user: string;
    database: string;
    version: string;
    ssl: boolean;
    color: string | null;
    readOnly: boolean;
    /** The SSH server the connection goes through, or null for a direct one. */
    via: string | null;
}

export type SshAuth = 'password' | 'key';

export interface ProfileSummary {
    id: number;
    name: string;
    folder: string | null;
    color: string | null;
    host: string;
    port: number;
    username: string;
    dbname: string;
    sslMode: SslMode;
    sslCa: string | null;
    sslCert: string | null;
    hasPassword: boolean;
    hasSslKey: boolean;
    connectTimeout: number;
    applicationName: string | null;
    searchPath: string | null;
    statementTimeoutMs: number | null;
    readOnly: boolean;
    sshHost: string | null;
    sshPort: number;
    sshUser: string | null;
    sshAuth: SshAuth;
    sshHostKey: string | null;
    hasSshPassword: boolean;
    hasSshKey: boolean;
    lastVersion: string | null;
    lastConnectedAt: string | null;
}

export const SSL_MODES = ['disable', 'allow', 'prefer', 'require', 'verify-ca', 'verify-full'] as const;

export type SslMode = (typeof SSL_MODES)[number];

export interface ServerInfo {
    version: { num: number; major: number; minor: number };
    versionText: string;
    support: string;
    /** Feature flags of this server version, next to the version itself. */
    capabilities: Record<string, unknown>;
    sessionUser: string;
    database: string;
    isSuperuser: boolean;
    ssl: boolean;
}

export interface Toast {
    kind: 'success' | 'error';
    message: string;
}

/** Where a page is in the server > database > schema > object hierarchy. */
export interface Nav {
    database: string;
    schema?: string;
    kind?: string;
    object?: string;
}

export type Kind =
    | 'tables'
    | 'views'
    | 'materialized-views'
    | 'foreign-tables'
    | 'sequences'
    | 'functions'
    | 'procedures'
    | 'types'
    | 'domains';

export const KIND_LABELS: Record<Kind, string> = {
    tables: 'Tablas',
    views: 'Vistas',
    'materialized-views': 'Vistas materializadas',
    'foreign-tables': 'Tablas foráneas',
    sequences: 'Secuencias',
    functions: 'Funciones',
    procedures: 'Procedimientos',
    types: 'Tipos',
    domains: 'Dominios',
};

export const KIND_SINGULAR: Record<Kind, string> = {
    tables: 'Tabla',
    views: 'Vista',
    'materialized-views': 'Vista materializada',
    'foreign-tables': 'Tabla foránea',
    sequences: 'Secuencia',
    functions: 'Función',
    procedures: 'Procedimiento',
    types: 'Tipo',
    domains: 'Dominio',
};

/** Kinds that are rows of pg_class and have a page of their own. */
export const RELATION_KINDS: readonly Kind[] = ['tables', 'views', 'materialized-views', 'foreign-tables', 'sequences'];

export interface SchemaEntry {
    name: string;
    system: boolean;
}

export interface KindCount {
    kind: Kind;
    count: number;
}

export interface ObjectEntry {
    name: string;
    detail: string | null;
    /** The OID of a routine, type or domain, which is how its page is addressed. */
    id: number | null;
}

export interface ObjectPage {
    items: ObjectEntry[];
    total: number;
}

export interface RelationInfo {
    kind: Kind;
    owner: string;
    estimatedRows: number | null;
    comment: string | null;
}

export interface SchemaDetail {
    name: string;
    owner: string;
    /** `pg_catalog`, `information_schema` and the `pg_*` ones: they can't be renamed or dropped. */
    system: boolean;
    comment: string | null;
    tables: number;
    views: number;
    sequences: number;
    size: number;
    canUse: boolean;
    canCreate: boolean;
}

export interface RelationEntry {
    name: string;
    kind: Kind;
    owner: string;
    estimatedRows: number | null;
    size: number | null;
    comment: string | null;
    partitionOf: string | null;
}

export interface RelationPage {
    items: RelationEntry[];
    total: number;
}

export interface RelationQuery {
    kind: Kind | null;
    filter: string | null;
    page: number;
    pageSize: number;
}

export interface Grant {
    privilege: string;
    grantOption: boolean;
}

export interface PrivilegeEntry {
    /** A role name, or `public` for every role. */
    grantee: string;
    grants: Grant[];
}

export interface Privileges {
    owner: string;
    applicable: string[];
    entries: PrivilegeEntry[];
}

export interface DatabaseEntry {
    name: string;
    owner: string;
    encoding: string;
    localeProvider: 'libc' | 'icu' | 'builtin';
    collation: string | null;
    ctype: string | null;
    locale: string | null;
    tablespace: string;
    /** -1 means no limit. */
    connectionLimit: number;
    isTemplate: boolean;
    allowConnections: boolean;
    canConnect: boolean;
    size: number | null;
    connections: number;
    comment: string | null;
}

export interface DatabaseOptions {
    canCreate: boolean;
    owners: string[];
    templates: string[];
    tablespaces: string[];
    encodings: string[];
    locales: string[];
}

export interface Membership {
    role: string;
    admin: boolean;
}

export interface RoleEntry {
    name: string;
    superuser: boolean;
    createDb: boolean;
    createRole: boolean;
    inherit: boolean;
    login: boolean;
    replication: boolean;
    bypassRls: boolean;
    connectionLimit: number;
    /** ISO 8601 in UTC, or `infinity`. */
    validUntil: string | null;
    comment: string | null;
    system: boolean;
    current: boolean;
    memberOf: Membership[];
    members: string[];
}

export interface Setting {
    name: string;
    value: string | null;
    unit: string | null;
    category: string;
    description: string;
    details: string | null;
    context: string;
    kind: string;
    source: string;
    min: string | null;
    max: string | null;
    options: string[] | null;
    bootValue: string | null;
    resetValue: string | null;
    pendingRestart: boolean;
    file: string | null;
    line: number | null;
    autoValue: string | null;
}

export interface ExtensionEntry {
    name: string;
    installedVersion: string | null;
    defaultVersion: string | null;
    schema: string | null;
    comment: string | null;
    versions: string[];
    relocatable: boolean;
    trusted: boolean;
    superuser: boolean;
    requires: string[];
    updateAvailable: boolean;
}

export interface TablespaceEntry {
    name: string;
    owner: string;
    location: string;
    size: number | null;
    options: string[];
    comment: string | null;
}

export interface EncodingEntry {
    name: string;
    server: boolean;
    databases: number;
}

export interface CollationEntry {
    name: string;
    schema: string;
    provider: string;
    encoding: string | null;
    collate: string | null;
    ctype: string | null;
    locale: string | null;
    deterministic: boolean;
}

export interface TableColumn {
    number: number;
    name: string;
    /** As PostgreSQL writes it: `character varying(40)`, `numeric(10,2)`. */
    dataType: string;
    notNull: boolean;
    default: string | null;
    identity: 'always' | 'by-default' | null;
    generated: { storage: 'stored' | 'virtual'; expression: string } | null;
    /** Only when it isn't the one the type brings. */
    collation: string | null;
    comment: string | null;
}

export interface TableIndex {
    name: string;
    definition: string;
    method: string;
    columns: string[];
    unique: boolean;
    primary: boolean;
    /** `false` after a `CREATE INDEX CONCURRENTLY` that failed halfway. */
    valid: boolean;
    predicate: string | null;
    constraint: string | null;
    clustered: boolean;
    size: number;
}

export type ConstraintKind = 'primary-key' | 'unique' | 'foreign' | 'check' | 'exclusion';

export interface TableConstraint {
    name: string;
    kind: ConstraintKind;
    definition: string;
    columns: string[];
    references: { schema: string; table: string; columns: string[] } | null;
    validated: boolean;
    enforced: boolean;
    deferrable: boolean;
    deferred: boolean;
}

export interface TableTrigger {
    name: string;
    definition: string;
    state: 'enabled' | 'disabled' | 'replica' | 'always';
}

/** `bigint` values travel as text: they reach further than a JavaScript number. */
export interface SequenceFacts {
    dataType: string;
    start: string;
    min: string;
    max: string;
    increment: string;
    cycle: boolean;
    cache: string;
    lastValue: string | null;
}

export interface RelationStructure {
    columns: TableColumn[];
    indexes: TableIndex[];
    constraints: TableConstraint[];
    triggers: TableTrigger[];
    referencedBy: { schema: string; table: string; constraint: string }[];
    sizes: { table: number; indexes: number; total: number };
    activity: {
        liveRows: number;
        deadRows: number;
        lastVacuum: string | null;
        lastAnalyze: string | null;
    } | null;
    sequence: SequenceFacts | null;
    partitionOf: string | null;
    partitionKey: string | null;
}

export interface BrowseColumn {
    name: string;
    dataType: string;
    /** The type's own name: `int4`, `jsonb`, `bytea`… */
    typeName: string;
    /** `pg_type.typcategory`: `N` numeric, `B` boolean, `D` date and time, `S` string, `A` array… */
    category: string;
    notNull: boolean;
    /** What fills the column when a row leaves it out. Not set for a generated column. */
    default: string | null;
    identity: 'always' | 'by_default' | null;
    /** PostgreSQL computes it from other columns. */
    generated: boolean;
    enumValues: string[] | null;
}

export interface ForeignKeyLink {
    columns: string[];
    schema: string;
    table: string;
    referencedColumns: string[];
}

/** A value of the column a foreign key points at, with what it stands for (its name, say). */
export interface ReferenceChoice {
    value: string;
    label: string | null;
}

export interface ReferenceChoices {
    /** `schema.table`, for the messages. */
    target: string;
    labelColumn: string | null;
    /** `items` is every value there is; otherwise a person has to search. */
    complete: boolean;
    items: ReferenceChoice[];
    hasMore: boolean;
    /** What the cell holds now, even when it isn't among `items`. */
    current: ReferenceChoice | null;
    /** The value that was asked for exactly; `null`: the table has no such value. */
    found: ReferenceChoice | null;
}

/** What the server says: the choices, or why it can't read them (the field then stays a plain one). */
export type ReferenceReply = ReferenceChoices | { error: string };

export interface BrowseTable {
    columns: BrowseColumn[];
    /** The columns that identify a row. Empty: the rows are read-only. */
    key: string[];
    foreignKeys: ForeignKeyLink[];
    estimate: number | null;
    /** Rows can be inserted: plain and partitioned tables. */
    writable: boolean;
}

/** A row read whole, to fill a form. */
export interface FetchedRow {
    values: (string | null)[];
    /** The columns whose value is too long for a form: they are cut and not to be saved. */
    tooLong: number[];
}

export interface BrowseRows {
    rows: (string | null)[][];
    /** The `[row, column]` cells whose value was cut. */
    truncated: [number, number][];
    offset: number;
    hasMore: boolean;
    total: number;
    /** `false`: `total` stopped counting, there are more. */
    totalExact: boolean;
    sql: string;
}

export type Operator = 'eq' | 'ne' | 'lt' | 'le' | 'gt' | 'ge' | 'contains' | 'begins' | 'ends' | 'null' | 'not_null';

export interface Condition {
    column: string;
    operator: Operator;
    value: string;
}

export interface SortKey {
    column: string;
    descending: boolean;
}

export interface BrowseQuery {
    filter: Condition[];
    sort: SortKey[];
    page: number;
    size: number;
}

export type RoutineKind = 'function' | 'procedure' | 'aggregate' | 'window';

export interface RoutineSummary {
    oid: number;
    schema: string;
    name: string;
    /** The identity arguments, which tell overloads apart. */
    arguments: string;
    /** `null` for a procedure. */
    returns: string | null;
    kind: RoutineKind;
    language: string;
    owner: string;
    /** The extension that installed it, which also owns its definition. */
    extension: string | null;
}

export interface Routine extends RoutineSummary {
    /** `CREATE OR REPLACE …`. An aggregate has none. */
    definition: string | null;
    signature: string;
    volatility: 'immutable' | 'stable' | 'volatile';
    strict: boolean;
    securityDefiner: boolean;
    parallel: 'safe' | 'restricted' | 'unsafe';
    returnsSet: boolean;
    settings: string[];
    comment: string | null;
}

export type TypeKind = 'enum' | 'composite' | 'domain' | 'range' | 'multirange';

export interface TypeSummary {
    oid: number;
    schema: string;
    name: string;
    kind: TypeKind;
    owner: string;
    comment: string | null;
    extension: string | null;
}

export interface TypeAttribute {
    name: string;
    dataType: string;
}

export interface TypeDetail extends TypeSummary {
    labels: string[];
    attributes: TypeAttribute[];
    domain: {
        baseType: string;
        notNull: boolean;
        default: string | null;
        constraints: { name: string; definition: string; validated: boolean }[];
    } | null;
    subtype: string | null;
    usedBy: { schema: string; relation: string; column: string }[];
}

/** A page of a list the server filters and counts. */
export interface Listing<T> {
    items: T[];
    total: number;
}

export interface ListingQuery {
    schema: string | null;
    filter: string | null;
    page: number;
    pageSize: number;
}

export interface ViewInfo {
    definition: string;
    materialized: boolean;
    /** A materialized view made `WITH NO DATA` holds nothing until it is refreshed. */
    populated: boolean;
    /** It has the unique index that `REFRESH … CONCURRENTLY` asks for. */
    concurrently: boolean;
    options: string[];
}

export type PolicyCommand = 'all' | 'select' | 'insert' | 'update' | 'delete';

export interface Policy {
    name: string;
    permissive: boolean;
    command: PolicyCommand;
    roles: string[];
    using: string | null;
    check: string | null;
}

export interface RowSecurity {
    enabled: boolean;
    forced: boolean;
    policies: Policy[];
}

export interface Partitioning {
    strategy: 'range' | 'list' | 'hash';
    key: string;
    /** How many columns or expressions the key has. */
    columns: number;
    partitions: {
        schema: string;
        name: string;
        bound: string;
        partitioned: boolean;
        estimatedRows: number | null;
        size: number;
    }[];
}

export interface TriggerFunction {
    schema: string;
    name: string;
}

export interface TableName {
    schema: string;
    name: string;
}

export interface Publication {
    name: string;
    owner: string;
    allTables: boolean;
    tables: TableName[];
    schemas: string[];
    insert: boolean;
    update: boolean;
    delete: boolean;
    truncate: boolean;
    viaRoot: boolean;
}

export interface Subscription {
    name: string;
    owner: string;
    enabled: boolean;
    publications: string[];
    slotName: string | null;
    /** Without the password. `null` when the login may not read it. */
    connection: string | null;
}

/** An option of a foreign server or mapping. `value` is `null` for a secret. */
export interface ForeignSetting {
    name: string;
    value: string | null;
}

export interface ForeignServer {
    name: string;
    wrapper: string;
    owner: string;
    comment: string | null;
    options: ForeignSetting[];
    mappings: { user: string; options: ForeignSetting[] }[];
    tables: number;
}

/** A process of the server, from `pg_stat_activity`. Durations are in seconds. */
export interface Backend {
    pid: number;
    leaderPid: number | null;
    database: string | null;
    user: string | null;
    application: string | null;
    client: string | null;
    backendType: string | null;
    state: string | null;
    waitType: string | null;
    waitEvent: string | null;
    connectedSeconds: number | null;
    transactionSeconds: number | null;
    querySeconds: number | null;
    stateSeconds: number | null;
    query: string | null;
    queryTruncated: boolean;
    /** A 0 stands for a prepared transaction. */
    blockedBy: number[];
    /** The connection the list was read with. */
    own: boolean;
}

export interface LockEntry {
    pid: number | null;
    user: string | null;
    database: string | null;
    kind: string;
    mode: string;
    granted: boolean;
    relation: string | null;
    target: string | null;
    waitingSeconds: number | null;
    blockedBy: number[];
    state: string | null;
    query: string | null;
}

export interface DatabaseStats {
    name: string;
    connections: number;
    commits: number;
    rollbacks: number;
    blocksRead: number;
    blocksHit: number;
    rowsReturned: number;
    rowsFetched: number;
    rowsInserted: number;
    rowsUpdated: number;
    rowsDeleted: number;
    conflicts: number;
    tempFiles: number;
    tempBytes: number;
    deadlocks: number;
    /** Moments are in seconds since 1970. */
    since: number | null;
}

export interface IoStats {
    backendType: string;
    object: string;
    context: string;
    reads: number | null;
    readBytes: number | null;
    readTime: number | null;
    writes: number | null;
    writeBytes: number | null;
    writeTime: number | null;
    extends: number | null;
    extendBytes: number | null;
    hits: number | null;
    evictions: number | null;
    fsyncs: number | null;
}

export interface ServerStats {
    started: number;
    uptimeSeconds: number;
    standby: boolean;
    connections: number;
    maxConnections: number;
    checkpointer: {
        timed: number;
        requested: number;
        done: number | null;
        writeTime: number;
        syncTime: number;
        buffersWritten: number;
        since: number | null;
    } | null;
    backgroundWriter: {
        buffersCleaned: number;
        stoppedAtLimit: number;
        buffersAllocated: number;
        since: number | null;
    };
    wal: {
        records: number;
        fullPageImages: number;
        bytes: number;
        buffersFull: number;
        since: number | null;
    };
}

export interface ReplicationSender {
    pid: number;
    user: string | null;
    application: string | null;
    client: string | null;
    state: string | null;
    syncState: string | null;
    sentLsn: string | null;
    replayedLsn: string | null;
    lagBytes: number | null;
    writeLagSeconds: number | null;
    flushLagSeconds: number | null;
    replayLagSeconds: number | null;
}

export interface ReplicationSlot {
    name: string;
    kind: string;
    plugin: string | null;
    database: string | null;
    temporary: boolean;
    active: boolean;
    activePid: number | null;
    walStatus: string | null;
    retainedBytes: number | null;
    safeBytes: number | null;
    restartLsn: string | null;
    confirmedLsn: string | null;
    inactiveSince: number | null;
    invalidationReason: string | null;
}

export type ActivitySnapshot =
    | { view: 'sessions'; sessions: Backend[]; background: boolean }
    | { view: 'locks'; locks: LockEntry[]; truncated: boolean }
    | { view: 'databases'; databases: DatabaseStats[] }
    | { view: 'io'; available: boolean; timing: boolean; rows: IoStats[] }
    | ({ view: 'server' } & ServerStats)
    | {
          view: 'replication';
          walLevel: string;
          standby: { receivedLsn: string | null; replayedLsn: string | null; replayDelaySeconds: number | null } | null;
          senders: ReplicationSender[];
          slots: ReplicationSlot[];
      };

export interface DiagramColumn {
    name: string;
    type: string;
    notNull: boolean;
    primaryKey: boolean;
}

export interface DiagramTable {
    schema: string;
    name: string;
    /** `tables` or `foreign-tables`. */
    kind: string;
    columns: DiagramColumn[];
}

export interface DiagramForeignKey {
    name: string;
    schema: string;
    table: string;
    columns: string[];
    targetSchema: string;
    targetTable: string;
    targetColumns: string[];
    onDelete: string;
    onUpdate: string;
}

export interface Diagram {
    schemas: string[];
    tables: DiagramTable[];
    foreignKeys: DiagramForeignKey[];
    truncated: boolean;
}

/** Where each table was left, by `schema/name`, both percent-encoded. */
export type DiagramPositions = Record<string, [number, number]>;

/** A line of the audit log. */
export interface AuditEntry {
    id: number;
    username: string;
    ip: string;
    connection: string;
    action: string;
    target: string;
    detail: string;
    succeeded: boolean;
    created_at: string;
}
