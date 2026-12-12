import clsx from 'clsx';
import { useState } from 'react';

/** A node of `EXPLAIN (FORMAT JSON)`; its keys are PostgreSQL's own names. */
interface PlanNode {
    'Node Type': string;
    'Total Cost'?: number;
    'Startup Cost'?: number;
    'Plan Rows'?: number;
    'Actual Rows'?: number;
    'Actual Total Time'?: number;
    'Actual Loops'?: number;
    Plans?: PlanNode[];
    [key: string]: unknown;
}

interface PlanRoot {
    Plan: PlanNode;
    'Planning Time'?: number;
    'Execution Time'?: number;
}

/** Shown in the line of the node, or computed from, so not repeated among the details. */
const SHOWN = new Set([
    'Node Type',
    'Plans',
    'Total Cost',
    'Startup Cost',
    'Plan Rows',
    'Plan Width',
    'Actual Rows',
    'Actual Total Time',
    'Actual Startup Time',
    'Actual Loops',
    'Relation Name',
    'Schema',
    'Alias',
    'Index Name',
    'Join Type',
    'Parent Relationship',
    'Parallel Aware',
    'Async Capable',
    'Disabled',
]);

const number = (value: number, digits = 0) =>
    value.toLocaleString('es', { maximumFractionDigits: digits, minimumFractionDigits: digits });

/** What a node costs counting what is under it: measured time over all its loops, or the planner's estimate. */
function total(node: PlanNode, analyzed: boolean): number {
    return analyzed ? (node['Actual Total Time'] ?? 0) * (node['Actual Loops'] ?? 1) : (node['Total Cost'] ?? 0);
}

function title(node: PlanNode): string {
    const parts = [node['Node Type']];
    const join = node['Join Type'];
    const relation = node['Relation Name'];
    const alias = node['Alias'];

    if (typeof join === 'string' && join !== 'Inner') {
        parts.push(`(${join})`);
    }

    if (typeof node['Index Name'] === 'string') {
        parts.push(`con ${node['Index Name']}`);
    }

    if (typeof relation === 'string') {
        parts.push(`en ${relation}${typeof alias === 'string' && alias !== relation ? ` ${alias}` : ''}`);
    }

    return parts.join(' ');
}

function detail(value: unknown): string {
    if (Array.isArray(value)) {
        return value.map(detail).join(', ');
    }

    return typeof value === 'object' && value !== null ? JSON.stringify(value) : String(value);
}

/** The planner was off by ten times or more: usually the cause of a bad plan. */
function misjudged(planned: number, actual: number): boolean {
    return Math.max(planned, actual) / Math.max(1, Math.min(planned, actual)) >= 10;
}

