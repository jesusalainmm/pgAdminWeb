import clsx from 'clsx';
import type { ButtonHTMLAttributes, ReactNode } from 'react';

export const inputClass =
    'w-full rounded border border-gray-300 bg-white px-3 py-2 text-sm text-gray-900 focus:border-blue-500 focus:outline-none disabled:opacity-60 dark:border-gray-600 dark:bg-gray-700 dark:text-white';

interface FieldProps {
    label: string;
    error?: string;
    hint?: string;
    htmlFor: string;
    className?: string;
    children: ReactNode;
}

export function Field({ label, error, hint, htmlFor, className, children }: FieldProps) {
    return (
        <div className={className}>
            <label htmlFor={htmlFor} className="mb-1 block text-xs font-medium text-gray-600 dark:text-gray-300">
                {label}
                {hint && <span className="ml-1 font-normal text-gray-400">{hint}</span>}
            </label>
            {children}
            {error && <p className="mt-1 text-xs text-red-600 dark:text-red-400">{error}</p>}
        </div>
    );
}

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
    variant?: 'primary' | 'secondary' | 'danger';
}

export function Button({ variant = 'primary', className, type = 'button', ...props }: ButtonProps) {
    return (
        <button
            type={type}
            className={clsx(
                'inline-flex items-center justify-center gap-2 rounded px-4 py-2 text-sm font-semibold transition disabled:opacity-60',
                variant === 'primary' && 'bg-blue-700 text-white hover:bg-blue-800',
                variant === 'secondary' &&
                    'border border-gray-300 bg-white text-gray-700 hover:bg-gray-50 dark:border-gray-600 dark:bg-gray-800 dark:text-gray-200 dark:hover:bg-gray-700',
                variant === 'danger' && 'bg-red-600 text-white hover:bg-red-700',
                className,
            )}
            {...props}
        />
    );
}

interface CheckboxProps {
    id: string;
    label: ReactNode;
    checked: boolean;
    onChange: (checked: boolean) => void;
    hint?: ReactNode;
    disabled?: boolean;
}

export function Checkbox({ id, label, checked, onChange, hint, disabled }: CheckboxProps) {
    return (
        <div className="flex items-start gap-2">
            <input
                id={id}
                type="checkbox"
                checked={checked}
                disabled={disabled}
                onChange={(event) => onChange(event.target.checked)}
                className="mt-0.5 size-4 shrink-0 rounded border-gray-300 text-blue-700 focus:ring-blue-500 dark:border-gray-600 dark:bg-gray-700"
            />
            <label htmlFor={id} className="text-sm">
                {label}
                {hint && <span className="block text-xs text-gray-500 dark:text-gray-400">{hint}</span>}
            </label>
        </div>
    );
}
