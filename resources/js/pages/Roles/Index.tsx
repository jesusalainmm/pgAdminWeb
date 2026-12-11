import { faPen, faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head } from '@inertiajs/react';
import { useState } from 'react';
import RoleDialog from '../../components/server/RoleDialog';
import ConfirmDialog from '../../components/ui/ConfirmDialog';
import { Button, Checkbox } from '../../components/ui/form';
import { PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, SearchBox, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatMoment } from '../../lib/format';
import { useVisit } from '../../lib/useVisit';
import type { RoleEntry } from '../../types';

const ATTRIBUTES: [keyof RoleEntry, string][] = [
    ['createDb', 'CREATEDB'],
    ['createRole', 'CREATEROLE'],
    ['replication', 'REPLICATION'],
    ['bypassRls', 'BYPASSRLS'],
];

export default function RolesIndex({ roles }: { roles: RoleEntry[] }) {
    const [filter, setFilter] = useState('');
    const [system, setSystem] = useState(false);
    // `undefined`: closed. `null`: a new role. A role: that one being edited.
    const [editing, setEditing] = useState<RoleEntry | null | undefined>(undefined);
    const [dropping, setDropping] = useState<RoleEntry | null>(null);
    const drop = useVisit();

    const needle = filter.trim().toLowerCase();
    const shown = roles.filter((role) => (system || !role.system) && role.name.toLowerCase().includes(needle));

    const closeDrop = () => {
        setDropping(null);
        drop.clear();
    };

    return (
        <>
            <Head title="Roles" />
            <PageHeader
                title="Roles"
                subtitle="Usuarios y grupos del servidor. PostgreSQL decide qué puede hacer cada uno."
            >
                <Button onClick={() => setEditing(null)}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nuevo rol
                </Button>
            </PageHeader>

            <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
                <SearchBox value={filter} onChange={setFilter} label="Filtrar roles" />
                <Checkbox
                    id="system-roles"
                    label="Mostrar roles del sistema (pg_*)"
                    checked={system}
                    onChange={setSystem}
                />
                <span className="text-sm text-gray-500 dark:text-gray-400">
                    {shown.length} de {roles.length}
                </span>
            </div>

            <Table>
                <Thead>
                    <Th>Rol</Th>
                    <Th>Inicio de sesión</Th>
                    <Th className="hidden md:table-cell">Atributos</Th>
                    <Th className="hidden text-right lg:table-cell">Límite</Th>
                    <Th className="hidden lg:table-cell">Caduca</Th>
                    <Th className="hidden sm:table-cell">Miembro de</Th>
                    <Th>
                        <span className="sr-only">Acciones</span>
                    </Th>
                </Thead>
                <Tbody>
                    {shown.map((role) => (
                        <tr key={role.name} className="hover:bg-gray-50 dark:hover:bg-gray-700/40">
                            <Td>
                                <span className="font-medium break-all">{role.name}</span>{' '}
                                {role.superuser && <Badge tone="red">superusuario</Badge>}{' '}
                                {role.system && <Badge>sistema</Badge>} {role.current && <Badge tone="blue">tú</Badge>}
                                {role.comment && (
                                    <span className="block text-xs text-gray-500 dark:text-gray-400">
                                        {role.comment}
                                    </span>
                                )}
                            </Td>
                            <Td>{role.login ? <Badge tone="green">sí</Badge> : <Badge>no</Badge>}</Td>
                            <Td className="hidden md:table-cell">
                                <div className="flex flex-wrap gap-1">
                                    {!role.inherit && <Badge tone="amber">NOINHERIT</Badge>}
                                    {ATTRIBUTES.filter(([key]) => role[key]).map(([key, label]) => (
                                        <Badge key={key}>{label}</Badge>
                                    ))}
                                </div>
                            </Td>
                            <Td className="hidden text-right tabular-nums lg:table-cell">
                                {role.connectionLimit < 0 ? '—' : role.connectionLimit}
                            </Td>
                            <Td className="hidden lg:table-cell">{formatMoment(role.validUntil)}</Td>
                            <Td className="hidden sm:table-cell">
                                <div className="flex flex-wrap gap-1">
                                    {role.memberOf.map((membership) => (
                                        <Badge key={membership.role} tone={membership.admin ? 'blue' : 'gray'}>
                                            {membership.role}
                                            {membership.admin && ' (admin)'}
                                        </Badge>
                                    ))}
                                </div>
                            </Td>
                            <Td className="text-right whitespace-nowrap">
                                <button
                                    type="button"
                                    onClick={() => setEditing(role)}
                                    disabled={role.system}
                                    aria-label={`Editar el rol ${role.name}`}
                                    title={role.system ? 'Los roles del sistema no se editan' : 'Editar'}
                                    className="rounded p-2 text-gray-500 hover:bg-gray-100 hover:text-gray-900 disabled:cursor-not-allowed disabled:opacity-30 dark:hover:bg-gray-700 dark:hover:text-white"
                                >
                                    <FontAwesomeIcon icon={faPen} />
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setDropping(role)}
                                    disabled={role.system || role.current}
                                    aria-label={`Eliminar el rol ${role.name}`}
                                    title={
                                        role.current
                                            ? 'Es el rol de esta sesión'
                                            : role.system
                                              ? 'Los roles del sistema no se eliminan'
                                              : 'Eliminar'
                                    }
                                    className="rounded p-2 text-gray-500 hover:bg-red-50 hover:text-red-700 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-gray-500 dark:hover:bg-red-950"
                                >
                                    <FontAwesomeIcon icon={faTrash} />
                                </button>
                            </Td>
                        </tr>
                    ))}
                    {shown.length === 0 && <EmptyRow columns={7}>Ningún rol coincide.</EmptyRow>}
                </Tbody>
            </Table>

            {editing !== undefined && <RoleDialog role={editing} roles={roles} onClose={() => setEditing(undefined)} />}

            <ConfirmDialog
                open={dropping !== null}
                title="Eliminar rol"
                confirmLabel="Eliminar el rol"
                requireText={dropping?.name}
                error={drop.errors.confirm}
                busy={drop.processing}
                onClose={closeDrop}
                onConfirm={() => {
                    if (dropping) {
                        drop.send(
                            'delete',
                            `/roles/${encodeURIComponent(dropping.name)}`,
                            { confirm: dropping.name },
                            closeDrop,
                        );
                    }
                }}
            >
                <p>
                    Se eliminará el rol <strong className="break-all">{dropping?.name}</strong>. Si es dueño de objetos
                    o tiene privilegios, PostgreSQL se negará: reasígnalos antes.
                </p>
            </ConfirmDialog>
        </>
    );
}
