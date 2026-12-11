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
}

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