function Node({ node, analyzed, whole }: { node: PlanNode; analyzed: boolean; whole: number }) {
    const children = node.Plans ?? [];
    const own = Math.max(0, total(node, analyzed) - children.reduce((sum, child) => sum + total(child, analyzed), 0));
    const share = whole > 0 ? Math.min(1, own / whole) : 0;
    const planned = node['Plan Rows'] ?? 0;
    const actual = node['Actual Rows'];
    const loops = node['Actual Loops'] ?? 1;
    const details = Object.entries(node).filter(([key]) => !SHOWN.has(key) && node[key] !== 0);

    return (
        <li>
            <div
                className={clsx(
                    'rounded border bg-white px-3 py-2 dark:bg-gray-800',
                    share >= 0.5
                        ? 'border-red-400 dark:border-red-700'
                        : share >= 0.2
                          ? 'border-amber-400 dark:border-amber-700'
                          : 'border-gray-200 dark:border-gray-700',
                )}
            >
                <p className="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-sm">
                    <span className="font-medium break-all">{title(node)}</span>
                    <span className="text-xs text-gray-500 dark:text-gray-400">
                        coste {number(node['Startup Cost'] ?? 0, 2)}..{number(node['Total Cost'] ?? 0, 2)}
                    </span>
                    <span className="text-xs text-gray-500 dark:text-gray-400">filas estimadas {number(planned)}</span>
                    {analyzed && actual !== undefined && (
                        <>
                            <span
                                className={clsx(
                                    'text-xs',
                                    misjudged(planned, actual)
                                        ? 'font-semibold text-amber-700 dark:text-amber-300'
                                        : 'text-gray-500 dark:text-gray-400',
                                )}
                            >
                                reales {number(actual)}
                                {loops > 1 && ` × ${number(loops)} veces`}
                            </span>
                            <span className="text-xs font-semibold">{number(own, 3)} ms propios</span>
                        </>
                    )}
                </p>
                <div className="mt-1.5 flex items-center gap-2" title="Parte del total que gasta este nodo">
                    <div className="h-1.5 w-40 overflow-hidden rounded bg-gray-200 dark:bg-gray-700">
                        <div
                            className={clsx(
                                'h-full',
                                share >= 0.5 ? 'bg-red-500' : share >= 0.2 ? 'bg-amber-500' : 'bg-blue-500',
                            )}
                            style={{ width: `${share * 100}%` }}
                        />
                    </div>
                    <span className="text-xs text-gray-400 tabular-nums">{number(share * 100)} %</span>
                </div>
                {details.length > 0 && (
                    <details className="mt-1 text-xs">
                        <summary className="cursor-pointer text-gray-500 dark:text-gray-400">Detalles</summary>
                        <dl className="mt-1 grid grid-cols-[max-content_1fr] gap-x-3 gap-y-0.5">
                            {details.map(([key, value]) => (
                                <div key={key} className="contents">
                                    <dt className="text-gray-500 dark:text-gray-400">{key}</dt>
                                    <dd className="font-mono break-all">{detail(value)}</dd>
                                </div>
                            ))}
                        </dl>
                    </details>
                )}
            </div>
            {children.length > 0 && (
                <ul className="mt-2 ml-3 space-y-2 border-l-2 border-gray-300 pl-3 dark:border-gray-600">
                    {children.map((child, index) => (
                        <Node key={index} node={child} analyzed={analyzed} whole={whole} />
                    ))}
                </ul>
            )}
        </li>
    );
}

function parse(plan: string): PlanRoot | null {
    try {
        const parsed = JSON.parse(plan) as PlanRoot[];

        return parsed[0]?.Plan ? parsed[0] : null;
    } catch {
        return null;
    }
}

export default function ExplainTree({ plan, analyzed }: { plan: string; analyzed: boolean }) {
    const [raw, setRaw] = useState(false);
    const root = parse(plan);
    const times = [
        root?.['Planning Time'] === undefined ? null : `planificación ${number(root['Planning Time'], 3)} ms`,
        root?.['Execution Time'] === undefined ? null : `ejecución ${number(root['Execution Time'], 3)} ms`,
    ].filter(Boolean);

    return (
        <div className="space-y-3">
            <div className="flex flex-wrap items-baseline gap-x-3 text-sm text-gray-600 dark:text-gray-300">
                <span className="font-medium">
                    {analyzed ? 'Plan medido (EXPLAIN ANALYZE)' : 'Plan estimado (EXPLAIN)'}
                </span>
                {times.length > 0 && <span className="text-xs">{times.join(' · ')}</span>}
                <button type="button" onClick={() => setRaw((current) => !current)} className="text-xs underline">
                    {raw ? 'Ver árbol' : 'Ver JSON'}
                </button>
            </div>
            {analyzed && (
                <p className="text-xs text-gray-500 dark:text-gray-400">
                    La sentencia se ejecutó para medirla y sus cambios se deshicieron (las secuencias avanzan igual).
                </p>
            )}
            {raw || !root ? (
                <pre className="max-h-[60vh] overflow-auto rounded border border-gray-200 bg-white p-3 font-mono text-xs dark:border-gray-700 dark:bg-gray-800">
                    {plan}
                </pre>
            ) : (
                <ul className="overflow-x-auto">
                    <Node node={root.Plan} analyzed={analyzed} whole={total(root.Plan, analyzed)} />
                </ul>
            )}
        </div>
    );
}
