import { Head } from '@inertiajs/react';
import { useState } from 'react';
import PropertiesForm from '../../components/structure/PropertiesForm';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Nav, SchemaDetail } from '../../types';

export default function Operations({ nav, details, owners }: { nav: Nav; details: SchemaDetail; owners: string[] }) {
    const [dropping, setDropping] = useState(false);
    const [cascade, setCascade] = useState(false);
    const drop = useVisit();
    const schema = details.name;
    const objects = details.tables + details.views + details.sequences;

    const close = () => {
        setDropping(false);
        setCascade(false);
        drop.clear();
    };

    return (
        <>
            <Head title={`Operaciones · ${schema}`} />
            <PageHeader title={`Operaciones del esquema ${schema}`} subtitle={`En la base de datos ${nav.database}.`} />

            <div className="space-y-4">
                <PropertiesForm
                    noun="este esquema"
                    url={urls.schema(nav.database, schema)}
                    initial={{ name: schema, owner: details.owner, comment: details.comment }}
                    owners={owners}
                    nameLocked={details.system ? 'Un esquema del sistema no se puede renombrar' : undefined}
                />

                <Card className="max-w-2xl border-red-200 dark:border-red-900">
                    <h2 className="mb-1 text-base font-semibold text-red-700 dark:text-red-400">Eliminar el esquema</h2>
                    <p className="mb-4 text-sm text-gray-500 dark:text-gray-400">
                        Borra el esquema y, si lo eliges, todo lo que contiene. No se puede deshacer.
                    </p>
                    <Button
                        variant="danger"
                        onClick={() => setDropping(true)}
                        disabled={details.system}
                        title={details.system ? 'Un esquema del sistema no se puede eliminar' : undefined}
                    >
                        Eliminar el esquema
                    </Button>
                </Card>
            </div>

            <ConfirmDialog
                open={dropping}
                title="Eliminar esquema"
                confirmLabel="Eliminar para siempre"
                requireText={schema}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={close}
                onConfirm={() =>
                    drop.send('delete', urls.schema(nav.database, schema), { confirm: schema, cascade }, close)
                }
            >
                <p>
                    Se eliminará el esquema <strong className="break-all">{schema}</strong>, y no se puede deshacer.
                </p>
                {objects > 0 && (
                    <p className="text-amber-700 dark:text-amber-300">
                        Contiene {details.tables} {details.tables === 1 ? 'tabla' : 'tablas'}, {details.views}{' '}
                        {details.views === 1 ? 'vista' : 'vistas'} y {details.sequences}{' '}
                        {details.sequences === 1 ? 'secuencia' : 'secuencias'}. PostgreSQL se negará mientras no elijas
                        eliminarlas también.
                    </p>
                )}
                <Checkbox
                    id="cascade"
                    checked={cascade}
                    onChange={setCascade}
                    label="Eliminar también todo lo que contiene"
                    hint="Equivale a CASCADE: borra sus objetos y lo que dependa de ellos, aunque esté en otros esquemas."
                />
            </ConfirmDialog>
        </>
    );
}
