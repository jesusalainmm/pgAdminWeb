import { useState, type FormEvent } from 'react';
import { fromLocalInput, toLocalInput } from '../../lib/format';
import { useVisit } from '../../lib/useVisit';
import type { RoleEntry } from '../../types';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

const ATTRIBUTES = [
    ['login', 'Puede iniciar sesión (LOGIN)'],
    ['inherit', 'Hereda los privilegios de sus roles (INHERIT)'],
    ['superuser', 'Superusuario (SUPERUSER)'],
    ['create_db', 'Puede crear bases de datos (CREATEDB)'],
    ['create_role', 'Puede crear roles (CREATEROLE)'],
    ['replication', 'Puede replicar (REPLICATION)'],
    ['bypass_rls', 'Ignora la seguridad por filas (BYPASSRLS)'],
] as const;

type Attribute = (typeof ATTRIBUTES)[number][0];

/** `CREATE ROLE` and `ALTER ROLE`: with a role it edits, without one it creates. */
export default function RoleDialog({
    role,
    roles,
    onClose,
}: {
    role: RoleEntry | null;
    roles: RoleEntry[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const editing = role !== null;
    const [name, setName] = useState(role?.name ?? '');
    const [attributes, setAttributes] = useState<Record<Attribute, boolean>>({
        login: role?.login ?? false,
        inherit: role?.inherit ?? true,
        superuser: role?.superuser ?? false,
        create_db: role?.createDb ?? false,
        create_role: role?.createRole ?? false,
        replication: role?.replication ?? false,
        bypass_rls: role?.bypassRls ?? false,
    });
    const [limit, setLimit] = useState(String(role?.connectionLimit ?? -1));
    const [password, setPassword] = useState('');
    const [clearPassword, setClearPassword] = useState(false);
    const [validUntil, setValidUntil] = useState(toLocalInput(role?.validUntil ?? null));
    const [memberships, setMemberships] = useState<Record<string, boolean>>(
        Object.fromEntries((role?.memberOf ?? []).map((membership) => [membership.role, membership.admin])),
    );
    const [filter, setFilter] = useState('');

    const candidates = roles
        .filter((other) => other.name !== role?.name && other.name.toLowerCase().includes(filter.trim().toLowerCase()))
        // The ones already granted first, then alphabetical order as the server sent them.
        .sort((a, b) => Number(b.name in memberships) - Number(a.name in memberships));

    const toggleMembership = (member: string, on: boolean) =>
        setMemberships((current) => {
            const next = { ...current };

            if (on) {
                next[member] = false;
            } else {
                delete next[member];
            }

            return next;
        });

    const submit = (event: FormEvent) => {
        event.preventDefault();
        const granted = Object.keys(memberships);
        const data = {
            name: name.trim(),
            ...attributes,
            connection_limit: limit === '' ? -1 : Number(limit),
            password: password === '' ? null : password,
            clear_password: clearPassword && password === '',
            valid_until: fromLocalInput(validUntil),
            member_of: granted,
            admin_of: granted.filter((member) => memberships[member]),
        };

        send(editing ? 'put' : 'post', editing ? `/roles/${encodeURIComponent(role.name)}` : '/roles', data, onClose);
    };

    return (
        <Modal open onClose={onClose} title={editing ? `Editar el rol ${role.name}` : 'Nuevo rol'} size="lg">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />

                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <Field
                            label="Nombre"
                            htmlFor="role-name"
                            error={errors.name}
                            hint={editing ? '(no se puede cambiar aquí)' : undefined}
                        >
                            <input
                                id="role-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                readOnly={editing}
                                maxLength={63}
                                autoFocus={!editing}
                                autoComplete="off"
                            />
                        </Field>
                        <Field
                            label="Contraseña"
                            htmlFor="role-password"
                            error={errors.password}
                            hint={editing ? '(vacía: sin cambios)' : undefined}
                        >
                            <input
                                id="role-password"
                                type="password"
                                className={inputClass}
                                value={password}
                                onChange={(event) => setPassword(event.target.value)}
                                autoComplete="new-password"
                                placeholder={editing ? 'Sin cambios' : undefined}
                            />
                        </Field>
                    </div>

                    {editing && (
                        <Checkbox
                            id="role-clear-password"
                            checked={clearPassword}
                            disabled={password !== ''}
                            onChange={setClearPassword}
                            label="Quitar la contraseña"
                            hint="El rol dejará de poder entrar con contraseña."
                        />
                    )}

                    <div className="grid grid-cols-1 gap-x-4 gap-y-2 sm:grid-cols-2">
                        {ATTRIBUTES.map(([attribute, label]) => (
                            <Checkbox
                                key={attribute}
                                id={`role-${attribute}`}
                                label={label}
                                checked={attributes[attribute]}
                                onChange={(checked) =>
                                    setAttributes((current) => ({ ...current, [attribute]: checked }))
                                }
                            />
                        ))}
                    </div>

                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <Field
                            label="Límite de conexiones"
                            hint="(-1: sin límite)"
                            htmlFor="role-limit"
                            error={errors.connection_limit}
                        >
                            <input
                                id="role-limit"
                                type="number"
                                min={-1}
                                className={inputClass}
                                value={limit}
                                onChange={(event) => setLimit(event.target.value)}
                            />
                        </Field>
                        <Field
                            label="La contraseña caduca"
                            hint="(vacío: nunca)"
                            htmlFor="role-valid"
                            error={errors.valid_until}
                        >
                            <input
                                id="role-valid"
                                type="datetime-local"
                                className={inputClass}
                                value={validUntil}
                                onChange={(event) => setValidUntil(event.target.value)}
                            />
                        </Field>
                    </div>

                    <fieldset className="rounded border border-gray-200 dark:border-gray-700">
                        <legend className="ml-3 px-1 text-xs font-medium text-gray-600 dark:text-gray-300">
                            Es miembro de ({Object.keys(memberships).length})
                        </legend>
                        <div className="space-y-2 p-3">
                            <input
                                type="search"
                                className={inputClass}
                                value={filter}
                                onChange={(event) => setFilter(event.target.value)}
                                placeholder="Filtrar roles…"
                                aria-label="Filtrar roles"
                            />
                            <ul className="max-h-48 divide-y divide-gray-100 overflow-y-auto dark:divide-gray-700">
                                {candidates.map((other) => {
                                    const granted = other.name in memberships;

                                    return (
                                        <li
                                            key={other.name}
                                            className="flex flex-wrap items-center gap-x-4 gap-y-1 py-1.5"
                                        >
                                            <div className="min-w-0 flex-1">
                                                <Checkbox
                                                    id={`member-${other.name}`}
                                                    label={<span className="break-all">{other.name}</span>}
                                                    checked={granted}
                                                    onChange={(checked) => toggleMembership(other.name, checked)}
                                                />
                                            </div>
                                            {granted && (
                                                <Checkbox
                                                    id={`admin-${other.name}`}
                                                    label="con ADMIN OPTION"
                                                    checked={memberships[other.name]}
                                                    onChange={(checked) =>
                                                        setMemberships((current) => ({
                                                            ...current,
                                                            [other.name]: checked,
                                                        }))
                                                    }
                                                />
                                            )}
                                        </li>
                                    );
                                })}
                                {candidates.length === 0 && (
                                    <li className="py-3 text-center text-sm text-gray-500">Ningún rol coincide.</li>
                                )}
                            </ul>
                        </div>
                    </fieldset>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === ''}>
                        {processing ? 'Guardando…' : editing ? 'Guardar' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
