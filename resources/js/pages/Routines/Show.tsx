import { faPlay, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, router } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';
import CodeBox from '../../components/sql/CodeBox';
import PropertiesForm from '../../components/structure/PropertiesForm';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Nav, Routine } from '../../types';

interface Props {
    nav: Nav;
    routine: Routine | null;
    /** What a new one starts from. */
    template: string | null;
    schemas: string[];
    roles: string[];
}

const VOLATILITY: Record<Routine['volatility'], string> = {
    immutable: 'IMMUTABLE: siempre el mismo resultado',
    stable: 'STABLE: no cambia dentro de una consulta',
    volatile: 'VOLATILE: puede cambiar en cada llamada',
};

const PARALLEL: Record<Routine['parallel'], string> = {
    safe: 'Segura',
    restricted: 'Restringida',
    unsafe: 'No',
};

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="min-w-0">
            <dt className="text-xs text-gray-500 dark:text-gray-400">{label}</dt>
            <dd className="text-sm break-words">{children}</dd>
        </div>
    );
}

/** The text of a routine and the button that saves it: as a new one, or in place of the one shown. */
function Definition({
    initial,
    method,
    url,
    label,
}: {
    initial: string;
    method: 'post' | 'put';
    url: string;
    label: string;
}) {
    const { send, errors, processing } = useVisit();
    const [definition, setDefinition] = useState(initial);
    const save = () => send(method, url, { definition });

    return (
        <div className="space-y-3">
            <FormError message={errors.definition} />
            <CodeBox
                value={initial}
                onChange={setDefinition}
                onSubmit={save}
                hint="Escribe CREATE FUNCTION o CREATE PROCEDURE. Ctrl+Enter guarda."
                className="h-96"
            />
            <Button onClick={save} disabled={processing || definition.trim() === ''}>
                {processing ? 'Guardando…' : label}
            </Button>
        </div>
    );
}

function Existing({
    database,
    routine,
    schemas,
    roles,
}: {
    database: string;
    routine: Routine;
    schemas: string[];
    roles: string[];
}) {
    const { send, errors, processing, clear } = useVisit();
    const [dropping, setDropping] = useState(false);
    const [cascade, setCascade] = useState(false);
    const noun = routine.kind === 'procedure' ? 'este procedimiento' : 'esta función';
    const callable = routine.kind === 'function' || routine.kind === 'procedure';
    const close = () => {
        setDropping(false);
        setCascade(false);
        clear();
    };

    return (
        <>
            <PageHeader
                title={`${routine.kind === 'procedure' ? 'Procedimiento' : 'Función'} ${routine.name}`}
                subtitle={
                    <span className="font-mono text-xs break-all">
                        {routine.schema}.{routine.name}({routine.signature})
                    </span>
                }
            >
                <div className="flex flex-wrap gap-2">
                    {callable && (
                        <Button variant="secondary" onClick={() => router.get(urls.routineCall(database, routine.oid))}>
                            <FontAwesomeIcon icon={faPlay} />
                            Llamar
                        </Button>
                    )}
                    <Button variant="danger" onClick={() => setDropping(true)}>
                        <FontAwesomeIcon icon={faTrash} />
                        Eliminar
                    </Button>
                </div>
            </PageHeader>

            <Card>
                <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
                    <Fact label="Devuelve">
                        <span className="font-mono text-xs">{routine.returns ?? 'Nada'}</span>
                    </Fact>
                    <Fact label="Lenguaje">{routine.language}</Fact>
                    {routine.kind !== 'procedure' && (
                        <>
                            <Fact label="Volatilidad">{VOLATILITY[routine.volatility]}</Fact>
                            <Fact label="Con un argumento NULL">{routine.strict ? 'Devuelve NULL' : 'Se ejecuta'}</Fact>
                            <Fact label="Paralelizable">{PARALLEL[routine.parallel]}</Fact>
                        </>
                    )}
                    <Fact label="Permisos">
                        {routine.securityDefiner ? 'Los de su propietario (SECURITY DEFINER)' : 'Los de quien la llama'}
                    </Fact>
                    {routine.settings.length > 0 && (
                        <Fact label="Parámetros propios">
                            <span className="font-mono text-xs break-all">{routine.settings.join(', ')}</span>
                        </Fact>
                    )}
                </dl>
            </Card>

            <section className="mt-6">
                <h2 className="mb-2 text-base font-semibold">Definición</h2>
                {routine.definition === null ? (
                    <p className="text-sm text-gray-500 dark:text-gray-400">
                        PostgreSQL no puede escribir la definición de un agregado.
                    </p>
                ) : (
                    <>
                        {routine.extension && (
                            <p className="mb-2 text-sm text-amber-700 dark:text-amber-300">
                                Pertenece a la extensión {routine.extension}: un cambio se pierde al actualizarla.
                            </p>
                        )}
                        <p className="mb-2 text-sm text-gray-500 dark:text-gray-400">
                            Si cambias el nombre o los argumentos en el texto, se crea otra rutina y esta sigue como
                            está.
                        </p>
                        <Definition
                            key={routine.definition}
                            initial={routine.definition}
                            method="put"
                            url={urls.routineDefinition(database, routine.oid)}
                            label="Guardar definición"
                        />
                    </>
                )}
            </section>

            <div className="mt-6">
                <PropertiesForm
                    noun={noun}
                    url={urls.routine(database, routine.oid)}
                    initial={{
                        name: routine.name,
                        owner: routine.owner,
                        comment: routine.comment,
                        schema: routine.schema,
                    }}
                    owners={roles}
                    schemas={schemas}
                />
            </div>

            <ConfirmDialog
                open={dropping}
                title="Eliminar rutina"
                confirmLabel="Eliminar para siempre"
                requireText={routine.name}
                error={errors.confirm}
                busy={processing}
                onClose={close}
                onConfirm={() =>
                    send('delete', urls.routine(database, routine.oid), { confirm: routine.name, cascade })
                }
            >
                <p>
                    Se eliminará <strong className="break-all">{routine.name}</strong> y no se puede deshacer.
                </p>
                <Checkbox
                    id="routine-cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también lo que dependa de ella"
                    hint="Equivale a CASCADE: triggers, vistas o columnas que la usen."
                />
            </ConfirmDialog>
        </>
    );
}

export default function Show({ nav, routine, template, schemas, roles }: Props) {
    const database = nav.database;

    if (!routine) {
        return (
            <>
                <Head title={`Nueva rutina · ${database}`} />
                <PageHeader title="Nueva rutina" subtitle={`En la base de datos ${database}`} />
                <Definition initial={template ?? ''} method="post" url={urls.routines(database)} label="Crear" />
            </>
        );
    }

    return (
        <>
            <Head title={`${routine.name} · ${database}`} />
            {/* Saving may open another routine: everything typed belongs to the one it was typed in. */}
            <Existing key={routine.oid} database={database} routine={routine} schemas={schemas} roles={roles} />
        </>
    );
}
