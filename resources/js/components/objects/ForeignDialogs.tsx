import { faPlus, faTrash } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { Button, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

interface Option {
    name: string;
    value: string;
}

const secret = (name: string) => /pass|secret|token|key/i.test(name);

/** The `OPTIONS (…)` of a server or a mapping: what each wrapper accepts is its own affair. */
function OptionRows({ options, onChange }: { options: Option[]; onChange: (options: Option[]) => void }) {
    const change = (position: number, patch: Partial<Option>) =>
        onChange(options.map((option, at) => (at === position ? { ...option, ...patch } : option)));

    return (
        <fieldset className="space-y-2">
            <legend className="mb-1 text-xs font-medium text-gray-600 dark:text-gray-300">Opciones</legend>
            {options.map((option, position) => (
                <div key={position} className="flex items-end gap-2">
                    <Field label="Opción" htmlFor={`option-name-${position}`} className="w-40">
                        <input
                            id={`option-name-${position}`}
                            className={inputClass}
                            value={option.name}
                            onChange={(event) => change(position, { name: event.target.value })}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                    <Field label="Valor" htmlFor={`option-value-${position}`} className="min-w-0 flex-1">
                        <input
                            id={`option-value-${position}`}
                            type={secret(option.name) ? 'password' : 'text'}
                            className={inputClass}
                            value={option.value}
                            onChange={(event) => change(position, { value: event.target.value })}
                            autoComplete="new-password"
                            spellCheck={false}
                        />
                    </Field>
                    <Button
                        variant="secondary"
                        aria-label={`Quitar la opción ${position + 1}`}
                        onClick={() => onChange(options.filter((_, at) => at !== position))}
                    >
                        <FontAwesomeIcon icon={faTrash} />
                    </Button>
                </div>
            ))}
            <Button variant="secondary" onClick={() => onChange([...options, { name: '', value: '' }])}>
                <FontAwesomeIcon icon={faPlus} />
                Añadir opción
            </Button>
        </fieldset>
    );
}

const payload = (options: Option[]) =>
    JSON.stringify(options.filter((option) => option.name.trim() !== '' && option.value !== ''));

export function NewServerDialog({
    database,
    wrappers,
    onClose,
}: {
    database: string;
    wrappers: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [wrapper, setWrapper] = useState(wrappers.includes('postgres_fdw') ? 'postgres_fdw' : (wrappers[0] ?? ''));
    const [options, setOptions] = useState<Option[]>([
        { name: 'host', value: '' },
        { name: 'port', value: '5432' },
        { name: 'dbname', value: '' },
    ]);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', urls.foreignServers(database), { name: name.trim(), wrapper, payload: payload(options) }, onClose);
    };

    return (
        <Modal open onClose={onClose} title="Nuevo servidor externo">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Nombre" htmlFor="server-name" error={errors.name}>
                            <input
                                id="server-name"
                                className={inputClass}
                                value={name}
                                onChange={(event) => setName(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Envoltorio" htmlFor="server-wrapper" error={errors.wrapper}>
                            <select
                                id="server-wrapper"
                                className={inputClass}
                                value={wrapper}
                                onChange={(event) => setWrapper(event.target.value)}
                            >
                                {wrappers.map((candidate) => (
                                    <option key={candidate}>{candidate}</option>
                                ))}
                            </select>
                        </Field>
                    </div>
                    <OptionRows options={options} onChange={setOptions} />
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || name.trim() === '' || wrapper === ''}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}

export function MappingDialog({
    database,
    server,
    roles,
    onClose,
}: {
    database: string;
    server: string;
    roles: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [user, setUser] = useState('public');
    const [options, setOptions] = useState<Option[]>([
        { name: 'user', value: '' },
        { name: 'password', value: '' },
    ]);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send('post', urls.foreignMappings(database, server), { user, payload: payload(options) }, onClose);
    };

    return (
        <Modal open onClose={onClose} title={`Mapeo de usuario en ${server}`}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <Field label="Para el rol" htmlFor="mapping-user" error={errors.user}>
                        <select
                            id="mapping-user"
                            className={inputClass}
                            value={user}
                            onChange={(event) => setUser(event.target.value)}
                        >
                            <option value="public">Todos (PUBLIC)</option>
                            {roles.map((role) => (
                                <option key={role}>{role}</option>
                            ))}
                        </select>
                    </Field>
                    <OptionRows options={options} onChange={setOptions} />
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

export function ImportSchemaDialog({
    database,
    server,
    schemas,
    onClose,
}: {
    database: string;
    server: string;
    schemas: string[];
    onClose: () => void;
}) {
    const { send, errors, processing } = useVisit();
    const [remote, setRemote] = useState('public');
    const [local, setLocal] = useState(schemas.includes('public') ? 'public' : (schemas[0] ?? ''));
    const [only, setOnly] = useState('');

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.foreignImports(database, server),
            {
                remote: remote.trim(),
                local,
                only: only
                    .split(/[\n,]/)
                    .map((table) => table.trim())
                    .filter(Boolean),
            },
            onClose,
        );
    };

    return (
        <Modal open onClose={onClose} title={`Importar tablas de ${server}`}>
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    <div className="grid gap-4 sm:grid-cols-2">
                        <Field label="Esquema en el servidor externo" htmlFor="import-remote" error={errors.remote}>
                            <input
                                id="import-remote"
                                className={inputClass}
                                value={remote}
                                onChange={(event) => setRemote(event.target.value)}
                                maxLength={63}
                                autoFocus
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Crearlas en el esquema" htmlFor="import-local" error={errors.local}>
                            <select
                                id="import-local"
                                className={inputClass}
                                value={local}
                                onChange={(event) => setLocal(event.target.value)}
                            >
                                {schemas.map((schema) => (
                                    <option key={schema}>{schema}</option>
                                ))}
                            </select>
                        </Field>
                    </div>
                    <Field label="Solo estas tablas" htmlFor="import-only" hint="separadas por comas; vacío, todas">
                        <input
                            id="import-only"
                            className={inputClass}
                            value={only}
                            onChange={(event) => setOnly(event.target.value)}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || remote.trim() === '' || local === ''}>
                        {processing ? 'Importando…' : 'Importar'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
