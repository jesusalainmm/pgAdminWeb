import {
    faBolt,
    faClipboardList,
    faCircleInfo,
    faCode,
    faDatabase,
    faDiagramProject,
    faFileExport,
    faFileImport,
    faGears,
    faHardDrive,
    faKey,
    faLanguage,
    faMagnifyingGlass,
    faObjectGroup,
    faPlus,
    faPuzzlePiece,
    faRightLeft,
    faShieldHalved,
    faServer,
    faShapes,
    faSliders,
    faTable,
    faTableList,
    faUserGroup,
    faWrench,
    type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import type { Nav } from '../types';

const enc = encodeURIComponent;

export const urls = {
    server: () => '/',
    serverSql: () => '/sql',
    sqlHistory: () => '/sql/history',
    sqlBookmarks: () => '/sql/bookmarks',
    sqlBookmark: (id: number) => `/sql/bookmarks/${id}`,
    /** The SQL editor of a database: the page, and where its scripts are sent. */
    sql: (database: string) => `${urls.database(database)}/sql`,
    sqlCancellations: (database: string) => `${urls.sql(database)}/cancellations`,
    sqlExports: (database: string) => `${urls.sql(database)}/exports`,
    sqlChanges: (database: string) => `${urls.sql(database)}/changes`,
    sqlExplanations: (database: string) => `${urls.sql(database)}/explanations`,
    sqlSession: (database: string, tab: string) => `${urls.sql(database)}/sessions/${enc(tab)}`,
    sqlCompletion: (database: string) => `${urls.sql(database)}/completion`,
    schemaSql: (database: string, schema: string) => `${urls.schema(database, schema)}/sql`,
    relationSql: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/sql`,
    database: (database: string) => `/databases/${enc(database)}`,
    designer: (database: string) => `${urls.database(database)}/designer`,
    designerLayout: (database: string) => `${urls.designer(database)}/layout`,
    queryBuilder: (database: string) => `${urls.database(database)}/query-builder`,
    databaseOperations: (database: string) => `${urls.database(database)}/operations`,
    databasePrivileges: (database: string) => `${urls.database(database)}/privileges`,
    databaseCopies: (database: string) => `${urls.database(database)}/copies`,
    serverExport: () => '/export',
    serverExports: () => '/exports',
    serverImport: () => '/import',
    /** What an import that was started has got to. A `DELETE` cancels it. */
    importStatus: (id: string) => `/imports/${enc(id)}`,
    databaseExport: (database: string) => `${urls.database(database)}/export`,
    databaseExports: (database: string) => `${urls.database(database)}/exports`,
    databaseImport: (database: string) => `${urls.database(database)}/import`,
    databaseImports: (database: string) => `${urls.database(database)}/imports`,
    schemaExport: (database: string, schema: string) => `${urls.schema(database, schema)}/export`,
    relationExport: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/export`,
    relationExports: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/exports`,
    relationImport: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/import`,
    relationImports: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/imports`,
    routines: (database: string) => `${urls.database(database)}/routines`,
    newRoutine: (database: string, kind: 'function' | 'procedure') => `${urls.routines(database)}/create?kind=${kind}`,
    routine: (database: string, oid: number) => `${urls.routines(database)}/${oid}`,
    routineDefinition: (database: string, oid: number) => `${urls.routine(database, oid)}/definition`,
    routineCall: (database: string, oid: number) => `${urls.routine(database, oid)}/call`,
    types: (database: string) => `${urls.database(database)}/types`,
    type: (database: string, oid: number) => `${urls.types(database)}/${oid}`,
    typeValues: (database: string, oid: number) => `${urls.type(database, oid)}/values`,
    typeAttributes: (database: string, oid: number) => `${urls.type(database, oid)}/attributes`,
    domain: (database: string, oid: number) => `${urls.type(database, oid)}/domain`,
    domainConstraints: (database: string, oid: number) => `${urls.domain(database, oid)}/constraints`,
    replication: (database: string) => `${urls.database(database)}/replication`,
    publications: (database: string) => `${urls.database(database)}/publications`,
    publication: (database: string, name: string) => `${urls.publications(database)}/${enc(name)}`,
    subscriptions: (database: string) => `${urls.database(database)}/subscriptions`,
    subscription: (database: string, name: string) => `${urls.subscriptions(database)}/${enc(name)}`,
    foreign: (database: string) => `${urls.database(database)}/foreign`,
    foreignServers: (database: string) => `${urls.database(database)}/foreign-servers`,
    foreignServer: (database: string, name: string) => `${urls.foreignServers(database)}/${enc(name)}`,
    foreignMappings: (database: string, server: string) => `${urls.foreignServer(database, server)}/mappings`,
    foreignImports: (database: string, server: string) => `${urls.foreignServer(database, server)}/imports`,
    schemaViews: (database: string, schema: string) => `${urls.schema(database, schema)}/views`,
    schemaSequences: (database: string, schema: string) => `${urls.schema(database, schema)}/sequences`,
    schemas: (database: string) => `${urls.database(database)}/schemas`,
    schema: (database: string, schema: string) => `/databases/${enc(database)}/schemas/${enc(schema)}`,
    schemaOperations: (database: string, schema: string) => `${urls.schema(database, schema)}/operations`,
    schemaPrivileges: (database: string, schema: string) => `${urls.schema(database, schema)}/privileges`,
    schemaTruncations: (database: string, schema: string) => `${urls.schema(database, schema)}/truncations`,
    schemaRelations: (database: string, schema: string) => `${urls.schema(database, schema)}/relations`,
    schemaTables: (database: string, schema: string) => `${urls.schema(database, schema)}/tables`,
    schemaDdl: (database: string, schema: string) => `${urls.schema(database, schema)}/ddl`,
    relation: (database: string, schema: string, kind: string, name: string) =>
        `${urls.schema(database, schema)}/${enc(kind)}/${enc(name)}`,
    /** What a click on a table, view or sequence opens: its rows, or for a sequence its structure. */
    relationHome: (database: string, schema: string, kind: string, name: string) =>
        kind === 'sequences'
            ? urls.relation(database, schema, kind, name)
            : `${urls.relation(database, schema, kind, name)}/rows`,
    relationRows: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/rows`,
    relationSearch: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/search`,
    relationNewRow: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relationRows(database, schema, kind, name)}/create`,
    relationOperations: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/operations`,
    relationMaintenance: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/maintenance`,
    /** The columns of a table or view, as JSON. Under it, one column to change or drop. */
    relationColumns: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/columns`,
    relationColumn: (database: string, schema: string, name: string, column: string) =>
        `${urls.relationColumns(database, schema, 'tables', name)}/${enc(column)}`,
    relationIndexes: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'tables', name)}/indexes`,
    relationIndex: (database: string, schema: string, name: string, index: string) =>
        `${urls.relationIndexes(database, schema, name)}/${enc(index)}`,
    relationConstraints: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'tables', name)}/constraints`,
    relationConstraint: (database: string, schema: string, name: string, constraint: string) =>
        `${urls.relationConstraints(database, schema, name)}/${enc(constraint)}`,
    viewDefinition: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'views', name)}/definition`,
    viewRefreshes: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'materialized-views', name)}/refreshes`,
    sequence: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'sequences', name)}/sequence`,
    relationTriggers: (database: string, schema: string, kind: string, name: string) =>
        `${urls.relation(database, schema, kind, name)}/triggers`,
    relationTrigger: (database: string, schema: string, kind: string, name: string, trigger: string) =>
        `${urls.relationTriggers(database, schema, kind, name)}/${enc(trigger)}`,
    rowSecurity: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'tables', name)}/security`,
    policies: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'tables', name)}/policies`,
    policy: (database: string, schema: string, name: string, policy: string) =>
        `${urls.policies(database, schema, name)}/${enc(policy)}`,
    partitions: (database: string, schema: string, name: string) =>
        `${urls.relation(database, schema, 'tables', name)}/partitions`,
    /** The values a foreign key column can take, from the table it points at, as JSON. */
    relationReferences: (database: string, schema: string, kind: string, name: string, column: string) =>
        `${urls.relation(database, schema, kind, name)}/references/${enc(column)}`,
    tree: {
        databases: () => '/tree/databases',
        schemas: (database: string) => `/tree/databases/${enc(database)}/schemas`,
        counts: (database: string, schema: string) => `/tree/databases/${enc(database)}/schemas/${enc(schema)}`,
        objects: (database: string, schema: string, kind: string, query: string) =>
            `/tree/databases/${enc(database)}/schemas/${enc(schema)}/${enc(kind)}${query}`,
    },
};

