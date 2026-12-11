import { faDatabase } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';
import ThemeToggle from '../../components/layout/ThemeToggle';
import { Button, Field, inputClass } from '../../components/ui/form';
import { SSL_MODES } from '../../types';

interface Props {
    defaultHost: string;
    defaultPort: number;
    hostLocked: boolean;
}

export default function Login({ defaultHost, defaultPort, hostLocked }: Props) {
    const toast = usePage().flash.toast;
    const { data, setData, post, processing, errors } = useForm({
        host: defaultHost,
        port: defaultPort,
        username: '',
        password: '',
        dbname: '',
        ssl_mode: 'prefer',
    });

    const submit = (event: FormEvent) => {
        event.preventDefault();
        post('/login');
    };

    return (
        <div className="relative flex min-h-dvh items-center justify-center bg-gray-100 p-4 dark:bg-gray-900">
            <Head title="Iniciar sesión" />
            <ThemeToggle className="absolute top-3 right-3" />
            <div className="w-full max-w-md rounded-lg bg-white p-6 shadow sm:p-8 dark:bg-gray-800">
                <h1 className="mb-1 flex items-center gap-2 text-2xl font-bold text-blue-700 dark:text-blue-400">
                    <FontAwesomeIcon icon={faDatabase} />
                    PostgreAdmin
                </h1>
                <p className="mb-6 text-sm text-gray-500 dark:text-gray-400">Conecta a tu servidor PostgreSQL</p>

                {toast?.kind === 'error' && (
                    <div
                        role="alert"
                        className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm text-red-700 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                    >
                        {toast.message}
                    </div>
                )}

                <form onSubmit={submit} className="space-y-4">
                    <div className="flex gap-3">
                        <Field label="Host" htmlFor="host" error={errors.host} className="flex-1">
                            <input
                                id="host"
                                className={inputClass}
                                value={data.host}
                                onChange={(event) => setData('host', event.target.value)}
                                readOnly={hostLocked}
                                autoComplete="off"
                            />
                        </Field>
                        <Field label="Puerto" htmlFor="port" error={errors.port} className="w-24">
                            <input
                                id="port"
                                type="number"
                                min={1}
                                max={65535}
                                className={inputClass}
                                value={data.port}
                                onChange={(event) => setData('port', Number(event.target.value))}
                            />
                        </Field>
                    </div>

                    <Field label="Usuario" htmlFor="username" error={errors.username}>
                        <input
                            id="username"
                            className={inputClass}
                            value={data.username}
                            onChange={(event) => setData('username', event.target.value)}
                            autoComplete="username"
                            autoFocus
                        />
                    </Field>

                    <Field label="Contraseña" htmlFor="password" error={errors.password}>
                        <input
                            id="password"
                            type="password"
                            className={inputClass}
                            value={data.password}
                            onChange={(event) => setData('password', event.target.value)}
                            autoComplete="current-password"
                        />
                    </Field>

                    <details className="text-sm">
                        <summary className="cursor-pointer text-gray-600 dark:text-gray-300">
                            Opciones avanzadas
                        </summary>
                        <div className="mt-3 space-y-4">
                            <Field label="Base de datos" hint="(opcional)" htmlFor="dbname" error={errors.dbname}>
                                <input
                                    id="dbname"
                                    className={inputClass}
                                    placeholder="La primera a la que pueda entrar"
                                    value={data.dbname}
                                    onChange={(event) => setData('dbname', event.target.value)}
                                />
                            </Field>
                            <Field label="Modo SSL" htmlFor="ssl_mode" error={errors.ssl_mode}>
                                <select
                                    id="ssl_mode"
                                    className={inputClass}
                                    value={data.ssl_mode}
                                    onChange={(event) => setData('ssl_mode', event.target.value)}
                                >
                                    {SSL_MODES.map((mode) => (
                                        <option key={mode} value={mode}>
                                            {mode}
                                        </option>
                                    ))}
                                </select>
                            </Field>
                        </div>
                    </details>

                    <Button type="submit" disabled={processing} className="w-full">
                        {processing ? 'Conectando…' : 'Conectar'}
                    </Button>
                </form>
            </div>
        </div>
    );
}
