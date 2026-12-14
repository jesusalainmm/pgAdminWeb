import { useState, type FormEvent } from 'react';
import { urls } from '../../lib/navigation';
import { useVisit } from '../../lib/useVisit';
import { Button, Checkbox, Field, inputClass } from '../ui/form';
import Modal, { FormError, ModalBody, ModalFooter } from '../ui/Modal';

const SSL_MODES = ['disable', 'allow', 'prefer', 'require', 'verify-ca', 'verify-full'];

/** `CREATE SUBSCRIPTION`: the server that subscribes is the one that connects to the other. */
export default function SubscriptionDialog({ database, onClose }: { database: string; onClose: () => void }) {
    const { send, errors, processing } = useVisit();
    const [name, setName] = useState('');
    const [host, setHost] = useState('');
    const [port, setPort] = useState('5432');
    const [dbname, setDbname] = useState('');
    const [user, setUser] = useState('');
    const [password, setPassword] = useState('');
    const [sslMode, setSslMode] = useState('prefer');
    const [publications, setPublications] = useState('');
    const [connect, setConnect] = useState(true);
    const [copyData, setCopyData] = useState(true);
    const [enabled, setEnabled] = useState(true);

    const names = publications
        .split(/[\n,]/)
        .map((item) => item.trim())
        .filter(Boolean);
    const usable =
        [name, host, dbname, user].every((value) => value.trim() !== '') &&
        Number(port) >= 1 &&
        Number(port) <= 65535 &&
        names.length > 0;

    const submit = (event: FormEvent) => {
        event.preventDefault();
        send(
            'post',
            urls.subscriptions(database),
            {
                // One text, so that the server receives the password exactly as typed.
                payload: JSON.stringify({
                    name,
                    host,
                    port: Number(port),
                    dbname,
                    user,
                    password,
                    ssl_mode: sslMode,
                    publications: names,
                    connect,
                    copy_data: copyData,
                    enabled,
                }),
            },
            onClose,
        );
    };

    const text = (id: string, label: string, value: string, set: (value: string) => void, hint?: string) => (
        <Field label={label} htmlFor={id} hint={hint}>
            <input
                id={id}
                className={inputClass}
                value={value}
                onChange={(event) => set(event.target.value)}
                autoComplete="off"
                spellCheck={false}
            />
        </Field>
    );

    return (
        <Modal open onClose={onClose} title="Nueva suscripción">
            <form onSubmit={submit} className="flex min-h-0 flex-1 flex-col">
                <ModalBody>
                    <FormError message={errors.form} />
                    {text('subscription-name', 'Nombre', name, setName)}
                    <div className="grid gap-4 sm:grid-cols-2">
                        {text('subscription-host', 'Servidor de origen', host, setHost, 'visto desde este PostgreSQL')}
                        {text('subscription-port', 'Puerto', port, setPort)}
                        {text('subscription-dbname', 'Base de datos', dbname, setDbname)}
                        {text('subscription-user', 'Usuario', user, setUser, 'con permiso de replicación')}
                        <Field label="Contraseña" htmlFor="subscription-password">
                            <input
                                id="subscription-password"
                                type="password"
                                className={inputClass}
                                value={password}
                                onChange={(event) => setPassword(event.target.value)}
                                autoComplete="new-password"
                            />
                        </Field>
                        <Field label="SSL" htmlFor="subscription-ssl">
                            <select
                                id="subscription-ssl"
                                className={inputClass}
                                value={sslMode}
                                onChange={(event) => setSslMode(event.target.value)}
                            >
                                {SSL_MODES.map((mode) => (
                                    <option key={mode}>{mode}</option>
                                ))}
                            </select>
                        </Field>
                    </div>
                    <p className="text-xs text-gray-500 dark:text-gray-400">
                        PostgreSQL guarda la contraseña en su catálogo, donde solo los superusuarios la leen.
                    </p>
                    {text(
                        'subscription-publications',
                        'Publicaciones',
                        publications,
                        setPublications,
                        'separadas por comas',
                    )}
                    <Checkbox
                        id="subscription-connect"
                        label="Conectar ahora"
                        hint="Sin esto no se crea la ranura en el origen ni se copian datos, y queda desactivada."
                        checked={connect}
                        onChange={setConnect}
                    />
                    <Checkbox
                        id="subscription-copy"
                        label="Copiar las filas que ya existen"
                        checked={connect && copyData}
                        disabled={!connect}
                        onChange={setCopyData}
                    />
                    <Checkbox
                        id="subscription-enabled"
                        label="Activada"
                        checked={connect && enabled}
                        disabled={!connect}
                        onChange={setEnabled}
                    />
                </ModalBody>
                <ModalFooter>
                    <Button variant="secondary" onClick={onClose}>
                        Cancelar
                    </Button>
                    <Button type="submit" disabled={processing || !usable}>
                        {processing ? 'Creando…' : 'Crear'}
                    </Button>
                </ModalFooter>
            </form>
        </Modal>
    );
}
