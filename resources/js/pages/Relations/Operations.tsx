import { Head } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';
import PropertiesForm from '../../components/structure/PropertiesForm';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { KIND_SINGULAR, type Kind, type Nav, type RelationInfo } from '../../types';

interface Props {
    nav: Nav;
    relation: RelationInfo;
    owners: string[];
    schemas: string[];
    indexes: string[];
}

const THIS: Partial<Record<Kind, string>> = {
    tables: 'esta tabla',
    views: 'esta vista',
    'materialized-views': 'esta vista materializada',
    'foreign-tables': 'esta tabla foránea',
    sequences: 'esta secuencia',
};

/** Every kind of relation is feminine in Spanish. */
const THE: Partial<Record<Kind, string>> = {
    tables: 'la tabla',
    views: 'la vista',
    'materialized-views': 'la vista materializada',
    'foreign-tables': 'la tabla foránea',
    sequences: 'la secuencia',
};

function Panel({ title, children, danger }: { title: string; children: ReactNode; danger?: boolean }) {
    return (
        <Card className={`max-w-2xl ${danger ? 'border-red-200 dark:border-red-900' : ''}`}>
            <h2 className={`mb-3 text-base font-semibold ${danger ? 'text-red-700 dark:text-red-400' : ''}`.trimEnd()}>
                {title}
            </h2>
            {children}
        </Card>
    );
}

