import {
    Dialog,
    DialogBackdrop,
    DialogPanel,
    DialogTitle,
    Tab,
    TabGroup,
    TabList,
    TabPanel,
    TabPanels,
} from '@headlessui/react';
import { router, useHttp } from '@inertiajs/react';
import clsx from 'clsx';
import { useState, type FormEvent } from 'react';
import { SSL_MODES, type ProfileSummary, type SshAuth } from '../../types';
import { Button, Field, inputClass } from '../ui/form';
import SshFields from './SshFields';

interface Props {
    /** The profile being edited, or null to create one. */
    profile: ProfileSummary | null;
    onClose: () => void;
}

interface TestResult {
    ok: boolean;
    message: string;
    version: string | null;
    ssl: boolean | null;
    elapsedMs: number;
}

const ADVANCED = ['connect_timeout', 'statement_timeout_ms', 'application_name', 'search_path'];

/** The tab that holds the field, so that an error is never left on a tab nobody is looking at. */
function tabOf(field: string): string {
    if (field.startsWith('ssh')) {
        return 'SSH';
    }

    if (field.startsWith('ssl')) {
        return 'SSL';
    }

    return ADVANCED.includes(field) ? 'Avanzado' : 'General';
}

export default function ConnectionDialog({ profile, onClose }: Props) {
    const editing = profile !== null;
    const http = useHttp({
        id: profile?.id ?? null,
        name: profile?.name ?? '',
        folder: profile?.folder ?? '',
        color: profile?.color ?? '',
        host: profile?.host ?? '127.0.0.1',
        port: profile?.port ?? 5432,
        username: profile?.username ?? 'postgres',
        password: '',
        clear_password: false,
        dbname: profile?.dbname ?? '',
        ssl_mode: profile?.sslMode ?? 'prefer',
        ssl_ca: profile?.sslCa ?? '',
        ssl_cert: profile?.sslCert ?? '',
        ssl_key: '',
        clear_ssl_key: false,
        connect_timeout: profile?.connectTimeout ?? 5,
        application_name: profile?.applicationName ?? '',
        search_path: profile?.searchPath ?? '',
        statement_timeout_ms: profile?.statementTimeoutMs ?? ('' as number | ''),
        read_only: profile?.readOnly ?? false,
        ssh: (profile?.sshHost ?? null) !== null,
        ssh_host: profile?.sshHost ?? '',
        ssh_port: profile?.sshPort ?? 22,
        ssh_user: profile?.sshUser ?? '',
        ssh_auth: (profile?.sshAuth ?? 'password') as SshAuth,
        ssh_password: '',
        ssh_key: '',
        ssh_key_passphrase: '',
        ssh_host_key: profile?.sshHostKey ?? '',
    });
    const { data, setData } = http;
    const [saveErrors, setSaveErrors] = useState<Record<string, string>>({});
    const [saving, setSaving] = useState(false);
    const [result, setResult] = useState<TestResult | null>(null);
    const [tab, setTab] = useState(0);
    const errors: Record<string, string> = { ...(http.errors as Record<string, string>), ...saveErrors };
    const tabs = ['General', ...(data.ssh ? ['SSH'] : []), 'SSL', 'Avanzado'];

    const reveal = (received: Record<string, string>) => {
        const wanted = Object.keys(received).map((field) => tabs.indexOf(tabOf(field)));

        if (wanted.length > 0 && !wanted.includes(tab)) {
            setTab(Math.max(wanted[0], 0));
        }
    };

    const test = () => {
        setResult(null);
        void http.post('/connection-tests', {
            onSuccess: (response) => setResult(response as TestResult),
            onError: (received) => reveal(received as Record<string, string>),
            onHttpException: () =>
                setResult({
                    ok: false,
                    message: 'No se pudo probar la conexión.',
                    version: null,
                    ssl: null,
                    elapsedMs: 0,
                }),
        });
    };

    const save = (event: FormEvent) => {
        event.preventDefault();
        setSaving(true);

        const options = {
            preserveScroll: true,
            onSuccess: onClose,
            onError: (received: Record<string, string>) => {
                setSaveErrors(received);
                reveal(received);
            },
            onFinish: () => setSaving(false),
        };

        if (editing) {
            router.put(`/connections/${profile.id}`, data, options);
        } else {
            router.post('/connections', data, options);
        }
    };

    const change = (changes: Partial<typeof data>) => {
        setSaveErrors({});
        setData((current) => ({ ...current, ...changes }));
    };

    const set = <K extends keyof typeof data>(key: K, value: (typeof data)[K]) => change({ [key]: value });

    return (
        <Dialog open onClose={onClose} className="relative z-40">
            <DialogBackdrop className="fixed inset-0 bg-black/40" />
            <div className="fixed inset-0 flex items-center justify-center overflow-y-auto p-4">
                <DialogPanel className="max-h-full w-full max-w-2xl overflow-y-auto rounded-lg bg-white p-6 shadow-xl dark:bg-gray-800">
                    <DialogTitle className="mb-4 text-lg font-semibold">
                        {editing ? 'Editar conexión' : 'Nueva conexión'}
                    </DialogTitle>

                    <form onSubmit={save}>
                        <TabGroup selectedIndex={tab} onChange={setTab}>
                            <TabList className="mb-4 flex gap-1 border-b border-gray-200 dark:border-gray-700">
                                {tabs.map((name) => (
                                    <Tab
                                        key={name}
                                        className={({ selected }) =>
                                            clsx(
                                                '-mb-px border-b-2 px-4 py-2 text-sm focus:outline-none',
                                                selected
                                                    ? 'border-blue-600 font-semibold text-blue-700 dark:text-blue-400'
                                                    : 'border-transparent text-gray-500 hover:text-gray-700',
                                            )
                                        }
                                    >
                                        {name}
                                        {Object.keys(errors).some((field) => tabOf(field) === name) && (
                                            <span className="ml-1 text-red-600" aria-label="con errores">
                                                •
                                            </span>
                                        )}
                                    </Tab>
                                ))}
                            </TabList>

                            <TabPanels>
                                <TabPanel className="space-y-4">
                                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                                        <Field
                                            label="Nombre"
                                            htmlFor="name"
                                            error={errors.name}
                                            className="sm:col-span-2"
                                        >
                                            <input
                                                id="name"
                                                className={inputClass}
                                                value={data.name}
                                                onChange={(e) => set('name', e.target.value)}
                                                autoFocus
                                            />
                                        </Field>
                                        <Field label="Color" hint="(etiqueta)" htmlFor="color" error={errors.color}>
                                            <input
                                                id="color"
                                                type="color"
                                                className={clsx(inputClass, 'h-[38px] p-1')}
                                                value={data.color || '#1d4ed8'}
                                                onChange={(e) => set('color', e.target.value)}
                                            />
                                        </Field>
                                    </div>

                                    <Field label="Carpeta" hint="(opcional)" htmlFor="folder" error={errors.folder}>
                                        <input
                                            id="folder"
                                            className={inputClass}
                                            value={data.folder}
                                            onChange={(e) => set('folder', e.target.value)}
                                        />
                                    </Field>

                                    <Field label="Método" htmlFor="method">
                                        <select
                                            id="method"
                                            className={inputClass}
                                            value={data.ssh ? 'ssh' : 'tcp'}
                                            onChange={(e) => set('ssh', e.target.value === 'ssh')}
                                        >
                                            <option value="tcp">TCP/IP</option>
                                            <option value="ssh">TCP/IP sobre SSH</option>
                                        </select>
                                    </Field>

                                    <div className="grid grid-cols-3 gap-4">
                                        <Field
                                            label="Host"
                                            hint={data.ssh ? '(visto desde el servidor SSH)' : undefined}
                                            htmlFor="host"
                                            error={errors.host}
                                            className="col-span-2"
                                        >
                                            <input
                                                id="host"
                                                className={inputClass}
                                                value={data.host}
                                                onChange={(e) => set('host', e.target.value)}
                                            />
                                        </Field>
                                        <Field label="Puerto" htmlFor="port" error={errors.port}>
                                            <input
                                                id="port"
                                                type="number"
                                                min={1}
                                                max={65535}
                                                className={inputClass}
                                                value={data.port}
                                                onChange={(e) => set('port', Number(e.target.value))}
                                            />
                                        </Field>
                                    </div>

                                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                                        <Field label="Usuario" htmlFor="username" error={errors.username}>
                                            <input
                                                id="username"
                                                className={inputClass}
                                                value={data.username}
                                                onChange={(e) => set('username', e.target.value)}
                                                autoComplete="off"
                                            />
                                        </Field>
                                        <Field
                                            label="Base de datos"
                                            hint="(opcional)"
                                            htmlFor="dbname"
                                            error={errors.dbname}
                                        >
                                            <input
                                                id="dbname"
                                                className={inputClass}
                                                placeholder="La primera a la que pueda entrar"
                                                value={data.dbname}
                                                onChange={(e) => set('dbname', e.target.value)}
                                            />
                                        </Field>
                                    </div>

                                    <Field label="Contraseña" htmlFor="password" error={errors.password}>
                                        <input
                                            id="password"
                                            type="password"
                                            className={inputClass}
                                            value={data.password}
                                            onChange={(e) => set('password', e.target.value)}
                                            disabled={data.clear_password}
                                            placeholder={
                                                profile?.hasPassword && !data.clear_password
                                                    ? '•••••• guardada (en blanco la conserva)'
                                                    : ''
                                            }
                                            autoComplete="new-password"
                                        />
                                    </Field>
                                    <label className="flex items-center gap-2 text-sm">
                                        <input
                                            type="checkbox"
                                            checked={data.clear_password}
                                            onChange={(e) => set('clear_password', e.target.checked)}
                                        />
                                        Pedir la contraseña cada vez que se abra esta conexión
                                    </label>
                                </TabPanel>

                                {data.ssh && (
                                    <TabPanel className="space-y-4">
                                        <SshFields values={data} onChange={change} errors={errors} saved={profile} />
                                    </TabPanel>
                                )}

                                <TabPanel className="space-y-4">
                                    {data.ssh && (
                                        <p className="text-xs text-gray-500 dark:text-gray-400">
                                            El túnel SSH ya cifra el tramo hasta el servidor SSH. El modo SSL protege
                                            además el resto del camino, y el certificado se compara con el «Host» de
                                            PostgreSQL.
                                        </p>
                                    )}
                                    <Field label="Modo SSL" htmlFor="ssl_mode" error={errors.ssl_mode}>
                                        <select
                                            id="ssl_mode"
                                            className={inputClass}
                                            value={data.ssl_mode}
                                            onChange={(e) => set('ssl_mode', e.target.value as typeof data.ssl_mode)}
                                        >
                                            {SSL_MODES.map((mode) => (
                                                <option key={mode} value={mode}>
                                                    {mode}
                                                </option>
                                            ))}
                                        </select>
                                    </Field>
                                    <Field
                                        label="Certificado de la CA"
                                        hint="(PEM)"
                                        htmlFor="ssl_ca"
                                        error={errors.ssl_ca}
                                    >
                                        <textarea
                                            id="ssl_ca"
                                            rows={4}
                                            className={clsx(inputClass, 'font-mono text-xs')}
                                            value={data.ssl_ca}
                                            onChange={(e) => set('ssl_ca', e.target.value)}
                                        />
                                    </Field>
                                    <Field
                                        label="Certificado de cliente"
                                        hint="(PEM, opcional)"
                                        htmlFor="ssl_cert"
                                        error={errors.ssl_cert}
                                    >
                                        <textarea
                                            id="ssl_cert"
                                            rows={4}
                                            className={clsx(inputClass, 'font-mono text-xs')}
                                            value={data.ssl_cert}
                                            onChange={(e) => set('ssl_cert', e.target.value)}
                                        />
                                    </Field>
                                    <Field
                                        label="Clave de cliente"
                                        hint="(PEM, se guarda cifrada)"
                                        htmlFor="ssl_key"
                                        error={errors.ssl_key}
                                    >
                                        <textarea
                                            id="ssl_key"
                                            rows={4}
                                            className={clsx(inputClass, 'font-mono text-xs')}
                                            value={data.ssl_key}
                                            onChange={(e) => set('ssl_key', e.target.value)}
                                            disabled={data.clear_ssl_key}
                                            placeholder={
                                                profile?.hasSslKey && !data.clear_ssl_key
                                                    ? 'Guardada (en blanco la conserva)'
                                                    : ''
                                            }
                                        />
                                    </Field>
                                    {profile?.hasSslKey && (
                                        <label className="flex items-center gap-2 text-sm">
                                            <input
                                                type="checkbox"
                                                checked={data.clear_ssl_key}
                                                onChange={(e) => set('clear_ssl_key', e.target.checked)}
                                            />
                                            Quitar la clave de cliente guardada
                                        </label>
                                    )}
                                </TabPanel>

                                <TabPanel className="space-y-4">
                                    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                                        <Field
                                            label="Tiempo de conexión"
                                            hint="(segundos)"
                                            htmlFor="connect_timeout"
                                            error={errors.connect_timeout}
                                        >
                                            <input
                                                id="connect_timeout"
                                                type="number"
                                                min={1}
                                                max={60}
                                                className={inputClass}
                                                value={data.connect_timeout}
                                                onChange={(e) => set('connect_timeout', Number(e.target.value))}
                                            />
                                        </Field>
                                        <Field
                                            label="statement_timeout"
                                            hint="(ms, vacío = sin límite)"
                                            htmlFor="statement_timeout_ms"
                                            error={errors.statement_timeout_ms}
                                        >
                                            <input
                                                id="statement_timeout_ms"
                                                type="number"
                                                min={0}
                                                className={inputClass}
                                                value={data.statement_timeout_ms}
                                                onChange={(e) =>
                                                    set(
                                                        'statement_timeout_ms',
                                                        e.target.value === '' ? '' : Number(e.target.value),
                                                    )
                                                }
                                            />
                                        </Field>
                                    </div>
                                    <Field
                                        label="Nombre de aplicación"
                                        htmlFor="application_name"
                                        error={errors.application_name}
                                    >
                                        <input
                                            id="application_name"
                                            className={inputClass}
                                            placeholder="PostgreAdmin"
                                            value={data.application_name}
                                            onChange={(e) => set('application_name', e.target.value)}
                                        />
                                    </Field>
                                    <Field label="search_path" htmlFor="search_path" error={errors.search_path}>
                                        <input
                                            id="search_path"
                                            className={inputClass}
                                            placeholder="public"
                                            value={data.search_path}
                                            onChange={(e) => set('search_path', e.target.value)}
                                        />
                                    </Field>
                                    <label className="flex items-center gap-2 text-sm">
                                        <input
                                            type="checkbox"
                                            checked={data.read_only}
                                            onChange={(e) => set('read_only', e.target.checked)}
                                        />
                                        Solo lectura (default_transaction_read_only)
                                    </label>
                                </TabPanel>
                            </TabPanels>
                        </TabGroup>

                        {result && (
                            <p
                                role="status"
                                className={clsx(
                                    'mt-4 rounded border p-3 text-sm',
                                    result.ok
                                        ? 'border-green-300 bg-green-50 text-green-800'
                                        : 'border-red-300 bg-red-50 text-red-800',
                                )}
                            >
                                {result.message}
                                {result.ok &&
                                    ` PostgreSQL ${result.version}${result.ssl ? ', cifrada' : ''}, ${result.elapsedMs} ms.`}
                            </p>
                        )}

                        <div className="mt-6 flex flex-wrap justify-between gap-2">
                            <Button variant="secondary" onClick={test} disabled={http.processing}>
                                {http.processing ? 'Probando…' : 'Probar conexión'}
                            </Button>
                            <div className="flex gap-2">
                                <Button variant="secondary" onClick={onClose}>
                                    Cancelar
                                </Button>
                                <Button type="submit" disabled={saving}>
                                    {saving ? 'Guardando…' : 'Guardar'}
                                </Button>
                            </div>
                        </div>
                    </form>
                </DialogPanel>
            </div>
        </Dialog>
    );
}
