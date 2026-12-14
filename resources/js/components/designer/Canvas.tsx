import '@xyflow/react/dist/style.css';
import { faKey, faLink, faTable } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Link } from '@inertiajs/react';
import {
    Background,
    ConnectionMode,
    Controls,
    Handle,
    MarkerType,
    MiniMap,
    Position,
    ReactFlow,
    useNodesState,
    type Connection,
    type Edge,
    type Node,
    type NodeProps,
} from '@xyflow/react';
import clsx from 'clsx';
import { useRef, useState } from 'react';
import { sendJson } from '../../lib/api';
import { useDark } from '../../lib/appearance';
import { autoLayout, handleColumn, handleId, tableKey } from '../../lib/diagram';
import { urls } from '../../lib/navigation';
import type { Diagram, DiagramColumn, DiagramPositions, DiagramTable } from '../../types';

type TableData = {
    table: DiagramTable;
    title: string;
    href: string;
    columns: DiagramColumn[];
    /** The columns that point at another table. */
    foreign: Set<string>;
};

type TableNode = Node<TableData, 'table'>;

/** What was dragged from, and what it was dropped on. */
export interface Drawn {
    table: DiagramTable;
    column: string;
    target: DiagramTable;
    targetColumn: string;
}

function TableCard({ data }: NodeProps<TableNode>) {
    const hidden = data.table.columns.length - data.columns.length;

    return (
        <div className="w-64 rounded-lg border border-gray-300 bg-white text-xs shadow-sm dark:border-gray-600 dark:bg-gray-800">
            <div className="flex h-10 items-center gap-2 rounded-t-lg border-b border-gray-200 bg-blue-50 px-3 dark:border-gray-700 dark:bg-blue-950">
                <FontAwesomeIcon icon={faTable} className="text-blue-700 dark:text-blue-300" />
                <Link
                    href={data.href}
                    title={data.title}
                    className="nodrag min-w-0 truncate font-semibold hover:underline"
                >
                    {data.title}
                </Link>
            </div>
            <ul>
                {data.columns.map((column) => (
                    <li key={column.name} className="relative flex h-6 items-center gap-1.5 px-3">
                        <Handle type="source" position={Position.Left} id={handleId('l', column.name)} />
                        <span className="w-3 shrink-0 text-center">
                            {column.primaryKey ? (
                                <FontAwesomeIcon icon={faKey} className="text-amber-600" title="Clave primaria" />
                            ) : (
                                data.foreign.has(column.name) && (
                                    <FontAwesomeIcon icon={faLink} className="text-gray-500" title="Clave foránea" />
                                )
                            )}
                        </span>
                        <span className={clsx('min-w-0 truncate', column.notNull && 'font-semibold')}>
                            {column.name}
                        </span>
                        <span
                            className="ml-auto max-w-24 shrink-0 truncate pl-2 text-gray-500 dark:text-gray-400"
                            title={`${column.type}${column.notNull ? ' NOT NULL' : ''}`}
                        >
                            {column.type}
                        </span>
                        <Handle type="source" position={Position.Right} id={handleId('r', column.name)} />
                    </li>
                ))}
                {hidden > 0 && (
                    <li className="flex h-6 items-center px-3 text-gray-500 dark:text-gray-400">
                        y {hidden} {hidden === 1 ? 'columna más' : 'columnas más'}
                    </li>
                )}
            </ul>
        </div>
    );
}

const nodeTypes = { table: TableCard };

function build(
    database: string,
    diagram: Diagram,
    positions: DiagramPositions,
    keysOnly: boolean,
    qualified: boolean,
): TableNode[] {
    const foreign = new Map<string, Set<string>>();
    const referenced = new Map<string, Set<string>>();
    const note = (map: Map<string, Set<string>>, key: string, columns: string[]) =>
        map.set(key, new Set([...(map.get(key) ?? []), ...columns]));

    for (const key of diagram.foreignKeys) {
        note(foreign, tableKey(key.schema, key.table), key.columns);
        note(referenced, tableKey(key.targetSchema, key.targetTable), key.targetColumns);
    }

    const automatic = autoLayout(diagram.tables, diagram.foreignKeys);

    return diagram.tables.map((table) => {
        const id = tableKey(table.schema, table.name);
        const [x, y] = positions[id] ?? automatic[id];
        const columns = keysOnly
            ? table.columns.filter(
                  (column) =>
                      column.primaryKey || foreign.get(id)?.has(column.name) || referenced.get(id)?.has(column.name),
              )
            : table.columns;

        return {
            id,
            type: 'table',
            position: { x, y },
            data: {
                table,
                columns,
                title: qualified ? `${table.schema}.${table.name}` : table.name,
                href: urls.relation(database, table.schema, table.kind, table.name),
                foreign: foreign.get(id) ?? new Set<string>(),
            },
        };
    });
}

