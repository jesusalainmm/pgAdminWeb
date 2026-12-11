import {
    faBolt,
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
    faPuzzlePiece,
    faRotate,
    faShieldHalved,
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
    database: (database: string) => `/databases/${enc(database)}`,
    databaseOperations: (database: string) => `${urls.database(database)}/operations`,
    databasePrivileges: (database: string) => `${urls.database(database)}/privileges`,
    databaseCopies: (database: string) => `${urls.database(database)}/copies`,
    schemas: (database: string) => `${urls.database(database)}/schemas`,
    schema: (database: string, schema: string) => `/databases/${enc(database)}/schemas/${enc(schema)}`,
    schemaOperations: (database: string, schema: string) => `${urls.schema(database, schema)}/operations`,
    schemaPrivileges: (database: string, schema: string) => `${urls.schema(database, schema)}/privileges`,
    schemaTruncations: (database: string, schema: string) => `${urls.schema(database, schema)}/truncations`,
    schemaRelations: (database: string, schema: string) => `${urls.schema(database, schema)}/relations`,
    schemaDdl: (database: string, schema: string) => `${urls.schema(database, schema)}/ddl`,
    relation: (database: string, schema: string, kind: string, name: string) =>
        `${urls.schema(database, schema)}/${enc(kind)}/${enc(name)}`,
    tree: {
        databases: () => '/tree/databases',
        schemas: (database: string) => `/tree/databases/${enc(database)}/schemas`,
        counts: (database: string, schema: string) => `/tree/databases/${enc(database)}/schemas/${enc(schema)}`,
        objects: (database: string, schema: string, kind: string, query: string) =>
            `/tree/databases/${enc(database)}/schemas/${enc(schema)}/${enc(kind)}${query}`,
    },
};

export type Level = 'server' | 'database' | 'schema' | 'relation';

export interface TabDef {
    id: string;
    label: string;
    icon: IconDefinition;
    /** Where the tab goes. A tab without one belongs to a later phase and shows as unavailable. */
    href?: (nav: Nav) => string;
}

/** The tabs of each level, as phpMyAdmin lays them out. The ones without `href` are still to be built. */
export const TABS: Record<Level, TabDef[]> = {
    server: [
        { id: 'databases', label: 'Bases de datos', icon: faDatabase, href: () => urls.server() },
        { id: 'sql', label: 'SQL', icon: faCode },
        { id: 'activity', label: 'Actividad', icon: faBolt },
        { id: 'roles', label: 'Roles', icon: faUserGroup, href: () => '/roles' },
        { id: 'settings', label: 'Configuración', icon: faSliders, href: () => '/settings' },
        { id: 'extensions', label: 'Extensiones', icon: faPuzzlePiece, href: () => '/extensions' },
        { id: 'tablespaces', label: 'Tablespaces', icon: faHardDrive, href: () => '/tablespaces' },
        { id: 'encodings', label: 'Codificaciones', icon: faLanguage, href: () => '/encodings' },
        { id: 'export', label: 'Exportar', icon: faFileExport },
        { id: 'import', label: 'Importar', icon: faFileImport },
    ],
    database: [
        { id: 'structure', label: 'Estructura', icon: faTableList, href: (nav) => urls.database(nav.database) },
        { id: 'sql', label: 'SQL', icon: faCode },
        { id: 'search', label: 'Buscar', icon: faMagnifyingGlass },
        { id: 'export', label: 'Exportar', icon: faFileExport },
        { id: 'import', label: 'Importar', icon: faFileImport },
        {
            id: 'operations',
            label: 'Operaciones',
            icon: faWrench,
            href: (nav) => urls.databaseOperations(nav.database),
        },
        { id: 'privileges', label: 'Privilegios', icon: faKey, href: (nav) => urls.databasePrivileges(nav.database) },
        { id: 'routines', label: 'Rutinas', icon: faGears },
        { id: 'designer', label: 'Diseñador', icon: faDiagramProject },
    ],
    schema: [
        {
            id: 'structure',
            label: 'Estructura',
            icon: faTableList,
            href: (nav) => urls.schema(nav.database, nav.schema ?? ''),
        },
        { id: 'sql', label: 'SQL', icon: faCode },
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
        { id: 'browse', label: 'Examinar', icon: faTable },
        {
            id: 'structure',
            label: 'Estructura',
            icon: faCircleInfo,
            href: (nav) => urls.relation(nav.database, nav.schema ?? '', nav.kind ?? '', nav.object ?? ''),
        },
        { id: 'sql', label: 'SQL', icon: faCode },
        { id: 'search', label: 'Buscar', icon: faMagnifyingGlass },
        { id: 'insert', label: 'Insertar', icon: faRotate },
        { id: 'export', label: 'Exportar', icon: faFileExport },
        { id: 'import', label: 'Importar', icon: faFileImport },
        { id: 'privileges', label: 'Privilegios', icon: faShieldHalved },
        { id: 'operations', label: 'Operaciones', icon: faWrench },
    ],
};

/** The pages that sit in the hierarchy: their level, and the tab each one is. */
export const PAGE_LEVELS: Record<string, { level: Level; tab: string }> = {
    Home: { level: 'server', tab: 'databases' },
    'Roles/Index': { level: 'server', tab: 'roles' },
    'Settings/Index': { level: 'server', tab: 'settings' },
    'Extensions/Index': { level: 'server', tab: 'extensions' },
    'Tablespaces/Index': { level: 'server', tab: 'tablespaces' },
    'Encodings/Index': { level: 'server', tab: 'encodings' },
    'Databases/Show': { level: 'database', tab: 'structure' },
    'Databases/Operations': { level: 'database', tab: 'operations' },
    'Databases/Privileges': { level: 'database', tab: 'privileges' },
    'Schemas/Show': { level: 'schema', tab: 'structure' },
    'Schemas/Operations': { level: 'schema', tab: 'operations' },
    'Schemas/Privileges': { level: 'schema', tab: 'privileges' },
    'Relations/Show': { level: 'relation', tab: 'structure' },
};
