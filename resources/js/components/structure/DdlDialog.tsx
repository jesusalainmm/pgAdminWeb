import { faCopy, faDownload } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useEffect, useState } from 'react';
import { ApiError, getJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { Button } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

interface Script {
    sql: string;
    count: number;
    /** The schema has more objects than the script covers. */
    truncated: boolean;
}

interface Props {
    database: string;
    schema: string;
    /** The objects to write; without it, the whole schema. */
    names?: string[];
    onClose: () => void;
}

/** The statements that recreate some objects of a schema, to read, copy or save. */
export default function DdlDialog({ database, schema, names, onClose }: Props) {
    const [script, setScript] = useState<Script | null>(null);
    const [error, setError] = useState<string>();
    const [copied, setCopied] = useState(false);

    const query = names ? `?names=${encodeURIComponent(JSON.stringify(names))}` : '';

    useEffect(() => {
        const controller = new AbortController();

        getJson<Script>(`${urls.schemaDdl(database, schema)}${query}`, controller.signal)
            .then(setScript)
            .catch((failure: unknown) => {
                if (!controller.signal.aborted) {
                    setError(failure instanceof ApiError ? failure.message : 'No se pudo generar el script.');
                }
            });

        return () => controller.abort();
    }, [database, schema, query]);

    const copy = async () => {
        if (script) {
            await navigator.clipboard.writeText(script.sql);
            setCopied(true);
            window.setTimeout(() => setCopied(false), 2000);
        }
    };

    const download = () => {
        if (!script) {
            return;
        }

        const link = document.createElement('a');

        link.href = URL.createObjectURL(new Blob([script.sql], { type: 'text/plain;charset=utf-8' }));
        link.download = `${schema}.sql`;
        link.click();
        URL.revokeObjectURL(link.href);
    };

    return (
        <Modal open onClose={onClose} title={`CREATE de ${names?.length === 1 ? names[0] : schema}`} size="lg">
            <ModalBody>
                <FormError message={error} />
                {!script && !error && <p className="text-sm text-gray-500">Generando el script…</p>}
                {script && script.truncated && (
                    <p className="rounded bg-amber-50 p-2 text-xs text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                        El esquema tiene más objetos de los que caben en un script. Se muestran los primeros{' '}
                        {script.count}; elige los que quieras en la lista para escribir los demás.
                    </p>
                )}
                {script && (
                    <pre
                        tabIndex={0}
                        aria-label="Script SQL"
                        className="max-h-[60dvh] overflow-auto rounded border border-gray-200 bg-gray-50 p-3 font-mono text-xs leading-relaxed whitespace-pre dark:border-gray-700 dark:bg-gray-900"
                    >
                        {script.sql || '-- Nada que mostrar.'}
                    </pre>
                )}
            </ModalBody>
            <ModalFooter>
                <Button variant="secondary" onClick={copy} disabled={!script}>
                    <FontAwesomeIcon icon={faCopy} />
                    {copied ? 'Copiado' : 'Copiar'}
                </Button>
                <Button variant="secondary" onClick={download} disabled={!script}>
                    <FontAwesomeIcon icon={faDownload} />
                    Descargar .sql
                </Button>
                <Button onClick={onClose}>Cerrar</Button>
            </ModalFooter>
        </Modal>
    );
}
