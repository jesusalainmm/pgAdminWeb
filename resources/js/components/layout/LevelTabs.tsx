import { faEllipsis } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Menu, MenuButton, MenuItem, MenuItems } from '@headlessui/react';
import { Link, usePage } from '@inertiajs/react';
import clsx from 'clsx';
import { useLayoutEffect, useRef, useState } from 'react';
import { pageEntry, TABS, type TabDef } from '../../lib/navigation';
import type { Nav } from '../../types';

const SOON = 'Disponible en una próxima fase';

const tabClass = (active: boolean, available: boolean) =>
    clsx(
        'flex shrink-0 items-center gap-2 border-b-2 px-3 py-2.5 text-sm whitespace-nowrap',
        active
            ? 'border-blue-600 font-medium text-blue-700 dark:border-blue-400 dark:text-blue-300'
            : available
              ? 'border-transparent text-gray-700 hover:border-gray-300 hover:text-gray-900 dark:text-gray-300 dark:hover:border-gray-600 dark:hover:text-white'
              : 'cursor-not-allowed border-transparent text-gray-400 dark:text-gray-600',
    );

/** Room kept for the "Más" button, in px. */
const MORE_WIDTH = 84;

function Tabs({ tabs, active, nav }: { tabs: TabDef[]; active: string; nav: Nav }) {
    const container = useRef<HTMLDivElement>(null);
    const measurer = useRef<HTMLDivElement>(null);
    const [fit, setFit] = useState(tabs.length);

    // phpMyAdmin's menu_resizer: the tabs that do not fit move into a "Más" menu.
    useLayoutEffect(() => {
        const box = container.current;
        const ruler = measurer.current;

        if (!box || !ruler) {
            return;
        }

        const measure = () => {
            const widths = Array.from(ruler.children, (child) => (child as HTMLElement).offsetWidth);
            const available = box.clientWidth;

            if (widths.reduce((sum, width) => sum + width, 0) <= available) {
                setFit(widths.length);

                return;
            }

            let used = MORE_WIDTH;
            let count = 0;

            for (const width of widths) {
                if (used + width > available) {
                    break;
                }

                used += width;
                count++;
            }

            setFit(Math.max(1, count));
        };

        measure();

        const observer = new ResizeObserver(measure);

        observer.observe(box);

        return () => observer.disconnect();
    }, [tabs]);

    const visible = tabs.slice(0, fit);
    const hidden = tabs.slice(fit);

    return (
        <div ref={container} className="relative flex border-b border-gray-200 px-2 sm:px-4 dark:border-gray-700">
            <div
                ref={measurer}
                aria-hidden
                className="pointer-events-none invisible absolute top-0 left-0 flex h-0 overflow-hidden"
            >
                {tabs.map((tab) => (
                    <span key={tab.id} className={tabClass(false, true)}>
                        <FontAwesomeIcon icon={tab.icon} className="size-3.5" />
                        {tab.label}
                    </span>
                ))}
            </div>

            <ul className="flex min-w-0">
                {visible.map((tab) => (
                    <li key={tab.id} className="flex">
                        {tab.href ? (
                            <Link
                                href={tab.href(nav)}
                                aria-current={tab.id === active ? 'page' : undefined}
                                className={tabClass(tab.id === active, true)}
                            >
                                <FontAwesomeIcon icon={tab.icon} className="size-3.5" />
                                {tab.label}
                            </Link>
                        ) : (
                            <span aria-disabled="true" title={SOON} className={tabClass(false, false)}>
                                <FontAwesomeIcon icon={tab.icon} className="size-3.5" />
                                {tab.label}
                            </span>
                        )}
                    </li>
                ))}
            </ul>

            {hidden.length > 0 && (
                <Menu as="div" className="relative flex">
                    <MenuButton
                        className={tabClass(
                            hidden.some((tab) => tab.id === active),
                            true,
                        )}
                    >
                        <FontAwesomeIcon icon={faEllipsis} className="size-3.5" />
                        Más
                    </MenuButton>
                    <MenuItems
                        anchor="bottom end"
                        className="z-50 mt-1 w-52 rounded-md border border-gray-200 bg-white py-1 text-sm shadow-lg focus:outline-none dark:border-gray-700 dark:bg-gray-800"
                    >
                        {hidden.map((tab) => (
                            <MenuItem key={tab.id} disabled={!tab.href}>
                                {tab.href ? (
                                    <Link
                                        href={tab.href(nav)}
                                        className="flex items-center gap-2 px-3 py-2 data-focus:bg-gray-100 dark:data-focus:bg-gray-700"
                                    >
                                        <FontAwesomeIcon icon={tab.icon} className="w-4 text-gray-500" />
                                        {tab.label}
                                    </Link>
                                ) : (
                                    <span
                                        title={SOON}
                                        className="flex items-center gap-2 px-3 py-2 text-gray-400 dark:text-gray-600"
                                    >
                                        <FontAwesomeIcon icon={tab.icon} className="w-4" />
                                        {tab.label}
                                    </span>
                                )}
                            </MenuItem>
                        ))}
                    </MenuItems>
                </Menu>
            )}
        </div>
    );
}

/** The tabs of the level the page belongs to. Pages outside the hierarchy (connections, errors) have none. */
export default function LevelTabs({ nav }: { nav: Nav | undefined }) {
    const { component, props } = usePage();
    const entry = pageEntry(component, nav);
    const audit = props.isRoot && props.auditing;

    if (!entry) {
        return null;
    }

    const here = nav ?? { database: '' };
    const tabs = TABS[entry.level].filter(
        (tab) =>
            (!tab.rootAudit || audit) && (!tab.kinds || (here.kind !== undefined && tab.kinds.includes(here.kind))),
    );

    return <Tabs key={entry.level} tabs={tabs} active={entry.tab} nav={here} />;
}
