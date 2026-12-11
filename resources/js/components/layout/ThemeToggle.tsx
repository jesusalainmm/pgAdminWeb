import {
    faCheck,
    faCircleHalfStroke,
    faDesktop,
    faMoon,
    faSun,
    type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Menu, MenuButton, MenuItem, MenuItems } from '@headlessui/react';
import clsx from 'clsx';
import { useAppearance, type Appearance } from '../../lib/appearance';

const OPTIONS: { value: Appearance; label: string; icon: IconDefinition }[] = [
    { value: 'light', label: 'Claro', icon: faSun },
    { value: 'dark', label: 'Oscuro', icon: faMoon },
    { value: 'system', label: 'Sistema', icon: faDesktop },
];

/** Light, dark or follow the system. `onBar` styles the button for the blue header. */
export default function ThemeToggle({ onBar = false, className }: { onBar?: boolean; className?: string }) {
    const [appearance, setAppearance] = useAppearance();
    const current = OPTIONS.find((option) => option.value === appearance) ?? OPTIONS[2];

    return (
        <Menu as="div" className={clsx('relative', className)}>
            <MenuButton
                aria-label={`Tema: ${current.label}`}
                title={`Tema: ${current.label}`}
                className={clsx(
                    'flex size-9 items-center justify-center rounded transition',
                    onBar
                        ? 'text-white hover:bg-white/15 data-open:bg-white/15'
                        : 'text-gray-600 hover:bg-gray-200 data-open:bg-gray-200 dark:text-gray-300 dark:hover:bg-gray-700 dark:data-open:bg-gray-700',
                )}
            >
                <FontAwesomeIcon icon={appearance === 'system' ? faCircleHalfStroke : current.icon} />
            </MenuButton>

            <MenuItems
                anchor="bottom end"
                className="z-50 mt-1 w-40 rounded-md border border-gray-200 bg-white py-1 text-sm shadow-lg focus:outline-none dark:border-gray-700 dark:bg-gray-800"
            >
                {OPTIONS.map((option) => (
                    <MenuItem key={option.value}>
                        <button
                            type="button"
                            onClick={() => setAppearance(option.value)}
                            className="flex w-full items-center gap-2 px-3 py-2 text-left text-gray-800 data-focus:bg-gray-100 dark:text-gray-100 dark:data-focus:bg-gray-700"
                        >
                            <FontAwesomeIcon icon={option.icon} className="w-4 text-gray-500 dark:text-gray-400" />
                            <span className="flex-1">{option.label}</span>
                            {option.value === appearance && (
                                <FontAwesomeIcon icon={faCheck} className="text-blue-600 dark:text-blue-400" />
                            )}
                        </button>
                    </MenuItem>
                ))}
            </MenuItems>
        </Menu>
    );
}
