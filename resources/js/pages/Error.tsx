import { Head, Link, usePage } from '@inertiajs/react';
import { Button } from '../components/ui/form';
import ThemeToggle from '../components/layout/ThemeToggle';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

const TITLES: Record<number, string> = {
    403: 'Acceso denegado',
    404: 'No encontrado',
    409: 'La conexión cambió',
    419: 'La página caducó',
    429: 'Demasiados intentos',
    500: 'Error del servidor',
    503: 'Servicio no disponible',
};

/** What the server says by default is the English reason phrase; the page explains it in Spanish. */
const HINTS: Record<number, string> = {
    403: 'No tienes permiso para ver esta página.',
    404: 'La página o el objeto que buscas no existe, o ya no está disponible.',
    409: 'La conexión cambió en otra pestaña. Recarga la página.',
    419: 'La sesión de la página caducó. Recárgala e inténtalo de nuevo.',
    429: 'Has hecho demasiadas peticiones. Espera un momento antes de reintentar.',
    500: 'Ocurrió un error inesperado en el servidor.',
    503: 'No se pudo hablar con el servidor PostgreSQL. Inténtalo de nuevo en un momento.',
};

const REASON_PHRASES = new Set([
    'Forbidden',
    'Not Found',
    'Conflict',
    'Page Expired',
    'Too Many Requests',
    'Internal Server Error',
    'Service Unavailable',
]);

/** Statuses where trying the same page again can work. */
const RELOADABLE = new Set([409, 419, 503]);

export default function Error({ error }: Props) {
    const signedIn = !!usePage().props.connection;
    const title = TITLES[error.status] ?? 'Algo salió mal';
    const message = REASON_PHRASES.has(error.message) ? (HINTS[error.status] ?? error.message) : error.message;

    const body = (
        <div className="w-full max-w-md text-center">
            <Head title={title} />
            <p className="text-5xl font-bold text-blue-700 tabular-nums dark:text-blue-400">{error.status}</p>
            <h1 className="mt-2 text-xl font-semibold">{title}</h1>
            <p className="mt-2 text-sm break-words text-gray-600 dark:text-gray-300">{message}</p>
            <div className="mt-6 flex flex-wrap justify-center gap-2">
                <Button variant="secondary" onClick={() => window.history.back()}>
                    Volver
                </Button>
                {RELOADABLE.has(error.status) && <Button onClick={() => window.location.reload()}>Recargar</Button>}
                <Link
                    href={signedIn ? '/' : '/login'}
                    className="inline-flex items-center justify-center rounded bg-blue-700 px-4 py-2 text-sm font-semibold text-white hover:bg-blue-800"
                >
                    {signedIn ? 'Ir al inicio' : 'Iniciar sesión'}
                </Link>
            </div>
        </div>
    );

    // Inside the shell the error takes the place of the page; alone it takes the whole screen.
    return signedIn ? (
        <div className="flex justify-center py-10">{body}</div>
    ) : (
        <div className="relative flex min-h-dvh items-center justify-center bg-gray-50 p-6 dark:bg-gray-900">
            <ThemeToggle className="absolute top-3 right-3" />
            {body}
        </div>
    );
}
