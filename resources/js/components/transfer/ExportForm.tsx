import { faDownload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import clsx from 'clsx';
import { useState, type FormEvent, type ReactNode } from 'react';
import {
    DEFAULT_OPTIONS,
    DELIMITERS,
    download,
    exportPayload,
    readTemplates,
    writeTemplates,
    type ExportFormat,
    type ExportOptions,
    type Templates,
} from '../../lib/transfer';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import { FormError } from '../ui/Modal';

/** The `pg_dump` the server found, or why it has none. */
export interface DumpStatus {
    version: number | null;
    error: string | null;
}

const FORMATS: Record<ExportFormat, { label: string; hint: string }> = {
    csv: { label: 'CSV', hint: 'Para hojas de cálculo y otros programas.' },
    json: { label: 'JSON', hint: 'Una lista de objetos, uno por fila.' },
    sql: { label: 'SQL (INSERT)', hint: 'Las filas como sentencias INSERT.' },
    dump: { label: 'Volcado (pg_dump)', hint: 'Estructura y datos, para restaurar.' },
};

interface Props {
    url: string;
    formats: ExportFormat[];
    /** What goes with every request, besides the choices of the form. */
    extra?: Record<string, unknown>;
    dump?: DumpStatus;
    /** To dump only one schema of a database. */
    schemas?: string[];
    note?: ReactNode;
}

export default function ExportForm({ url, formats, extra, dump, schemas, note }: Props) {
    const [options, setOptions] = useState<ExportOptions>(() => ({ ...DEFAULT_OPTIONS, format: formats[0] }));
    const [schema, setSchema] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [templates, setTemplates] = useState(readTemplates);
    const [name, setName] = useState('');
    const missing = options.format === 'dump' && dump !== undefined && dump.version === null;
    const script = !options.custom;

    const set = <K extends keyof ExportOptions>(key: K, value: ExportOptions[K]) =>
        setOptions((current) => ({ ...current, [key]: value }));

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        setBusy(true);
        setError('');

        try {
            await download(url, { ...exportPayload(options), ...(schema === '' ? {} : { schema }), ...extra });
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : 'No se pudo exportar.');
        } finally {
            setBusy(false);
        }
    };

    const apply = (chosen: string) => {
        const template = templates[chosen];

        if (template) {
            const format = template.format && formats.includes(template.format) ? template.format : options.format;

            setOptions({ ...DEFAULT_OPTIONS, ...template, format });
        }

        setName(chosen);
    };

    const keep = (next: Templates) => {
        setTemplates(next);
        writeTemplates(next);
    };

    const remove = () => {
        keep(Object.fromEntries(Object.entries(templates).filter(([saved]) => saved !== name)));
        setName('');
    };

    return (
        <form onSubmit={submit} className="space-y-4">
            {formats.length > 1 && (
                <fieldset>
                    <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">Formato</legend>
                    <div className="grid gap-2 sm:grid-cols-2">
                        {formats.map((format) => (
                            <label
                                key={format}
                                className={clsx(
                                    'flex cursor-pointer gap-2 rounded border p-3 text-sm',
                                    options.format === format
                                        ? 'border-blue-600 bg-blue-50 dark:border-blue-400 dark:bg-blue-950'
                                        : 'border-gray-300 dark:border-gray-600',
                                )}
                            >
                                <input
                                    type="radio"
                                    name="format"
                                    className="mt-0.5"
                                    checked={options.format === format}
                                    onChange={() => set('format', format)}
                                />
                                <span>
                                    <span className="font-medium">{FORMATS[format].label}</span>
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">
                                        {FORMATS[format].hint}
                                    </span>
                                </span>
                            </label>
                        ))}
                    </div>
                </fieldset>
            )}

            {options.format === 'csv' && (
                <div className="space-y-3">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <Field label="Separador" htmlFor="export-delimiter">
                            <select
                                id="export-delimiter"
                                className={inputClass}
                                value={options.delimiter}
                                onChange={(event) => set('delimiter', event.target.value)}
                            >
                                {DELIMITERS.map((delimiter) => (
                                    <option key={delimiter.value} value={delimiter.value}>
                                        {delimiter.label}
                                    </option>
                                ))}
                            </select>
                        </Field>
                        <Field label="Texto para NULL" hint="(vacío por defecto)" htmlFor="export-null">
                            <input
                                id="export-null"
                                className={inputClass}
                                maxLength={20}
                                value={options.null}
                                onChange={(event) => set('null', event.target.value)}
                            />
                        </Field>
                    </div>
                    <Checkbox
                        id="export-header"
                        label="La primera línea nombra las columnas"
                        checked={options.header}
                        onChange={(value) => set('header', value)}
                    />
                    <Checkbox
                        id="export-bom"
                        label="Marca de orden de bytes (BOM)"
                        hint="Actívala si vas a abrirlo con Excel, para que los acentos se lean bien."
                        checked={options.bom}
                        onChange={(value) => set('bom', value)}
                    />
                </div>
            )}

            {options.format === 'json' && (
                <Checkbox
                    id="export-lines"
                    label="Un objeto por línea (JSON Lines)"
                    checked={options.lines}
                    onChange={(value) => set('lines', value)}
                />
            )}

            {options.format === 'sql' && (
                <Checkbox
                    id="export-conflicts"
                    label="Saltar las filas que ya existan (ON CONFLICT DO NOTHING)"
                    checked={options.skipConflicts}
                    onChange={(value) => set('skipConflicts', value)}
                />
            )}

            {options.format === 'dump' && (
                <div className="space-y-3">
                    {missing && <FormError message={dump.error ?? 'pg_dump no está disponible.'} />}
                    <div className="grid gap-3 sm:grid-cols-2">
                        <Field label="Contenido" htmlFor="export-contents">
                            <select
                                id="export-contents"
                                className={inputClass}
                                value={options.contents}
                                onChange={(event) => set('contents', event.target.value as ExportOptions['contents'])}
                            >
                                <option value="all">Estructura y datos</option>
                                <option value="schema">Solo la estructura</option>
                                <option value="data">Solo los datos</option>
                            </select>
                        </Field>
                        <Field label="Archivo" htmlFor="export-custom">
                            <select
                                id="export-custom"
                                className={inputClass}
                                value={options.custom ? 'custom' : 'sql'}
                                onChange={(event) => set('custom', event.target.value === 'custom')}
                            >
                                <option value="sql">SQL (se puede importar aquí)</option>
                                <option value="custom">Comprimido (para pg_restore)</option>
                            </select>
                        </Field>
                        {schemas && (
                            <Field label="Esquema" htmlFor="export-schema">
                                <select
                                    id="export-schema"
                                    className={inputClass}
                                    value={schema}
                                    onChange={(event) => setSchema(event.target.value)}
                                >
                                    <option value="">Todos</option>
                                    {schemas.map((item) => (
                                        <option key={item} value={item}>
                                            {item}
                                        </option>
                                    ))}
                                </select>
                            </Field>
                        )}
                    </div>
                    <Checkbox
                        id="export-clean"
                        label="Borrar cada objeto antes de crearlo (DROP … IF EXISTS)"
                        disabled={!script || options.contents === 'data'}
                        checked={options.clean && script && options.contents !== 'data'}
                        onChange={(value) => set('clean', value)}
                    />
                    <Checkbox
                        id="export-owners"
                        label="Incluir los propietarios"
                        checked={options.owners}
                        onChange={(value) => set('owners', value)}
                    />
                    <Checkbox
                        id="export-privileges"
                        label="Incluir los privilegios (GRANT y REVOKE)"
                        checked={options.privileges}
                        onChange={(value) => set('privileges', value)}
                    />
                    <Checkbox
                        id="export-inserts"
                        label="Datos como INSERT en lugar de COPY"
                        hint="Más lento y más grande; útil para llevarlos a otros programas."
                        checked={options.inserts}
                        onChange={(value) => set('inserts', value)}
                    />
                </div>
            )}

            {note}

            <FormError message={error} />

            <div className="flex flex-wrap items-start justify-between gap-3">
                <Button type="submit" disabled={busy || missing}>
                    <FontAwesomeIcon icon={faDownload} />
                    {busy ? 'Preparando…' : 'Exportar'}
                </Button>

                <details className="min-w-0 text-sm">
                    <summary className="cursor-pointer py-2 text-gray-600 dark:text-gray-300">Plantillas</summary>
                    <div className="mt-2 flex flex-wrap items-center gap-2">
                        {Object.keys(templates).length > 0 && (
                            <select
                                aria-label="Usar una plantilla"
                                className={clsx(inputClass, 'w-auto')}
                                value={Object.hasOwn(templates, name) ? name : ''}
                                onChange={(event) => apply(event.target.value)}
                            >
                                <option value="" disabled>
                                    Usar una plantilla…
                                </option>
                                {Object.keys(templates).map((item) => (
                                    <option key={item} value={item}>
                                        {item}
                                    </option>
                                ))}
                            </select>
                        )}
                        <input
                            aria-label="Nombre de la plantilla"
                            placeholder="Nombre de la plantilla"
                            className={clsx(inputClass, 'max-w-48')}
                            maxLength={60}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                        />
                        <Button
                            variant="secondary"
                            disabled={name.trim() === ''}
                            onClick={() => keep({ ...templates, [name]: options })}
                        >
                            Guardar
                        </Button>
                        {Object.hasOwn(templates, name) && (
                            <Button variant="secondary" onClick={remove}>
                                Quitar
                            </Button>
                        )}
                    </div>
                </details>
            </div>
        </form>
    );
}