const placed = (nodes: TableNode[]): DiagramPositions =>
    Object.fromEntries(nodes.map((node) => [node.id, [Math.round(node.position.x), Math.round(node.position.y)]]));

/** A line from the referencing column to the referenced one, on whichever sides face each other. */
function lines(diagram: Diagram, nodes: TableNode[]): Edge[] {
    const at = new Map(nodes.map((node) => [node.id, node.position.x]));

    return diagram.foreignKeys.flatMap((key) => {
        const source = tableKey(key.schema, key.table);
        const target = tableKey(key.targetSchema, key.targetTable);
        const from = at.get(source);
        const to = at.get(target);

        if (from === undefined || to === undefined) {
            return [];
        }

        const leftward = to < from;

        return {
            id: `${source}|${key.name}`,
            source,
            target,
            sourceHandle: handleId(leftward ? 'l' : 'r', key.columns[0]),
            targetHandle: handleId(leftward ? 'r' : 'l', key.targetColumns[0]),
            type: 'smoothstep',
            markerEnd: { type: MarkerType.ArrowClosed },
            label: key.columns.length > 1 ? `(${key.columns.join(', ')})` : undefined,
            ariaLabel: `${key.table} (${key.columns.join(', ')}) apunta a ${key.targetTable}`,
        };
    });
}

export default function Canvas({
    database,
    diagram,
    positions,
    keysOnly,
    qualified,
    onDraw,
}: {
    database: string;
    diagram: Diagram;
    positions: DiagramPositions;
    keysOnly: boolean;
    /** Whether tables of several schemas can be on the drawing. */
    qualified: boolean;
    onDraw: (drawn: Drawn) => void;
}) {
    const dark = useDark();
    const [nodes, setNodes, onNodesChange] = useNodesState<TableNode>(
        build(database, diagram, positions, keysOnly, qualified),
    );
    const [shown, setShown] = useState({ diagram, keysOnly });
    const [failure, setFailure] = useState('');
    const saving = useRef<Promise<unknown>>(Promise.resolve());

    // A new key or column redraws the cards where they are now.
    if (shown.diagram !== diagram || shown.keysOnly !== keysOnly) {
        setShown({ diagram, keysOnly });
        setNodes((current) => build(database, diagram, { ...positions, ...placed(current) }, keysOnly, qualified));
    }

    // All of them, so what was never moved doesn't shift when a table appears. One save after another: the server
    // merges each into what it has.
    const save = (moved: TableNode[]) => {
        const moves = new Map(moved.map((node) => [node.id, node]));
        const payload = JSON.stringify(placed(nodes.map((node) => moves.get(node.id) ?? node)));

        saving.current = saving.current
            .then(() => sendJson('POST', urls.designerLayout(database), { payload }))
            .then(() => setFailure(''))
            .catch((error: Error) => setFailure(`No se guardaron las posiciones: ${error.message}`));
    };

    const connect = ({ source, sourceHandle, target, targetHandle }: Connection) => {
        const from = nodes.find((node) => node.id === source);
        const to = nodes.find((node) => node.id === target);

        if (from && to && sourceHandle && targetHandle) {
            onDraw({
                table: from.data.table,
                column: handleColumn(sourceHandle),
                target: to.data.table,
                targetColumn: handleColumn(targetHandle),
            });
        }
    };

    return (
        <>
            {failure && (
                <p role="alert" className="mb-2 text-sm text-red-700 dark:text-red-300">
                    {failure}
                </p>
            )}
            <div className="h-[calc(100dvh-19rem)] min-h-96 overflow-hidden rounded-lg border border-gray-200 bg-gray-50 dark:border-gray-700 dark:bg-gray-900">
                <ReactFlow
                    nodes={nodes}
                    edges={lines(diagram, nodes)}
                    nodeTypes={nodeTypes}
                    onNodesChange={onNodesChange}
                    onNodeDragStop={(_, __, moved) => save(moved)}
                    onConnect={connect}
                    isValidConnection={({ source, sourceHandle, target, targetHandle }) =>
                        // A foreign table can neither have a foreign key nor be the end of one.
                        [source, target].every(
                            (id) => nodes.find((node) => node.id === id)?.data.table.kind === 'tables',
                        ) && !(source === target && sourceHandle?.slice(2) === targetHandle?.slice(2))
                    }
                    connectionMode={ConnectionMode.Loose}
                    forceColorMode={dark ? 'dark' : 'light'}
                    // Nothing here deletes a table: a key press must not take its card away either.
                    deleteKeyCode={null}
                    minZoom={0.1}
                    fitView
                    fitViewOptions={{ maxZoom: 1 }}
                >
                    <Background />
                    <Controls showInteractive={false} />
                    <MiniMap pannable zoomable className="!hidden md:!block" />
                </ReactFlow>
            </div>
        </>
    );
}
