import { faUpload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import ImportProgress from '../../components/transfer/ImportProgress';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { sendFile } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { RISK_LABELS, type Risk } from '../../lib/sql';
import type { Nav } from '../../types';

interface Analysis {
    statements: number;
    /** The first of the statements that destroy data, and how many there are. */
    risks: { line: number; sql: string; reasons: Risk[] }[];
    risky: number;
}

type Reply = { status: 'confirm'; analysis: Analysis } | { status: 'started'; id: string };

export default function Database({ nav, max_mb }: { nav: Nav; max_mb: number }) {
    const [file, setFile] = useState<File | null>(null);
    const [single, setSingle] = useState(true);
    const [sending, setSending] = useState<number | null>(null);
    const [error, setError] = useState('');
    const [pending, setPending] = useState<Analysis | null>(null);
    const [job, setJob] = useState<string | null>(null);
    const [running, setRunning] = useState(false);
    const busy = sending !== null || running;

    const send = async (confirmed: boolean) => {
        if (!file) {
            return;
        }

        const form = new FormData();

        form.append('payload', JSON.stringify({ singleTransaction: single, confirmed }));
        form.append('file', file);
        setError('');
        setPending(null);
        setJob(null);
        setSending(0);

        try {
            const reply = await sendFile<Reply>(urls.databaseImports(nav.database), form, setSending);

            if (reply.status === 'confirm') {
                setPending(reply.analysis);
            } else {
                setJob(reply.id);
                setRunning(true);
            }
        } catch (failure) {
            setError(failure instanceof Error ? failure.message : 'No se pudo importar.');
        } finally {
            setSending(null);
        }
    };

    const submit = (event: FormEvent) => {
        event.preventDefault();

        if (file && file.size > max_mb * 1024 * 1024) {
            setError(`El archivo pasa de los ${max_mb} MB que se pueden importar.`);

            return;
        }

        void send(false);
    };

    return (
        <>
            <Head title={`Importar · ${nav.database}`} />
            <PageHeader
                title={`Importar en ${nav.database}`}
                subtitle="Ejecuta las sentencias de un archivo SQL, como los volcados de pg_dump en texto."
            />

            <div className="space-y-4">
                <Card className="max-w-3xl">
                    <form onSubmit={submit} className="space-y-4">
                        <Field label="Archivo SQL" hint={`(hasta ${max_mb} MB, en UTF-8)`} htmlFor="import-file">
                            <input
                                id="import-file"
                                type="file"
                                accept=".sql,.txt"
                                required
                                disabled={busy}
                                className={inputClass}
                                onChange={(event) => {
                                    setFile(event.target.files?.[0] ?? null);
                                    setError('');
                                }}
                            />
                        </Field>
                        <Checkbox
                            id="import-single"
                            label="Todo en una sola transacción"
                            hint="Si algo falla, no queda nada aplicado. Desactívalo si el archivo trae BEGIN y COMMIT, o sentencias como CREATE DATABASE o VACUUM."
                            checked={single}
                            disabled={busy}
                            onChange={setSingle}
                        />
                        <p className="text-sm text-gray-500 dark:text-gray-400">
                            No admite comandos de psql (\c, \i…). Un volcado comprimido (formato custom) se restaura con
                            pg_restore.
                        </p>
                        <FormError message={error} />
                        <Button type="submit" disabled={busy || !file}>
                            <FontAwesomeIcon icon={faUpload} />
                            {sending === null ? 'Importar' : `Enviando… ${Math.round(sending * 100)}%`}
                        </Button>
                    </form>
                </Card>

                {job !== null && (
                    <Card className="max-w-3xl">
                        <ImportProgress key={job} id={job} onEnd={() => setRunning(false)} />
                    </Card>
                )}
            </div>

            <ConfirmDialog
                open={pending !== null}
                title="¿Ejecutar sentencias que destruyen datos?"
                confirmLabel="Ejecutar el archivo"
                onClose={() => setPending(null)}
                onConfirm={() => void send(true)}
            >
                {pending && (
                    <>
                        <p>
                            El archivo tiene {pending.statements.toLocaleString('es')}{' '}
                            {pending.statements === 1 ? 'sentencia' : 'sentencias'}, y{' '}
                            {pending.risky === 1 ? 'una destruye' : `${pending.risky.toLocaleString('es')} destruyen`}{' '}
                            datos:
                        </p>
                        <ul className="max-h-56 space-y-2 overflow-y-auto">
                            {pending.risks.map((risk) => (
                                <li key={risk.line} className="text-xs">
                                    <span className="font-semibold">Línea {risk.line}: </span>
                                    <code className="break-all">{risk.sql}</code>
                                    {risk.reasons.map((reason) => (
                                        <span key={reason} className="block text-amber-700 dark:text-amber-300">
                                            {RISK_LABELS[reason]}
                                        </span>
                                    ))}
                                </li>
                            ))}
                        </ul>
                        {pending.risky > pending.risks.length && (
                            <p className="text-xs">Y {pending.risky - pending.risks.length} más.</p>
                        )}
                    </>
                )}
            </ConfirmDialog>
        </>
    );
}
