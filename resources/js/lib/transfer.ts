import { sendJson } from './api';

export type ExportFormat = 'csv' | 'json' | 'sql' | 'dump';

/** Every choice the export form can make. A template is a saved copy of these. */
export interface ExportOptions {
    format: ExportFormat;
    delimiter: string;
    header: boolean;
    /** What a `NULL` is written as. */
    null: string;
    bom: boolean;
    lines: boolean;
    skipConflicts: boolean;
    custom: boolean;
    contents: 'all' | 'schema' | 'data';
    clean: boolean;
    owners: boolean;
    privileges: boolean;
    inserts: boolean;
}

export const DEFAULT_OPTIONS: ExportOptions = {
    format: 'csv',
    delimiter: ',',
    header: true,
    null: '',
    bom: false,
    lines: false,
    skipConflicts: false,
    custom: false,
    contents: 'all',
    clean: false,
    owners: true,
    privileges: true,
    inserts: false,
};

/** Only what the chosen format uses, as the server expects it. */
export function exportPayload(options: ExportOptions): Record<string, unknown> {
    switch (options.format) {
        case 'csv': {
            const { delimiter, header, bom } = options;

            return { format: 'csv', delimiter, header, null: options.null, bom };
        }
        case 'json':
            return { format: 'json', lines: options.lines };
        case 'sql':
            return { format: 'sql', skipConflicts: options.skipConflicts };
        case 'dump': {
            const { custom, contents, clean, owners, privileges, inserts } = options;

            return { format: 'dump', custom, contents, clean, owners, privileges, inserts };
        }
    }
}

export const DELIMITERS = [
    { value: ',', label: 'Coma (,)' },
    { value: ';', label: 'Punto y coma (;)' },
    { value: '\t', label: 'Tabulador' },
    { value: '|', label: 'Barra vertical (|)' },
];

/** Asks the server to prepare a file and has the browser save it. A refusal is thrown with its reason. */
export async function download(url: string, payload: Record<string, unknown>): Promise<void> {
    const file = await sendJson<{ url: string; name: string }>('POST', url, { payload: JSON.stringify(payload) });
    const link = document.createElement('a');

    link.href = file.url;
    link.download = file.name;
    document.body.append(link);
    link.click();
    link.remove();
}

const TEMPLATES = 'export:templates';

export type Templates = Record<string, Partial<ExportOptions>>;

export function readTemplates(): Templates {
    try {
        const saved: unknown = JSON.parse(localStorage.getItem(TEMPLATES) ?? '{}');

        return saved !== null && typeof saved === 'object' ? (saved as Templates) : {};
    } catch {
        return {};
    }
}

export function writeTemplates(templates: Templates): void {
    try {
        localStorage.setItem(TEMPLATES, JSON.stringify(templates));
    } catch {
        // Private mode or a full store: the templates last as long as the page.
    }
}