/** The kinds of relation that have rows to read. */
const ROWS = ['tables', 'views', 'materialized-views', 'foreign-tables'];

export type Level = 'server' | 'database' | 'schema' | 'relation';

export interface TabDef {
    id: string;
    label: string;
    icon: IconDefinition;
    /** Where the tab goes. A tab without one belongs to a later phase and shows as unavailable. */
    href?: (nav: Nav) => string;
    /** The kinds of object that have this tab. Without it, all of them. */
    kinds?: string[];
    /** Only for root users, while the audit log is on. */
    rootAudit?: boolean;
}

/** The tabs of each level, as phpMyAdmin lays them out. The ones without `href` are still to be built. */
export const TABS: Record<Level, TabDef[]> = {
    server: [
        {
            id: 'databases',
            label: 'Bases de datos',
            icon: faDatabase,
            href: () => urls.server(),
        },
        { id: 'sql', label: 'SQL', icon: faCode, href: () => urls.serverSql() },
        { id: 'activity', label: 'Actividad', icon: faBolt, href: () => '/activity' },
        { id: 'audit', label: 'Auditoría', icon: faClipboardList, href: () => '/audit', rootAudit: true },
        { id: 'roles', label: 'Roles', icon: faUserGroup, href: () => '/roles' },
        {
            id: 'settings',
            label: 'Configuración',
            icon: faSliders,
            href: () => '/settings',
        },
        {
            id: 'extensions',
            label: 'Extensiones',
            icon: faPuzzlePiece,
            href: () => '/extensions',
        },
        {
            id: 'tablespaces',
            label: 'Tablespaces',
            icon: faHardDrive,
            href: () => '/tablespaces',
        },
        {
            id: 'encodings',
            label: 'Codificaciones',
            icon: faLanguage,
            href: () => '/encodings',
        },
        { id: 'export', label: 'Exportar', icon: faFileExport, href: () => urls.serverExport() },
        { id: 'import', label: 'Importar', icon: faFileImport, href: () => urls.serverImport() },
    ],
    database: [
        {
            id: 'structure',
            label: 'Estructura',
            icon: faTableList,
            href: (nav) => urls.database(nav.database),
        },
        { id: 'sql', label: 'SQL', icon: faCode, href: (nav) => urls.sql(nav.database) },
        { id: 'search', label: 'Buscar', icon: faMagnifyingGlass },
        { id: 'export', label: 'Exportar', icon: faFileExport, href: (nav) => urls.databaseExport(nav.database) },
        { id: 'import', label: 'Importar', icon: faFileImport, href: (nav) => urls.databaseImport(nav.database) },
        {
            id: 'operations',
            label: 'Operaciones',
            icon: faWrench,
            href: (nav) => urls.databaseOperations(nav.database),
        },
        {
            id: 'privileges',
            label: 'Privilegios',
            icon: faKey,
            href: (nav) => urls.databasePrivileges(nav.database),
        },
        { id: 'routines', label: 'Rutinas', icon: faGears, href: (nav) => urls.routines(nav.database) },
        { id: 'types', label: 'Tipos', icon: faShapes, href: (nav) => urls.types(nav.database) },
        {
            id: 'replication',
            label: 'Replicación',
            icon: faRightLeft,
            href: (nav) => urls.replication(nav.database),
        },
        { id: 'foreign', label: 'Datos externos', icon: faServer, href: (nav) => urls.foreign(nav.database) },
        { id: 'designer', label: 'Diseñador', icon: faDiagramProject, href: (nav) => urls.designer(nav.database) },
        { id: 'builder', label: 'Constructor', icon: faObjectGroup, href: (nav) => urls.queryBuilder(nav.database) },
    ],
    schema: [
        {
            id: 'structure',
            label: 'Estructura',
            icon: faTableList,
            href: (nav) => urls.schema(nav.database, nav.schema ?? ''),
        },
        {
            id: 'sql',
            label: 'SQL',
            icon: faCode,
            href: (nav) => urls.schemaSql(nav.database, nav.schema ?? ''),
        },
        {
            id: 'export',
            label: 'Exportar',
            icon: faFileExport,
            href: (nav) => urls.schemaExport(nav.database, nav.schema ?? ''),
        },
        {
            id: 'privileges',
            label: 'Privilegios',
            icon: faKey,
            href: (nav) => urls.schemaPrivileges(nav.database, nav.schema ?? ''),
        },
        {
            id: 'operations',
            label: 'Operaciones',
            icon: faWrench,
            href: (nav) => urls.schemaOperations(nav.database, nav.schema ?? ''),
        },
    ],
    relation: [
        {
            id: 'browse',
            label: 'Examinar',
            icon: faTable,
            kinds: ROWS,
            href: (nav) => urls.relationRows(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'structure',
            label: 'Estructura',
            icon: faCircleInfo,
            href: (nav) => urls.relation(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'sql',
            label: 'SQL',
            icon: faCode,
            href: (nav) => urls.relationSql(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'search',
            label: 'Buscar',
            icon: faMagnifyingGlass,
            kinds: ROWS,
            href: (nav) => urls.relationSearch(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'insert',
            label: 'Insertar',
            icon: faPlus,
            kinds: ['tables'],
            href: (nav) => urls.relationNewRow(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'export',
            label: 'Exportar',
            icon: faFileExport,
            href: (nav) => urls.relationExport(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        {
            id: 'import',
            label: 'Importar',
            icon: faFileImport,
            kinds: ['tables'],
            href: (nav) => urls.relationImport(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        { id: 'privileges', label: 'Privilegios', icon: faShieldHalved },
        {
            id: 'operations',
            label: 'Operaciones',
            icon: faWrench,
            href: (nav) => urls.relationOperations(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
    ],
};

/** The pages that sit in the hierarchy: their level, and the tab each one is. */
export const PAGE_LEVELS: Record<string, { level: Level; tab: string }> = {
    Home: { level: 'server', tab: 'databases' },
    'Activity/Index': { level: 'server', tab: 'activity' },
    'Audit/Index': { level: 'server', tab: 'audit' },
    'Roles/Index': { level: 'server', tab: 'roles' },
    'Settings/Index': { level: 'server', tab: 'settings' },
    'Extensions/Index': { level: 'server', tab: 'extensions' },
    'Tablespaces/Index': { level: 'server', tab: 'tablespaces' },
    'Encodings/Index': { level: 'server', tab: 'encodings' },
    'Databases/Show': { level: 'database', tab: 'structure' },
    'Databases/Operations': { level: 'database', tab: 'operations' },
    'Databases/Privileges': { level: 'database', tab: 'privileges' },
    'Routines/Index': { level: 'database', tab: 'routines' },
    'Routines/Show': { level: 'database', tab: 'routines' },
    'Types/Index': { level: 'database', tab: 'types' },
    'Types/Show': { level: 'database', tab: 'types' },
    'Replication/Index': { level: 'database', tab: 'replication' },
    'Foreign/Index': { level: 'database', tab: 'foreign' },
    'Designer/Index': { level: 'database', tab: 'designer' },
    'QueryBuilder/Index': { level: 'database', tab: 'builder' },
    'Schemas/Show': { level: 'schema', tab: 'structure' },
    'Schemas/Operations': { level: 'schema', tab: 'operations' },
    'Schemas/Privileges': { level: 'schema', tab: 'privileges' },
    'Relations/Show': { level: 'relation', tab: 'structure' },
    'Relations/Browse': { level: 'relation', tab: 'browse' },
    'Relations/Operations': { level: 'relation', tab: 'operations' },
    'Relations/Search': { level: 'relation', tab: 'search' },
    'Relations/Insert': { level: 'relation', tab: 'insert' },
    'Relations/Edit': { level: 'relation', tab: 'browse' },
    'Export/Server': { level: 'server', tab: 'export' },
    'Export/Database': { level: 'database', tab: 'export' },
    'Export/Schema': { level: 'schema', tab: 'export' },
    'Export/Relation': { level: 'relation', tab: 'export' },
    'Import/Server': { level: 'server', tab: 'import' },
    'Import/Database': { level: 'database', tab: 'import' },
    'Import/Relation': { level: 'relation', tab: 'import' },
};

/** The level and tab of a page. The SQL editor is one page reached from three levels, told apart by where it is. */
export function pageEntry(component: string, nav: Nav | undefined): { level: Level; tab: string } | undefined {
    if (component === 'Sql/Editor') {
        return { level: nav?.object ? 'relation' : nav?.schema ? 'schema' : 'database', tab: 'sql' };
    }

    return PAGE_LEVELS[component];
}
