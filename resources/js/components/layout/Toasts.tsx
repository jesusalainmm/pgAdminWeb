import { faCircleCheck, faCircleExclamation, faXmark } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { usePage } from '@inertiajs/react';
import clsx from 'clsx';
import { useEffect, useState } from 'react';
import type { Toast } from '../../types';

/** The message a handler flashed with `toast::success` or `toast::error`, until it times out or is dismissed. */
export default function Toasts() {
    const flashed = usePage().flash.toast;
    const [dismissed, setDismissed] = useState<Toast | undefined>();
    const error = flashed?.kind === 'error';

    useEffect(() => {
        if (!flashed) {
            return;
        }

        const timer = setTimeout(() => setDismissed(flashed), error ? 12000 : 6000);

        return () => clearTimeout(timer);
    }, [flashed, error]);

    const visible = flashed && dismissed !== flashed ? flashed : null;

    return (
        // The live region is always in the page: one that appears together with its text is often not announced.
        <div
            aria-live={error ? 'assertive' : 'polite'}
            className="pointer-events-none fixed inset-x-3 bottom-3 z-50 flex justify-end sm:inset-x-auto sm:right-4 sm:bottom-4"
        >
            {visible && (
                <div
                    role={error ? 'alert' : 'status'}
                    className={clsx(
                        'pointer-events-auto flex w-full max-w-sm items-start gap-3 rounded-md border px-4 py-3 text-sm shadow-lg',
                        error
                            ? 'border-red-300 bg-red-50 text-red-900 dark:border-red-800 dark:bg-red-950 dark:text-red-100'
                            : 'border-green-300 bg-green-50 text-green-900 dark:border-green-800 dark:bg-green-950 dark:text-green-100',
                    )}
                >
                    <FontAwesomeIcon icon={error ? faCircleExclamation : faCircleCheck} className="mt-0.5" />
                    <p className="min-w-0 flex-1 break-words">{visible.message}</p>
                    <button
                        type="button"
                        onClick={() => setDismissed(visible)}
                        aria-label="Cerrar aviso"
                        className="-m-1 flex size-7 shrink-0 items-center justify-center rounded opacity-70 hover:opacity-100"
                    >
                        <FontAwesomeIcon icon={faXmark} />
                    </button>
                </div>
            )}
        </div>
    );
}
