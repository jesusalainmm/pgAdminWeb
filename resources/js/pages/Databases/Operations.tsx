import { Head } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import PropertiesForm from '../../components/structure/PropertiesForm';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../../components/ui/form';
import { FormError } from '../../components/ui/Modal';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { DatabaseEntry, Nav } from '../../types';

interface Props {
    nav: Nav;
    details: DatabaseEntry;
    owners: string[];
    /** The database this session logged into. */
    current: boolean;
}

function CopyForm({ database, owners }: { database: string; owners: string[] }) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [owner, setOwner] = useState('');

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', urls.databaseCopies(database), { name: name.trim(), owner: owner === '' ? null : owner });
    };

    return (
        <Card className="max-w-2xl">
            <h2 className="mb-1 text-base font-semibold">Copiar la base de datos</h2>
            <p className="mb-4 text-sm text-gray-500 dark:text-gray-400">
                Crea una base nueva con la estructura y los datos de esta (<code>CREATE DATABASE … TEMPLATE</code>).
                PostgreSQL solo la copia si nadie más está conectado a ella.
            </p>
            <form onSubmit={submit} className="space-y-4">
                <FormError message={errors.form} />
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <Field label="Nombre de la copia" htmlFor="copy-name" error={errors.name}>
                        <input
                            id="copy-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoComplete="off"
                        />
                    </Field>
                    <Field label="Propietario" htmlFor="copy-owner" error={errors.owner}>
                        <select
                            id="copy-owner"
                            className={inputClass}
                            value={owner}
                            onChange={(event) => setOwner(event.target.value)}
                        >
                            <option value="">Yo (el rol de esta sesión)</option>
                            {owners.map((role) => (
                                <option key={role}>{role}</option>
                            ))}
                        </select>
                    </Field>
                </div>
                <Button type="submit" disabled={processing || name.trim() === ''}>
                    {processing ? 'Copiando…' : 'Crear la copia'}
                </Button>
            </form>
        </Card>
    );
}

export default function Operations({ nav, details, owners, current }: Props) {
    const [dropping, setDropping] = useState(false);
    const [force, setForce] = useState(false);
    const drop = useVisit();

    const close = () => {
        setDropping(false);
        setForce(false);
        drop.clear();
    };

    return (
        <>
            <Head title={`Operaciones · ${nav.database}`} />
            <PageHeader title={`Operaciones de ${nav.database}`} />

            <div className="space-y-4">
                <PropertiesForm
                    noun="esta base de datos"
                    url={urls.database(nav.database)}
                    initial={{ name: details.name, owner: details.owner, comment: details.comment }}
                    owners={owners}
                    nameLocked={
                        current
                            ? 'Es la base de datos de esta sesión: PostgreSQL no puede renombrarla mientras la usas'
                            : undefined
                    }
                />

                <CopyForm database={nav.database} owners={owners} />

                <Card className="max-w-2xl border-red-200 dark:border-red-900">
                    <h2 className="mb-1 text-base font-semibold text-red-700 dark:text-red-400">
                        Eliminar la base de datos
                    </h2>
                    <p className="mb-4 text-sm text-gray-500 dark:text-gray-400">
                        Borra la base de datos con todos sus datos. No se puede deshacer.
                    </p>
                    <Button
                        variant="danger"
                        onClick={() => setDropping(true)}
                        disabled={current || details.isTemplate}
                        title={
                            current
                                ? 'Es la base de datos de esta sesión'
                                : details.isTemplate
                                  ? 'Una plantilla no se puede eliminar'
                                  : undefined
                        }
                    >
                        Eliminar la base de datos
                    </Button>
                </Card>
            </div>

            <ConfirmDialog
                open={dropping}
                title="Eliminar base de datos"
                confirmLabel="Eliminar para siempre"
                requireText={details.name}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={close}
                onConfirm={() =>
                    drop.send('delete', urls.database(details.name), { confirm: details.name, force }, close)
                }
            >
                <p>
                    Se eliminará la base de datos <strong className="break-all">{details.name}</strong> con todos sus
                    datos, y no se puede deshacer.
                </p>
                <Checkbox
                    id="force"
                    checked={force}
                    onChange={setForce}
                    label="Desconectar a los demás usuarios"
                    hint="Equivale a WITH (FORCE): termina sus sesiones sin avisar."
                />
            </ConfirmDialog>
        </>
    );
}
