import { faCheck, faPencil, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { useVisit } from '../../lib/useVisit';
import type { Grant, PrivilegeEntry, Privileges } from '../../types';
import ConfirmDialog from '../ui/ConfirmDialog';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

const PUBLIC = 'public';

/** The privileges of each role on one object, with the `GRANT` and `REVOKE` that change them. */
interface Props {
    /** Where the change goes. */
    url: string;
    privileges: Privileges;
    /** The roles a privilege can be given to, besides `public`. */
    roles: string[];
}

const label = (grantee: string) => (grantee === PUBLIC ? 'PUBLIC (todos los roles)' : grantee);

interface EditProps {
    url: string;
    applicable: string[];
    /** The role being edited, or none to choose one. */
    entry: PrivilegeEntry | null;
    candidates: string[];
    onClose: () => void;
}

function EditDialog({ url, applicable, entry, candidates, onClose }: EditProps) {
    const { send, errors, processing } = useVisit();
    const [grantee, setGrantee] = useState(entry?.grantee ?? candidates[0] ?? '');
    const [chosen, setChosen] = useState<Record<string, boolean | 'option'>>(
        Object.fromEntries(
            (entry?.grants ?? []).map((grant) => [grant.privilege, grant.grantOption ? 'option' : true]),
        ),
    );

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'put',
            url,
            {
                grantee,
                grants: applicable
                    .filter((privilege) => chosen[privilege])
                    .map((privilege) => ({ privilege, grant_option: chosen[privilege] === 'option' })),
            },
            onClose,
        );
    };

    return (
        <Modal
            open
            onClose={onClose}
            title={entry ? `Privilegios de ${label(entry.grantee)}` : 'Conceder privilegios'}
            size="sm"
        >
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    {!entry && (
                        <Field label="Rol" htmlFor="grantee" error={errors.grantee}>
                            <select
                                id="grantee"
                                className={inputClass}
                                value={grantee}
                                onChange={(event) => setGrantee(event.target.value)}
                            >
                                {candidates.map((candidate) => (
                                    <option key={candidate} value={candidate}>
                                        {label(candidate)}
                                    </option>
                                ))}
                            </select>
                        </Field>
                    )}

                    <ul className="space-y-3">
                        {applicable.map((privilege) => (
                            <li key={privilege}>
                                <Checkbox
                                    id={`privilege-${privilege}`}
                                    label={<span className="font-mono">{privilege}</span>}
                                    checked={!!chosen[privilege]}
                                    onChange={(checked) =>
                                        setChosen((current) => ({ ...current, [privilege]: checked }))
                                    }
                                />
                                <div className="mt-1 ml-6">
                                    <Checkbox
                                        id={`option-${privilege}`}
                                        label="Con opción de conceder"
                                        checked={chosen[privilege] === 'option'}
                                        disabled={!chosen[privilege]}
                                        onChange={(checked) =>
                                            setChosen((current) => ({
                                                ...current,
                                                [privilege]: checked ? 'option' : true,
                                            }))
                                        }
                                    />
                                </div>
                            </li>
                        ))}
                    </ul>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || grantee === ''}>
                        {processing ? 'Guardando…' : 'Guardar'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export default function PrivilegesEditor({ url, privileges, roles }: Props) {
    const [editing, setEditing] = useState<PrivilegeEntry | 'new' | null>(null);
    const [revoking, setRevoking] = useState<PrivilegeEntry | null>(null);
    const revoke = useVisit();

    const listed = new Set(privileges.entries.map((entry) => entry.grantee));
    const candidates = [PUBLIC, ...roles].filter((role) => !listed.has(role));
    const closeRevoke = () => {
        setRevoking(null);
        revoke.clear();
    };

    return (
        <>
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <p className="text-sm text-gray-600 dark:text-gray-300">
                    Propietario: <strong>{privileges.owner}</strong>. Solo él, un superusuario o un rol con la opción de
                    conceder puede cambiar estos privilegios.
                </p>
                <Button onClick={() => setEditing('new')} disabled={candidates.length === 0}>
                    <FontAwesomeIcon icon={faPlus} />
                    Conceder a un rol
                </Button>
            </div>

            <Table>
                <Thead>
                    <Th>Rol</Th>
                    {privileges.applicable.map((privilege) => (
                        <Th key={privilege} className="text-center font-mono">
                            {privilege}
                        </Th>
                    ))}
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {privileges.entries.map((entry) => (
                        <tr key={entry.grantee} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                {label(entry.grantee)}{' '}
                                {entry.grantee === privileges.owner && <Badge tone="blue">propietario</Badge>}
                            </Td>
                            {privileges.applicable.map((privilege) => {
                                const grant: Grant | undefined = entry.grants.find(
                                    (item) => item.privilege === privilege,
                                );

                                return (
                                    <Td key={privilege} className="text-center">
                                        {grant ? (
                                            <span
                                                className="inline-flex items-center gap-1 text-green-700 dark:text-green-400"
                                                title={grant.grantOption ? 'Con opción de conceder' : 'Concedido'}
                                            >
                                                <FontAwesomeIcon icon={faCheck} />
                                                <span className="sr-only">Concedido</span>
                                                {grant.grantOption && <span className="text-xs">+ opción</span>}
                                            </span>
                                        ) : (
                                            <span
                                                className="text-gray-300 dark:text-gray-600"
                                                aria-label="No concedido"
                                            >
                                                —
                                            </span>
                                        )}
                                    </Td>
                                );
                            })}
                            <Td className="text-right whitespace-nowrap">
                                <button
                                    type="button"
                                    onClick={() => setEditing(entry)}
                                    aria-label={`Editar los privilegios de ${label(entry.grantee)}`}
                                    title="Editar"
                                    className="rounded p-2 text-gray-500 hover:bg-gray-100 hover:text-gray-900 dark:hover:bg-gray-700 dark:hover:text-white"
                                >
                                    <FontAwesomeIcon icon={faPencil} />
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setRevoking(entry)}
                                    aria-label={`Quitar todos los privilegios de ${label(entry.grantee)}`}
                                    title="Quitar todos"
                                    className="rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 dark:hover:bg-red-950"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </Td>
                        </tr>
                    ))}
                    {privileges.entries.length === 0 && (
                        <EmptyRow columns={privileges.applicable.length + 2}>
                            Ningún rol tiene privilegios concedidos.
                        </EmptyRow>
                    )}
                </Tbody>
            </Table>

            {editing && (
                <EditDialog
                    url={url}
                    applicable={privileges.applicable}
                    entry={editing === 'new' ? null : editing}
                    candidates={candidates}
                    onClose={() => setEditing(null)}
                />
            )}

            <ConfirmDialog
                open={revoking !== null}
                title="Quitar privilegios"
                confirmLabel="Quitar todos"
                error={revoke.errors.form}
                busy={revoke.processing}
                onClose={closeRevoke}
                onConfirm={() => {
                    if (revoking) {
                        revoke.send('put', url, { grantee: revoking.grantee, grants: [] }, closeRevoke);
                    }
                }}
            >
                <p>
                    <strong className="break-all">{revoking && label(revoking.grantee)}</strong> perderá todos sus
                    privilegios sobre este objeto.
                </p>
            </ConfirmDialog>
        </>
    );
}
