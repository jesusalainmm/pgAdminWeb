import { faUpload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import ImportProgress from '../../components/transfer/ImportProgress';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { sendFile } from '../../lib/api';
import { detectDelimiter, parseCsv } from '../../lib/csv';
import { urls } from '../../lib/navigation';
import { DELIMITERS } from '../../lib/transfer';
import type { BrowseColumn, Nav } from '../../types';

/** As much of the file as the preview reads. */
const SAMPLE = 64 * 1024;
const PREVIEW = 6;

const ENCODINGS = [
    { value: 'utf8', label: 'UTF-8', decoder: 'utf-8' },
    { value: 'win1252', label: 'Windows-1252 (Excel en español)', decoder: 'windows-1252' },
    { value: 'latin1', label: 'Latin-1 (ISO-8859-1)', decoder: 'iso-8859-1' },
];

interface Sample {
    file: File;
    bytes: ArrayBuffer;
}

interface Props {
    nav: Nav;
    columns: BrowseColumn[];
    max_mb: number;
}

/** Pairs each field of the file with a column: by its name when the file names them, else by position. */
function paired(fields: string[], columns: BrowseColumn[], header: boolean): (string | null)[] {
    const writable = columns.filter((column) => !column.generated);

    if (!header) {
        return fields.map((_, position) => writable[position]?.name ?? null);
    }

    const taken = new Set<string>();

    return fields.map((field) => {
        const wanted = field.trim().toLowerCase();
        const column =
            writable.find((item) => item.name === field.trim() && !taken.has(item.name)) ??
            writable.find((item) => item.name.toLowerCase() === wanted && !taken.has(item.name));

        if (column) {
            taken.add(column.name);
        }

        return column?.name ?? null;
    });
}

export default function Relation({ nav, columns, max_mb }: Props) {
    const schema = nav.schema ?? '';
    const table = nav.object ?? '';
    const [sample, setSample] = useState<Sample | null>(null);
    const [delimiter, setDelimiter] = useState(',');
    const [header, setHeader] = useState(true);
    const [encoding, setEncoding] = useState('utf8');
    const [nullText, setNullText] = useState('');
    const [truncate, setTruncate] = useState(false);
    const [confirm, setConfirm] = useState('');
    // What the person chose over the pairing; it goes back to nothing when the fields change.
    const [chosen, setChosen] = useState<(string | null)[] | null>(null);
    const [sending, setSending] = useState<number | null>(null);
    const [error, setError] = useState('');
    const [job, setJob] = useState<string | null>(null);
    const [running, setRunning] = useState(false);
    const busy = sending !== null || running;

    const decoder = ENCODINGS.find((item) => item.value === encoding)?.decoder ?? 'utf-8';
    const records = sample
        ? parseCsv(new TextDecoder(decoder).decode(sample.bytes), delimiter, PREVIEW, sample.file.size <= SAMPLE)
        : [];
    const fields = records[0] ?? [];
    const rows = header ? records.slice(1) : records.slice(0, PREVIEW - 1);
    const mapping = chosen?.length === fields.length ? chosen : paired(fields, columns, header);
    const used = mapping.filter((column) => column !== null);
    const repeated = used.length !== new Set(used).size;
    const ready = sample !== null && used.length > 0 && !repeated && (!truncate || confirm === table);

    const read = async (file: File | undefined) => {
        setError('');
        setChosen(null);

        if (!file) {
            setSample(null);

            return;
        }

        if (file.size > max_mb * 1024 * 1024) {
            setSample(null);
            setError(`El archivo pasa de los ${max_mb} MB que se pueden importar.`);

            return;
        }

        const bytes = await file.slice(0, SAMPLE).arrayBuffer();

        setDelimiter(detectDelimiter(new TextDecoder(decoder).decode(bytes)));
        setSample({ file, bytes });
    };

    const submit = async (event: FormEvent) => {
        event.preventDefault();

        if (!sample || !ready) {
            return;
        }

        const form = new FormData();
        const wanted = { columns: mapping, header, delimiter, null: nullText, encoding, truncate, confirm };

        form.append('payload', JSON.stringify(wanted));
        form.append('file', sample.file);
        setError('');
        setJob(null);
        setSending(0);

        try {
            const address = urls.relationImports(nav.database, schema, nav.kind ?? '', table);
            const reply = await sendFile<{ id: string }>(address, form, setSending);

            setJob(reply.id);
            setRunning(true);
            setConfirm('');
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : 'No se pudo importar.');
        } finally {
            setSending(null);
        }
    };

    return (
        <>
            <Head title={`Importar · ${table}`} />
            <PageHeader title={`Importar un CSV en ${table}`} subtitle={`${nav.database} · ${schema}`}>
                <Link href={urls.databaseImport(nav.database)} className="text-sm text-blue-700 dark:text-blue-400">
                    Importar un archivo SQL
                </Link>
            </PageHeader>

            <div className="space-y-4">
                <Card>
                    <form onSubmit={submit} className="space-y-4">
                        <div className="grid max-w-3xl gap-3 sm:grid-cols-2">
                            <Field
                                label="Archivo CSV"
                                hint={`(hasta ${max_mb} MB)`}
                                htmlFor="import-file"
                                className="sm:col-span-2"
                            >
                                <input
                                    id="import-file"
                                    type="file"
                                    accept=".csv,.tsv,.txt"
                                    required
                                    disabled={busy}
                                    className={inputClass}
                                    onChange={(event) => void read(event.target.files?.[0])}
                                />
                            </Field>
                            <Field label="Separador" htmlFor="import-delimiter">
                                <select
                                    id="import-delimiter"
                                    className={inputClass}
                                    value={delimiter}
                                    disabled={busy}
                                    onChange={(event) => {
                                        setDelimiter(event.target.value);
                                        setChosen(null);
                                    }}
                                >
                                    {DELIMITERS.map((item) => (
                                        <option key={item.value} value={item.value}>
                                            {item.label}
                                        </option>
                                    ))}
                                </select>
                            </Field>
                            <Field label="Codificación" htmlFor="import-encoding">
                                <select
                                    id="import-encoding"
                                    className={inputClass}
                                    value={encoding}
                                    disabled={busy}
                                    onChange={(event) => setEncoding(event.target.value)}
                                >
                                    {ENCODINGS.map((item) => (
                                        <option key={item.value} value={item.value}>
                                            {item.label}
                                        </option>
                                    ))}
                                </select>
                            </Field>
                            <Field
                                label="Texto que significa NULL"
                                hint="(sin comillas en el archivo)"
                                htmlFor="import-null"
                            >
                                <input
                                    id="import-null"
                                    className={inputClass}
                                    maxLength={20}
                                    value={nullText}
                                    disabled={busy}
                                    onChange={(event) => setNullText(event.target.value)}
                                />
                            </Field>
                        </div>
                        <Checkbox
                            id="import-header"
                            label="La primera línea nombra las columnas"
                            checked={header}
                            disabled={busy}
                            onChange={(value) => {
                                setHeader(value);
                                setChosen(null);
                            }}
                        />

                        {fields.length > 0 && (
                            <div className="overflow-x-auto rounded border border-gray-200 dark:border-gray-700">
                                <table className="min-w-full text-left text-sm">
                                    <thead className="bg-gray-50 dark:bg-gray-800">
                                        <tr>
                                            {fields.map((field, position) => (
                                                <th key={position} className="min-w-44 p-2 align-top font-normal">
                                                    <p className="mb-1 truncate text-xs font-semibold">
                                                        {header ? field : `Campo ${position + 1}`}
                                                    </p>
                                                    <select
                                                        aria-label={`Columna para el campo ${position + 1}`}
                                                        className={inputClass}
                                                        value={mapping[position] ?? ''}
                                                        disabled={busy}
                                                        onChange={(event) =>
                                                            setChosen(
                                                                mapping.map((column, index) =>
                                                                    index === position
                                                                        ? event.target.value || null
                                                                        : column,
                                                                ),
                                                            )
                                                        }
                                                    >
                                                        <option value="">No importar</option>
                                                        {columns.map((column) => (
                                                            <option
                                                                key={column.name}
                                                                value={column.name}
                                                                disabled={column.generated}
                                                            >
                                                                {column.name} ({column.dataType})
                                                            </option>
                                                        ))}
                                                    </select>
                                                </th>
                                            ))}
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {rows.map((row, position) => (
                                            <tr
                                                key={position}
                                                className="border-t border-gray-100 dark:border-gray-700"
                                            >
                                                {fields.map((_, index) => (
                                                    <td key={index} className="max-w-60 truncate px-2 py-1">
                                                        {row[index]}
                                                    </td>
                                                ))}
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}

                        {repeated && <FormError message="Hay una columna elegida en más de un campo." />}

                        <div className="max-w-3xl space-y-3">
                            <Checkbox
                                id="import-truncate"
                                label="Vaciar la tabla antes (TRUNCATE)"
                                hint="En la misma transacción: si la carga falla, la tabla queda como estaba."
                                checked={truncate}
                                disabled={busy}
                                onChange={(value) => {
                                    setTruncate(value);
                                    setConfirm('');
                                }}
                            />
                            {truncate && (
                                <Field label={`Para vaciarla, escribe ${table}`} htmlFor="import-confirm">
                                    <input
                                        id="import-confirm"
                                        className={inputClass}
                                        autoComplete="off"
                                        value={confirm}
                                        disabled={busy}
                                        onChange={(event) => setConfirm(event.target.value)}
                                    />
                                </Field>
                            )}
                            <FormError message={error} />
                            <Button type="submit" variant={truncate ? 'danger' : 'primary'} disabled={busy || !ready}>
                                <FontAwesomeIcon icon={faUpload} />
                                {sending === null ? 'Importar' : `Enviando… ${Math.round(sending * 100)}%`}
                            </Button>
                        </div>
                    </form>
                </Card>

                {job !== null && (
                    <Card className="max-w-3xl">
                        <ImportProgress key={job} id={job} onEnd={() => setRunning(false)} />
                    </Card>
                )}
            </div>
        </>
    );
}
