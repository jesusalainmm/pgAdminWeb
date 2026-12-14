import { Head, router } from '@inertiajs/react';
import { lazy, Suspense, useState } from 'react';
import { EMPTY, toSelection, type Choice } from '../../components/builder/model';
import Results from '../../components/builder/Results';
import Tables from '../../components/builder/Tables';
import { Button, inputClass } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { sendJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import type { Diagram } from '../../types';

// The editor is large: it arrives with the first script.
const SqlWorkspace = lazy(() => import('../../components/sql/SqlWorkspace'));

interface Props {
    nav: { database: string };
    schema: string | null;
    diagram: Diagram;
}

function Builder({ nav: { database }, schema, diagram }: Props) {
    const [choice, setChoice] = useState<Choice>(EMPTY);
    const [script, setScript] = useState<{ sql: string } | null>(null);
    const [failure, setFailure] = useState('');
    const [writing, setWriting] = useState(false);

    const write = () => {
        setWriting(true);
        sendJson<{ sql: string }>('POST', `${urls.queryBuilder(database)}/queries`, {
            payload: JSON.stringify({ schema, selection: toSelection(choice) }),
        })
            .then((written) => {
                setFailure('');
                setScript(written);
            })
            .catch((error: Error) => setFailure(error.message))
            .finally(() => setWriting(false));
    };

    return (
        <>
            <div className="grid items-start gap-4 lg:grid-cols-2">
                <Tables diagram={diagram} choice={choice} onChange={setChoice} />
                <Results choice={choice} onChange={setChoice} />
            </div>

            <div className="my-4 flex flex-wrap items-center gap-3">
                <Button disabled={choice.outputs.length === 0 || writing} onClick={write}>
                    {writing ? 'Generando…' : 'Generar SQL'}
                </Button>
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    No se ejecuta nada hasta que pulses «Ejecutar» en el editor.
                </span>
            </div>
            <FormError message={failure} />

            {script && (
                <Suspense fallback={<p className="text-sm text-gray-500">Cargando el editor…</p>}>
                    <SqlWorkspace
                        database={database}
                        initial={script.sql}
                        place={`builder:${database}`}
                        script={script}
                    />
                </Suspense>
            )}
        </>
    );
}

export default function QueryBuilderIndex(props: Props) {
    const { nav, schema, diagram } = props;

    return (
        <>
            <Head title={`Constructor de consultas de ${nav.database}`} />
            <PageHeader
                title="Constructor de consultas"
                subtitle="Elige tablas relacionadas, columnas y filtros; revisa el SQL antes de ejecutarlo."
            >
                <div className="w-56">
                    <select
                        aria-label="Esquema"
                        className={inputClass}
                        value={schema ?? ''}
                        onChange={(event) =>
                            router.get(
                                urls.queryBuilder(nav.database),
                                event.target.value ? { schema: event.target.value } : {},
                            )
                        }
                    >
                        <option value="">Todos los esquemas</option>
                        {diagram.schemas.map((name) => (
                            <option key={name}>{name}</option>
                        ))}
                    </select>
                </div>
            </PageHeader>

            {diagram.truncated && (
                <p className="mb-3 rounded bg-amber-50 p-3 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                    Hay demasiadas tablas para ofrecerlas todas: elige un esquema.
                </p>
            )}

            {diagram.tables.length === 0 ? (
                <Card>No hay tablas que consultar aquí.</Card>
            ) : (
                // Another database or schema starts over.
                <Builder key={`${nav.database}/${schema ?? ''}`} {...props} />
            )}
        </>
    );
}
