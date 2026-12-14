import { Head, router } from '@inertiajs/react';
import { lazy, Suspense, useState, type FormEvent } from 'react';
import type { Drawn } from '../../components/designer/Canvas';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { sendJson } from '../../lib/api';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Diagram, DiagramPositions } from '../../types';

// React Flow is loaded only by whoever opens a diagram.
const Canvas = lazy(() => import('../../components/designer/Canvas'));

const ACTIONS = [
    { value: 'no_action', label: 'NO ACTION (rechazar)' },
    { value: 'restrict', label: 'RESTRICT (rechazar ya)' },
    { value: 'cascade', label: 'CASCADE (propagar)' },
    { value: 'set_null', label: 'SET NULL' },
    { value: 'set_default', label: 'SET DEFAULT' },
];

function ForeignKeyDialog({ database, drawn, onClose }: { database: string; drawn: Drawn; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [onDelete, setOnDelete] = useState('no_action');
    const [onUpdate, setOnUpdate] = useState('no_action');
    const { table, column, target, targetColumn } = drawn;

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.relationConstraints(database, table.schema, table.name),
            {
                kind: 'foreign',
                columns: [column],
                reference_schema: target.schema,
                reference_table: target.name,
                referenced: [targetColumn],
                on_delete: onDelete,
                on_update: onUpdate,
            },
            onClose,
        );
    };

    const actions = (id: string, label: string, value: string, onChange: (value: string) => void) => (
        <Field label={label} htmlFor={id}>
            <select id={id} className={inputClass} value={value} onChange={(event) => onChange(event.target.value)}>
                {ACTIONS.map((action) => (
                    <option key={action.value} value={action.value}>
                        {action.label}
                    </option>
                ))}
            </select>
        </Field>
    );

    return (
        <Modal open onClose={onClose} title="Nueva clave foránea" size="sm">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <p className="text-sm break-words">
                        <strong>
                            {table.schema}.{table.name}
                        </strong>{' '}
                        ({column}) apuntará a{' '}
                        <strong>
                            {target.schema}.{target.name}
                        </strong>{' '}
                        ({targetColumn}).
                    </p>
                    <FormError message={errors.form ?? errors.columns ?? errors.reference_table} />
                    {actions('fk-delete', 'Al borrar la fila referenciada', onDelete, setOnDelete)}
                    {actions('fk-update', 'Al cambiar su clave', onUpdate, setOnUpdate)}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export default function DesignerIndex({
    nav,
    schema,
    diagram,
    positions,
}: {
    nav: { database: string };
    schema: string | null;
    diagram: Diagram;
    positions: DiagramPositions;
}) {
    const [keysOnly, setKeysOnly] = useState(false);
    const [drawn, setDrawn] = useState<Drawn | null>(null);
    const [resetting, setResetting] = useState(false);
    const [resetError, setResetError] = useState('');
    // Counted so the drawing starts over once the saved positions are gone.
    const [generation, setGeneration] = useState(0);
    const { database } = nav;

    const reset = () => {
        sendJson('DELETE', urls.designerLayout(database))
            .then(() => {
                setResetting(false);
                router.reload({ only: ['positions'], onSuccess: () => setGeneration((value) => value + 1) });
            })
            .catch((error: Error) => setResetError(error.message));
    };

    return (
        <>
            <Head title={`Diseñador de ${database}`} />
            <PageHeader
                title="Diseñador"
                subtitle="Arrastra las tablas para ordenarlas. Para crear una clave foránea, arrastra desde el punto de una columna hasta el de la columna a la que apunta."
            >
                <div className="flex flex-wrap items-center gap-3">
                    <Checkbox id="designer-keys" checked={keysOnly} onChange={setKeysOnly} label="Solo claves" />
                    <div className="w-56">
                        <select
                            aria-label="Esquema"
                            className={inputClass}
                            value={schema ?? ''}
                            onChange={(event) =>
                                router.get(
                                    urls.designer(database),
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
                    <Button
                        variant="secondary"
                        onClick={() => {
                            setResetError('');
                            setResetting(true);
                        }}
                    >
                        Reordenar
                    </Button>
                </div>
            </PageHeader>

            {diagram.truncated && (
                <p className="mb-2 rounded bg-amber-50 p-3 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-200">
                    Hay demasiadas tablas para dibujarlas todas: se muestran las primeras {diagram.tables.length}. Elige
                    un esquema.
                </p>
            )}

            {diagram.tables.length === 0 ? (
                <Card>No hay tablas que dibujar aquí.</Card>
            ) : (
                <Suspense fallback={<p className="text-sm text-gray-500">Cargando el diseñador…</p>}>
                    <Canvas
                        key={`${database}/${schema ?? ''}/${generation}`}
                        database={database}
                        diagram={diagram}
                        positions={positions}
                        keysOnly={keysOnly}
                        qualified={schema === null && diagram.tables.some((table) => table.schema !== 'public')}
                        onDraw={setDrawn}
                    />
                </Suspense>
            )}

            {drawn && <ForeignKeyDialog database={database} drawn={drawn} onClose={() => setDrawn(null)} />}

            <ConfirmDialog
                open={resetting}
                title="Reordenar las tablas"
                confirmLabel="Reordenar"
                tone="primary"
                error={resetError}
                onClose={() => setResetting(false)}
                onConfirm={reset}
            >
                <p>
                    Se olvidarán las posiciones que guardaste en esta base de datos y las tablas volverán a colocarse.
                </p>
            </ConfirmDialog>
        </>
    );
}
