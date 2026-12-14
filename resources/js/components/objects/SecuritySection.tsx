import { faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import type { Policy, PolicyCommand, RowSecurity } from '../../types';
import { DropDialog } from '../structure/DesignDialogs';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';
import { Card } from '../ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../ui/Table';

interface Target {
    database: string;
    schema: string;
    name: string;
}

const COMMANDS: Record<PolicyCommand, string> = {
    all: 'Todas (ALL)',
    select: 'SELECT',
    insert: 'INSERT',
    update: 'UPDATE',
    delete: 'DELETE',
};

/** `CREATE POLICY`, or `ALTER POLICY` when there is one to change. */
function PolicyDialog({
    database,
    schema,
    name: table,
    policy,
    roles,
    onClose,
}: Target & { policy?: Policy; roles: string[]; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState(policy?.name ?? '');
    const [command, setCommand] = useState<PolicyCommand>(policy?.command ?? 'all');
    const [permissive, setPermissive] = useState(policy?.permissive ?? true);
    const [chosen, setChosen] = useState<string[]>(policy?.roles.filter((role) => role !== 'public') ?? []);
    const [using, setUsing] = useState(policy?.using ?? '');
    const [check, setCheck] = useState(policy?.check ?? '');
    // An insert looks at no existing row, and a select or a delete writes none.
    const takesUsing = command !== 'insert';
    const takesCheck = command !== 'select' && command !== 'delete';

    const submit = (event: FormEvent) => {
        event.preventDefault();

        const rules = { roles: chosen, using: takesUsing ? using : null, check: takesCheck ? check : null };

        if (policy) {
            send('put', urls.policy(database, schema, table, policy.name), { name: name.trim(), ...rules }, onClose);
        } else {
            send(
                'post',
                urls.policies(database, schema, table),
                { name: name.trim(), permissive, command, ...rules },
                onClose,
            );
        }
    };

    const condition = (id: string, label: string, value: string, set: (value: string) => void, hint: string) => (
        <Field label={label} htmlFor={id} hint={hint}>
            <textarea
                id={id}
                className={`${inputClass} font-mono`}
                rows={2}
                value={value}
                onChange={(event) => set(event.target.value)}
                maxLength={2000}
                spellCheck={false}
            />
        </Field>
    );

    return (
        <Modal open onClose={onClose} title={policy ? `Modificar ${policy.name}` : 'Nueva política'} size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <Field label="Nombre" htmlFor="policy-name" error={errors.name}>
                        <input
                            id="policy-name"
                            className={inputClass}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                            maxLength={63}
                            autoFocus
                            autoComplete="off"
                        />
                    </Field>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Operación" htmlFor="policy-command">
                            <select
                                id="policy-command"
                                className={inputClass}
                                value={command}
                                disabled={!!policy}
                                onChange={(event) => setCommand(event.target.value as PolicyCommand)}
                            >
                                {Object.entries(COMMANDS).map(([value, label]) => (
                                    <option key={value} value={value}>
                                        {label}
                                    </option>
                                ))}
                            </select>
                        </Field>
                        <Field label="Clase" htmlFor="policy-kind">
                            <select
                                id="policy-kind"
                                className={inputClass}
                                value={permissive ? 'permissive' : 'restrictive'}
                                disabled={!!policy}
                                onChange={(event) => setPermissive(event.target.value === 'permissive')}
                            >
                                <option value="permissive">Permisiva: da acceso</option>
                                <option value="restrictive">Restrictiva: lo limita</option>
                            </select>
                        </Field>
                    </div>
                    <fieldset>
                        <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                            Roles <span className="font-normal text-gray-400">(ninguno: todos)</span>
                        </legend>
                        <div className="flex max-h-32 flex-wrap gap-x-4 gap-y-1 overflow-y-auto">
                            {roles.map((role) => (
                                <Checkbox
                                    key={role}
                                    id={`policy-role-${role}`}
                                    label={role}
                                    checked={chosen.includes(role)}
                                    onChange={(on) =>
                                        setChosen((current) =>
                                            on ? [...current, role] : current.filter((item) => item !== role),
                                        )
                                    }
                                />
                            ))}
                        </div>
                    </fieldset>
                    {takesUsing &&
                        condition('policy-using', 'Filas visibles (USING)', using, setUsing, 'condición SQL')}
                    {takesCheck &&
                        condition(
                            'policy-check',
                            'Filas que se pueden escribir (WITH CHECK)',
                            check,
                            setCheck,
                            'condición SQL',
                        )}
                    {policy && (
                        <p className="text-xs text-gray-500 dark:text-gray-400">
                            Dejar una condición en blanco la conserva como está; para quitarla, elimina la política.
                        </p>
                    )}
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === ''}>
                        {processing ? 'Guardando…' : policy ? 'Guardar' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export default function SecuritySection({
    security,
    roles,
    ...target
}: Target & { security: RowSecurity; roles: string[] }) {
    const { database, schema, name } = target;
    const { send, errors, processing } = useVisit();
    const [editing, setEditing] = useState<Policy | 'new' | null>(null);
    const [dropping, setDropping] = useState<string | null>(null);
    const save = (enabled: boolean, forced: boolean) =>
        send('put', urls.rowSecurity(database, schema, name), { enabled, forced });

    return (
        <section className="mt-6">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-base font-semibold">
                    Seguridad de filas (RLS)
                    <span className="ml-2 text-sm font-normal text-gray-500">{security.policies.length}</span>
                </h2>
                <Button variant="secondary" onClick={() => setEditing('new')}>
                    <FontAwesomeIcon icon={faPlus} />
                    Nueva política
                </Button>
            </div>
            <Card className="mb-3 space-y-2">
                <FormError message={errors.form} />
                <Checkbox
                    id="rls-enabled"
                    label="Filtrar las filas según las políticas"
                    hint="Activada y sin políticas, solo el propietario ve filas."
                    checked={security.enabled}
                    disabled={processing}
                    onChange={(enabled) => save(enabled, security.forced)}
                />
                <Checkbox
                    id="rls-forced"
                    label="Aplicarlas también al propietario"
                    checked={security.forced}
                    disabled={processing}
                    onChange={(forced) => save(security.enabled, forced)}
                />
            </Card>
            {!security.enabled && security.policies.length > 0 && (
                <p className="mb-2 text-sm text-amber-700 dark:text-amber-300">
                    Las políticas no se aplican mientras la seguridad de filas esté desactivada.
                </p>
            )}
            <Table>
                <Thead>
                    <Th>Nombre</Th>
                    <Th>Operación</Th>
                    <Th>Roles</Th>
                    <Th>Condiciones</Th>
                    <Th className="text-right">Acciones</Th>
                </Thead>
                <Tbody>
                    {security.policies.length === 0 && <EmptyRow columns={5}>Sin políticas.</EmptyRow>}
                    {security.policies.map((policy) => (
                        <tr key={policy.name}>
                            <Td className="font-medium whitespace-nowrap">
                                {policy.name}
                                {!policy.permissive && (
                                    <>
                                        {' '}
                                        <Badge tone="amber">restrictiva</Badge>
                                    </>
                                )}
                            </Td>
                            <Td>{COMMANDS[policy.command]}</Td>
                            <Td>
                                <div className="min-w-24 break-words">{policy.roles.join(', ')}</div>
                            </Td>
                            <Td>
                                <div className="min-w-56 font-mono text-xs break-words">
                                    {policy.using !== null && <div>USING {policy.using}</div>}
                                    {policy.check !== null && <div>WITH CHECK {policy.check}</div>}
                                </div>
                            </Td>
                            <Td className="text-right whitespace-nowrap">
                                <span className="inline-flex gap-3">
                                    <button
                                        type="button"
                                        className="text-sm text-blue-700 hover:underline dark:text-blue-300"
                                        onClick={() => setEditing(policy)}
                                    >
                                        Modificar
                                    </button>
                                    <button
                                        type="button"
                                        className="text-sm text-red-700 hover:underline dark:text-red-400"
                                        onClick={() => setDropping(policy.name)}
                                    >
                                        Eliminar
                                    </button>
                                </span>
                            </Td>
                        </tr>
                    ))}
                </Tbody>
            </Table>

            {editing !== null && (
                <PolicyDialog
                    {...target}
                    policy={editing === 'new' ? undefined : editing}
                    roles={roles}
                    onClose={() => setEditing(null)}
                />
            )}
            {dropping !== null && (
                <DropDialog
                    title="Eliminar política"
                    name={dropping}
                    url={urls.policy(database, schema, name, dropping)}
                    warning={
                        <>
                            Se eliminará la política <strong>{dropping}</strong>: cambiará qué filas ve cada rol.
                        </>
                    }
                    onClose={() => setDropping(null)}
                />
            )}
        </section>
    );
}
