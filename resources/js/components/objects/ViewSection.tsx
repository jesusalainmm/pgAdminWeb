import { faArrowsRotate } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { ViewInfo } from '../../types';
import CodeBox from '../sql/CodeBox';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button, Checkbox } from '../ui/form';
import { FormError } from '../ui/Modal';
import { Card } from '../ui/PageHeader';

/** The query of a view, which can be replaced. */
function ViewQuery({
    database,
    schema,
    name,
    view,
}: {
    database: string;
    schema: string;
    name: string;
    view: ViewInfo;
}) {
    const { send, errors, processing } = useVisit();
    const [query, setQuery] = useState(view.definition);
    const save = () => send('put', urls.viewDefinition(database, schema, name), { query });

    return (
        <div className="space-y-3">
            <p className="text-sm text-gray-500 dark:text-gray-400">
                PostgreSQL solo admite cambios que conserven las columnas actuales y añadan las nuevas al final.
                {view.options.length > 0 && ` Se mantienen sus opciones: ${view.options.join(', ')}.`}
            </p>
            <FormError message={errors.query} />
            <CodeBox value={view.definition} onChange={setQuery} onSubmit={save} hint="SELECT …" className="h-64" />
            <Button onClick={save} disabled={processing || query.trim() === ''}>
                {processing ? 'Guardando…' : 'Guardar consulta'}
            </Button>
        </div>
    );
}

/** A materialized view: its rows are what the query returned the last time it ran. */
function Refresh({ database, schema, name, view }: { database: string; schema: string; name: string; view: ViewInfo }) {
    const { send, errors, processing, clear } = useVisit();
    const [concurrently, setConcurrently] = useState(false);
    const [emptying, setEmptying] = useState(false);
    const url = urls.viewRefreshes(database, schema, name);
    // Keeping it readable needs rows to compare with and the unique index to match them.
    const canConcurrently = view.concurrently && view.populated;

    return (
        <Card className="space-y-3">
            <p className="text-sm">
                {view.populated ? 'Tiene datos.' : 'Está vacía: consultarla da error hasta que se actualice.'}
            </p>
            <FormError message={errors.form} />
            <Checkbox
                id="refresh-concurrently"
                label="Sin bloquear las consultas (CONCURRENTLY)"
                hint={canConcurrently ? undefined : 'Necesita datos y un índice único sin condición.'}
                checked={concurrently && canConcurrently}
                disabled={!canConcurrently}
                onChange={setConcurrently}
            />
            <div className="flex flex-wrap gap-2">
                <Button
                    disabled={processing}
                    onClick={() =>
                        send('post', url, { with_data: true, concurrently: concurrently && canConcurrently })
                    }
                >
                    <FontAwesomeIcon icon={faArrowsRotate} />
                    {processing ? 'Trabajando…' : 'Actualizar datos'}
                </Button>
                {view.populated && (
                    <Button variant="secondary" disabled={processing} onClick={() => setEmptying(true)}>
                        Vaciar
                    </Button>
                )}
            </div>
            <ConfirmDialog
                open={emptying}
                title="Vaciar vista materializada"
                confirmLabel="Vaciar"
                busy={processing}
                error={errors.form}
                onClose={() => {
                    setEmptying(false);
                    clear();
                }}
                onConfirm={() => send('post', url, { with_data: false }, () => setEmptying(false))}
            >
                <p>
                    Se descartarán las filas guardadas de <strong className="break-all">{name}</strong> (WITH NO DATA).
                </p>
            </ConfirmDialog>
        </Card>
    );
}

export default function ViewSection(props: { database: string; schema: string; name: string; view: ViewInfo }) {
    const { view } = props;

    return (
        <section className="mt-6">
            <h2 className="mb-2 text-base font-semibold">{view.materialized ? 'Datos y consulta' : 'Consulta'}</h2>
            {view.materialized ? (
                <div className="space-y-3">
                    <Refresh {...props} />
                    <Card className="overflow-x-auto">
                        <pre className="font-mono text-xs whitespace-pre-wrap">{view.definition}</pre>
                    </Card>
                </div>
            ) : (
                // Another definition from the server is another text to start from.
                <ViewQuery key={view.definition} {...props} />
            )}
        </section>
    );
}