export default function Operations({ nav, relation, owners, schemas, indexes }: Props) {
    const database = nav.database;
    const schema = nav.schema ?? '';
    const kind = nav.kind ?? '';
    const name = nav.object ?? '';
    const singular = KIND_SINGULAR[relation.kind];
    const isTable = relation.kind === 'tables';
    const hasStorage = isTable || relation.kind === 'materialized-views';

    const [full, setFull] = useState(false);
    const [freeze, setFreeze] = useState(false);
    const [analyze, setAnalyze] = useState(false);
    const [concurrently, setConcurrently] = useState(false);
    const [index, setIndex] = useState(indexes[0] ?? '');
    const [truncating, setTruncating] = useState(false);
    const [dropping, setDropping] = useState(false);
    const [restartIdentity, setRestartIdentity] = useState(false);
    const [cascade, setCascade] = useState(false);
    const [running, setRunning] = useState<string | null>(null);
    const maintenance = useVisit();
    const truncate = useVisit();
    const drop = useVisit();

    const run = (task: string, options: Record<string, unknown> = {}) => {
        setRunning(task);
        maintenance.send('post', urls.relationMaintenance(database, schema, kind, name), { task, ...options }, () =>
            setRunning(null),
        );
    };
    const busy = maintenance.processing;

    const closeTruncate = () => {
        setTruncating(false);
        setRestartIdentity(false);
        setCascade(false);
        truncate.clear();
    };
    const closeDrop = () => {
        setDropping(false);
        setCascade(false);
        drop.clear();
    };

    return (
        <>
            <Head title={`Operaciones · ${name}`} />
            <PageHeader
                title={`Operaciones de ${singular.toLowerCase()} ${name}`}
                subtitle={`${schema}, en ${database}`}
            />

            <div className="space-y-4">
                <PropertiesForm
                    noun={THIS[relation.kind] ?? 'este objeto'}
                    url={urls.relation(database, schema, kind, name)}
                    initial={{
                        name,
                        owner: relation.owner,
                        comment: relation.comment,
                        schema,
                    }}
                    owners={owners}
                    schemas={schemas}
                />

                {(hasStorage || relation.kind === 'foreign-tables') && (
                    <Panel title="Mantenimiento">
                        <FormError message={maintenance.errors.form ?? maintenance.errors.index} />

                        <div className="space-y-5">
                            {hasStorage && (
                                <div className="space-y-2">
                                    <h3 className="text-sm font-medium">VACUUM</h3>
                                    <p className="text-xs text-gray-500 dark:text-gray-400">
                                        Recupera el espacio de las filas borradas o modificadas.
                                    </p>
                                    <div className="grid gap-2 sm:grid-cols-3">
                                        <Checkbox
                                            id="vacuum-full"
                                            checked={full}
                                            onChange={setFull}
                                            label="FULL"
                                            hint="Reescribe la tabla y la bloquea mientras dura."
                                        />
                                        <Checkbox
                                            id="vacuum-freeze"
                                            checked={freeze}
                                            onChange={setFreeze}
                                            label="FREEZE"
                                            hint="Congela las filas viejas."
                                        />
                                        <Checkbox
                                            id="vacuum-analyze"
                                            checked={analyze}
                                            onChange={setAnalyze}
                                            label="ANALYZE"
                                            hint="Actualiza también las estadísticas."
                                        />
                                    </div>
                                    <Button
                                        variant="secondary"
                                        disabled={busy}
                                        onClick={() => run('vacuum', { full, freeze, analyze })}
                                    >
                                        {busy && running === 'vacuum' ? 'Ejecutando…' : 'Ejecutar VACUUM'}
                                    </Button>
                                </div>
                            )}

                            <div className="space-y-2">
                                <h3 className="text-sm font-medium">ANALYZE</h3>
                                <p className="text-xs text-gray-500 dark:text-gray-400">
                                    Recalcula las estadísticas que usa el planificador de consultas.
                                </p>
                                <Button variant="secondary" disabled={busy} onClick={() => run('analyze')}>
                                    {busy && running === 'analyze' ? 'Ejecutando…' : 'Ejecutar ANALYZE'}
                                </Button>
                            </div>

                            {hasStorage && (
                                <div className="space-y-2">
                                    <h3 className="text-sm font-medium">REINDEX</h3>
                                    <p className="text-xs text-gray-500 dark:text-gray-400">
                                        Reconstruye todos los índices.
                                    </p>
                                    <Checkbox
                                        id="reindex-concurrently"
                                        checked={concurrently}
                                        onChange={setConcurrently}
                                        label="CONCURRENTLY"
                                        hint="No bloquea las escrituras, pero tarda más."
                                    />
                                    <Button
                                        variant="secondary"
                                        disabled={busy}
                                        onClick={() => run('reindex', { concurrently })}
                                    >
                                        {busy && running === 'reindex' ? 'Ejecutando…' : 'Ejecutar REINDEX'}
                                    </Button>
                                </div>
                            )}

                            {hasStorage && (
                                <div className="space-y-2">
                                    <h3 className="text-sm font-medium">CLUSTER</h3>
                                    <p className="text-xs text-gray-500 dark:text-gray-400">
                                        Reescribe la tabla en el orden de un índice, una sola vez, y la bloquea mientras
                                        dura. No sirve con índices parciales.
                                    </p>
                                    {indexes.length === 0 ? (
                                        <p className="text-sm text-gray-500">No tiene índices.</p>
                                    ) : (
                                        <>
                                            <Field label="Índice" htmlFor="cluster-index">
                                                <select
                                                    id="cluster-index"
                                                    className={inputClass}
                                                    value={index}
                                                    onChange={(event) => setIndex(event.target.value)}
                                                >
                                                    {indexes.map((candidate) => (
                                                        <option key={candidate}>{candidate}</option>
                                                    ))}
                                                </select>
                                            </Field>
                                            <Button
                                                variant="secondary"
                                                disabled={busy || index === ''}
                                                onClick={() => run('cluster', { index })}
                                            >
                                                {busy && running === 'cluster' ? 'Ejecutando…' : 'Ejecutar CLUSTER'}
                                            </Button>
                                        </>
                                    )}
                                </div>
                            )}
                        </div>
                    </Panel>
                )}

                {isTable && (
                    <Panel title="Vaciar la tabla" danger>
                        <p className="mb-4 text-sm text-gray-500 dark:text-gray-400">
                            Borra todas las filas de golpe (TRUNCATE). No se puede deshacer.
                        </p>
                        <Button variant="danger" onClick={() => setTruncating(true)}>
                            Vaciar la tabla
                        </Button>
                    </Panel>
                )}

                <Panel title={`Eliminar ${THE[relation.kind]}`} danger>
                    <p className="mb-4 text-sm text-gray-500 dark:text-gray-400">
                        Borra {THE[relation.kind]} y, si lo eliges, lo que dependa de ella. No se puede deshacer.
                    </p>
                    <Button variant="danger" onClick={() => setDropping(true)}>
                        Eliminar
                    </Button>
                </Panel>
            </div>

            <ConfirmDialog
                open={truncating}
                title="Vaciar tabla"
                confirmLabel="Vaciar para siempre"
                requireText={name}
                error={truncate.errors.confirm}
                busy={truncate.processing}
                onClose={closeTruncate}
                onConfirm={() =>
                    truncate.send(
                        'post',
                        urls.schemaTruncations(database, schema),
                        {
                            tables: [name],
                            confirm: name,
                            restart_identity: restartIdentity,
                            cascade,
                        },
                        closeTruncate,
                    )
                }
            >
                <p>
                    Se borrarán todas las filas de <strong className="break-all">{name}</strong>, y no se puede
                    deshacer.
                </p>
                <Checkbox
                    id="restart-identity"
                    checked={restartIdentity}
                    onChange={setRestartIdentity}
                    label="Reiniciar las secuencias de sus columnas"
                    hint="RESTART IDENTITY: los contadores vuelven a empezar."
                />
                <Checkbox
                    id="truncate-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Vaciar también las tablas que la referencian"
                    hint="CASCADE: sin esto, PostgreSQL se niega si otra tabla tiene una clave foránea hacia esta."
                />
            </ConfirmDialog>

            <ConfirmDialog
                open={dropping}
                title={`Eliminar ${singular.toLowerCase()}`}
                confirmLabel="Eliminar para siempre"
                requireText={name}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={closeDrop}
                onConfirm={() =>
                    drop.send(
                        'delete',
                        urls.relation(database, schema, kind, name),
                        { confirm: name, cascade },
                        closeDrop,
                    )
                }
            >
                <p>
                    Se eliminará{' '}
                    <strong className="break-all">
                        {schema}.{name}
                    </strong>
                    , y no se puede deshacer.
                </p>
                <Checkbox
                    id="drop-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también lo que dependa de este objeto"
                    hint="CASCADE: borra vistas, claves foráneas y otros objetos que lo usen. Sin esto, PostgreSQL se niega si algo depende de él."
                />
            </ConfirmDialog>
        </>
    );
}
