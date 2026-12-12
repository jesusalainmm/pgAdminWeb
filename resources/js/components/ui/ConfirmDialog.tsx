import { Dialog, DialogBackdrop, DialogPanel, DialogTitle } from '@headlessui/react';
import { useState, type ReactNode } from 'react';
import { Button, inputClass } from './form';

interface Props {
    open: boolean;
    title: string;
    confirmLabel: string;
    onConfirm: () => void;
    onClose: () => void;
    children: ReactNode;
    /** Makes the person type this text before the button works, for what can't be undone. */
    requireText?: string;
    /** Why the server refused, shown inside the dialog. */
    error?: string;
    busy?: boolean;
    /** The button's colour: red unless what it does is harmless. */
    tone?: 'danger' | 'primary';
}

function Body({ requireText, ...props }: Omit<Props, 'open'>) {
    const [typed, setTyped] = useState('');
    const blocked = requireText !== undefined && typed !== requireText;

    return (
        <>
            <DialogTitle className="mb-2 text-lg font-semibold">{props.title}</DialogTitle>
            <div className="mb-4 space-y-3 text-sm text-gray-600 dark:text-gray-300">{props.children}</div>

            {requireText !== undefined && (
                <div className="mb-4">
                    <label
                        htmlFor="confirm-text"
                        className="mb-1 block text-xs font-medium text-gray-600 dark:text-gray-300"
                    >
                        Para confirmar, escribe <strong className="font-mono break-all">{requireText}</strong>
                    </label>
                    <input
                        id="confirm-text"
                        className={inputClass}
                        value={typed}
                        onChange={(event) => setTyped(event.target.value)}
                        autoComplete="off"
                        autoFocus
                    />
                </div>
            )}

            {props.error && (
                <p
                    role="alert"
                    className="mb-4 rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
                >
                    {props.error}
                </p>
            )}

            <div className="flex justify-end gap-2">
                <Button variant="secondary" onClick={props.onClose}>
                    Cancelar
                </Button>
                <Button variant={props.tone ?? 'danger'} onClick={props.onConfirm} disabled={blocked || props.busy}>
                    {props.busy ? 'Trabajando…' : props.confirmLabel}
                </Button>
            </div>
        </>
    );
}

/** Asks before a destructive action, as the project's rules require. */
export default function ConfirmDialog({ open, ...props }: Props) {
    return (
        <Dialog open={open} onClose={props.onClose} className="relative z-40">
            <DialogBackdrop className="fixed inset-0 bg-black/40" />
            <div className="fixed inset-0 flex items-center justify-center p-4">
                <DialogPanel className="w-full max-w-md rounded-lg bg-white p-6 shadow-xl dark:bg-gray-800">
                    {/* Remounted on every opening, so the typed text never carries over. */}
                    {open && <Body {...props} />}
                </DialogPanel>
            </div>
        </Dialog>
    );
}
