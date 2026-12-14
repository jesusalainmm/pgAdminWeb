import { faCode, faPen, faPlus } from '@fortawesome/free-solid-svg-icons';
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome';
import { Head, Link } from '@inertiajs/react';
import clsx from 'clsx';
import { useState, type ReactNode } from 'react';
import PartitionSection from '../../components/objects/PartitionSection';
import SecuritySection from '../../components/objects/SecuritySection';
import SequenceDialog from '../../components/objects/SequenceDialog';
import TriggerSection from '../../components/objects/TriggerSection';
import ViewSection from '../../components/objects/ViewSection';
import ColumnDialog from '../../components/structure/ColumnDialog';
import ConstraintDialog from '../../components/structure/ConstraintDialog';
import DdlDialog from '../../components/structure/DdlDialog';
import { DropDialog, RenameDialog, ValidateDialog } from '../../components/structure/DesignDialogs';
import IndexDialog from '../../components/structure/IndexDialog';
import { Button } from '../../components/ui/form';
import { Card, PageHeader } from '../../components/ui/PageHeader';
import { Badge, EmptyRow, Table, Tbody, Td, Th, Thead } from '../../components/ui/Table';
import { formatBytes, formatMoment } from '../../lib/format';
import { urls } from '../../lib/navigation';
import {
    KIND_SINGULAR,
    type ConstraintKind,
    type Nav,
    type Partitioning,
    type RelationInfo,
    type RelationStructure,
    type RowSecurity,
    type TableColumn,
    type TableConstraint,
    type TableIndex,
    type TriggerFunction,
    type ViewInfo,
} from '../../types';

const CONSTRAINT_LABELS: Record<ConstraintKind, string> = {
    'primary-key': 'Clave primaria',
    unique: 'Única',
    foreign: 'Clave foránea',
    check: 'Comprobación',
    exclusion: 'Exclusión',
};

function Section({
    title,
    count,
    action,
    children,
}: {
    title: string;
    count?: number;
    action?: ReactNode;
    children: ReactNode;
}) {
    return (
        <section className="mt-6">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <h2 className="text-base font-semibold">
                    {title}
                    {count !== undefined && <span className="ml-2 text-sm font-normal text-gray-500">{count}</span>}
                </h2>
                {action}
            </div>
            {children}
        </section>
    );
}

/** The links at the end of a row that change it. */
function RowActions({ children }: { children: ReactNode }) {
    return (
        <Td className="text-right whitespace-nowrap">
            <span className="inline-flex gap-3">{children}</span>
        </Td>
    );
}

function ActionLink({ onClick, danger, children }: { onClick: () => void; danger?: boolean; children: ReactNode }) {
    return (
        <button
            type="button"
            onClick={onClick}
            className={clsx(
                'text-sm hover:underline',
                danger ? 'text-red-700 dark:text-red-400' : 'text-blue-700 dark:text-blue-300',
            )}
        >
            {children}
        </button>
    );
}

/** What is open over the page: a dialog to change the structure, with what it acts on. */
type Dialog =
    | { type: 'column'; column?: TableColumn }
    | { type: 'drop-column'; column: TableColumn }
    | { type: 'index' }
    | { type: 'rename-index'; index: TableIndex }
    | { type: 'drop-index'; index: TableIndex }
    | { type: 'constraint' }
    | { type: 'rename-constraint'; constraint: TableConstraint }
    | { type: 'validate-constraint'; constraint: TableConstraint }
    | { type: 'drop-constraint'; constraint: TableConstraint };

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="min-w-0">
            <dt className="text-xs text-gray-500 dark:text-gray-400">{label}</dt>
            <dd className="text-sm break-words">{children}</dd>
        </div>
    );
}

const code = 'font-mono text-xs break-all';

/** A `bigint` written with thousands separators, without losing digits to a JavaScript number. */
const whole = (value: string) => BigInt(value).toLocaleString('es');

export default function Show({
    nav,
    relation,
    structure,
    index_methods: indexMethods,
    view,
    security,
    partitioning,
    roles,
    trigger_functions: triggerFunctions,
}: {
    nav: Nav;
    relation: RelationInfo;
    structure: RelationStructure;
    index_methods: string[];
    view: ViewInfo | null;
    security: RowSecurity | null;
    partitioning: Partitioning | null;
    roles: string[];
    trigger_functions: TriggerFunction[];
}) {
    const [alteringSequence, setAlteringSequence] = useState(false);
    const [showingCreate, setShowingCreate] = useState(false);
    const [dialog, setDialog] = useState<Dialog | null>(null);
    const database = nav.database;
    const schema = nav.schema ?? '';
    const name = nav.object ?? '';
    const { columns, indexes, constraints, triggers, referencedBy, sizes, activity, sequence } = structure;
    const stored = relation.kind === 'tables' || relation.kind === 'materialized-views';
    const isSequence = relation.kind === 'sequences';
    // Only a table can be changed from here: views, sequences and foreign tables have their own statements.
    const editable = relation.kind === 'tables';
    const closeDialog = () => setDialog(null);
    const columnNames = columns.map((column) => column.name);

    // Which constraints each column takes part in, for the badges next to its name.
    const keyKinds = new Map<string, Set<ConstraintKind>>();

    for (const constraint of constraints) {
        for (const column of constraint.columns) {
            keyKinds.set(column, (keyKinds.get(column) ?? new Set()).add(constraint.kind));
        }
    }

    return (
        <>
            <Head title={`${name} · ${schema}`} />
            <PageHeader
                title={`${KIND_SINGULAR[relation.kind]} ${name}`}
                subtitle={`${schema}, en la base de datos ${database}`}
            >
                <Button variant="secondary" onClick={() => setShowingCreate(true)}>
                    <FontAwesomeIcon icon={faCode} />
                    Mostrar CREATE
                </Button>
            </PageHeader>

            <Card>
                <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
                    <Fact label="Propietario">{relation.owner}</Fact>
                    {relation.estimatedRows !== null && !isSequence && (
                        <Fact label="Filas (estimadas)">{relation.estimatedRows.toLocaleString('es')}</Fact>
                    )}
                    {stored && (
                        <>
                            <Fact label="Tamaño total">{formatBytes(sizes.total)}</Fact>
                            <Fact label="Datos / índices">
                                {formatBytes(sizes.table)} / {formatBytes(sizes.indexes)}
                            </Fact>
                        </>
                    )}
                    {activity && (
                        <>
                            <Fact label="Filas vivas / muertas">
                                {activity.liveRows.toLocaleString('es')} / {activity.deadRows.toLocaleString('es')}
                            </Fact>
                            <Fact label="Último VACUUM">{formatMoment(activity.lastVacuum)}</Fact>
                            <Fact label="Último ANALYZE">{formatMoment(activity.lastAnalyze)}</Fact>
                        </>
                    )}
                    {structure.partitionOf && (
                        <Fact label="Partición de">
                            <span className={code}>{structure.partitionOf}</span>
                        </Fact>
                    )}
                    {structure.partitionKey && (
                        <Fact label="Particionada por">
                            <span className={code}>{structure.partitionKey}</span>
                        </Fact>
                    )}
                    {relation.comment && (
                        <div className="sm:col-span-2 lg:col-span-4">
                            <Fact label="Comentario">
                                <span className="whitespace-pre-line">{relation.comment}</span>
                            </Fact>
                        </div>
                    )}
                </dl>
            </Card>

            {sequence && (
                <Section
                    title="Secuencia"
                    action={
                        <Button variant="secondary" onClick={() => setAlteringSequence(true)}>
                            <FontAwesomeIcon icon={faPen} />
                            Modificar
                        </Button>
                    }
                >
                    <Card>
                        <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
                            <Fact label="Tipo">{sequence.dataType}</Fact>
                            <Fact label="Inicio">{whole(sequence.start)}</Fact>
                            <Fact label="Incremento">{whole(sequence.increment)}</Fact>
                            <Fact label="Mínimo">{whole(sequence.min)}</Fact>
                            <Fact label="Máximo">{whole(sequence.max)}</Fact>
                            <Fact label="Caché">{whole(sequence.cache)}</Fact>
                            <Fact label="Cíclica">{sequence.cycle ? 'Sí' : 'No'}</Fact>
                            <Fact label="Último valor">
                                {sequence.lastValue === null ? 'Aún sin usar' : whole(sequence.lastValue)}
                            </Fact>
                        </dl>
                    </Card>
                </Section>
            )}

            {view && <ViewSection database={database} schema={schema} name={name} view={view} />}

            {!isSequence && (
                <Section
                    title="Columnas"
                    count={columns.length}
                    action={
                        editable && (
                            <Button variant="secondary" onClick={() => setDialog({ type: 'column' })}>
                                <FontAwesomeIcon icon={faPlus} />
                                Añadir columna
                            </Button>
                        )
                    }
                >
                    <Table>
                        <Thead>
                            <Th className="w-10">#</Th>
                            <Th>Nombre</Th>
                            <Th>Tipo</Th>
                            <Th>Nulo</Th>
                            <Th>Por defecto</Th>
                            <Th>Intercalación</Th>
                            <Th>Comentario</Th>
                            {editable && <Th className="text-right">Acciones</Th>}
                        </Thead>
                        <Tbody>
                            {columns.length === 0 && <EmptyRow columns={editable ? 8 : 7}>Sin columnas.</EmptyRow>}
                            {columns.map((column) => {
                                const kinds = keyKinds.get(column.name);

                                return (
                                    <tr key={column.number}>
                                        <Td className="text-gray-500 tabular-nums">{column.number}</Td>
                                        <Td>
                                            <span className="font-medium break-all">{column.name}</span>
                                            <span className="ml-2 inline-flex flex-wrap gap-1 align-middle">
                                                {kinds?.has('primary-key') && <Badge tone="amber">PK</Badge>}
                                                {kinds?.has('foreign') && <Badge tone="blue">FK</Badge>}
                                                {kinds?.has('unique') && <Badge>único</Badge>}
                                            </span>
                                        </Td>
                                        <Td className={code}>{column.dataType}</Td>
                                        <Td>{column.notNull ? 'No' : 'Sí'}</Td>
                                        <Td>
                                            {column.identity && (
                                                <Badge tone="green">
                                                    {column.identity === 'always'
                                                        ? 'IDENTITY ALWAYS'
                                                        : 'IDENTITY BY DEFAULT'}
                                                </Badge>
                                            )}
                                            {column.generated && (
                                                <div>
                                                    <Badge tone="green">
                                                        {column.generated.storage === 'stored'
                                                            ? 'GENERADA (almacenada)'
                                                            : 'GENERADA (virtual)'}
                                                    </Badge>
                                                    <div className={code}>{column.generated.expression}</div>
                                                </div>
                                            )}
                                            {column.default !== null && <span className={code}>{column.default}</span>}
                                        </Td>
                                        <Td className="text-gray-600 dark:text-gray-300">{column.collation}</Td>
                                        <Td className="max-w-xs text-gray-600 dark:text-gray-300">{column.comment}</Td>
                                        {editable && (
                                            <RowActions>
                                                <ActionLink onClick={() => setDialog({ type: 'column', column })}>
                                                    Modificar
                                                </ActionLink>
                                                <ActionLink
                                                    danger
                                                    onClick={() => setDialog({ type: 'drop-column', column })}
                                                >
                                                    Eliminar
                                                </ActionLink>
                                            </RowActions>
                                        )}
                                    </tr>
                                );
                            })}
                        </Tbody>
                    </Table>
                </Section>
            )}

            {(relation.kind === 'tables' || relation.kind === 'materialized-views') && (
                <Section
                    title="Índices"
                    count={indexes.length}
                    action={
                        editable && (
                            <Button variant="secondary" onClick={() => setDialog({ type: 'index' })}>
                                <FontAwesomeIcon icon={faPlus} />
                                Crear índice
                            </Button>
                        )
                    }
                >
                    <Table>
                        <Thead>
                            <Th>Nombre</Th>
                            <Th>Método</Th>
                            <Th>Columnas</Th>
                            <Th>Propiedades</Th>
                            <Th className="text-right">Tamaño</Th>
                            {editable && <Th className="text-right">Acciones</Th>}
                        </Thead>
                        <Tbody>
                            {indexes.length === 0 && <EmptyRow columns={editable ? 6 : 5}>Sin índices.</EmptyRow>}
                            {indexes.map((index) => (
                                <tr key={index.name}>
                                    <Td>
                                        <span className="font-medium break-all">{index.name}</span>
                                        <div className={`${code} mt-1 text-gray-500 dark:text-gray-400`}>
                                            {index.definition}
                                        </div>
                                    </Td>
                                    <Td>{index.method}</Td>
                                    <Td className={code}>
                                        {index.columns.map((column) => (
                                            <div key={column}>{column}</div>
                                        ))}
                                        {index.predicate && (
                                            <div className="mt-1 text-gray-500">WHERE {index.predicate}</div>
                                        )}
                                    </Td>
                                    <Td>
                                        <span className="inline-flex flex-wrap gap-1">
                                            {index.primary && <Badge tone="amber">primario</Badge>}
                                            {index.unique && !index.primary && <Badge tone="blue">único</Badge>}
                                            {index.clustered && <Badge tone="green">agrupado</Badge>}
                                            {!index.valid && <Badge tone="red">no válido</Badge>}
                                            {index.constraint && !index.primary && <Badge>restricción</Badge>}
                                        </span>
                                    </Td>
                                    <Td className="text-right whitespace-nowrap tabular-nums">
                                        {formatBytes(index.size)}
                                    </Td>
                                    {editable && (
                                        <RowActions>
                                            <ActionLink onClick={() => setDialog({ type: 'rename-index', index })}>
                                                Renombrar
                                            </ActionLink>
                                            {index.constraint ? (
                                                <span
                                                    className="text-xs text-gray-500"
                                                    title="Lo sostiene una restricción: se elimina con ella."
                                                >
                                                    de una restricción
                                                </span>
                                            ) : (
                                                <ActionLink
                                                    danger
                                                    onClick={() => setDialog({ type: 'drop-index', index })}
                                                >
                                                    Eliminar
                                                </ActionLink>
                                            )}
                                        </RowActions>
                                    )}
                                </tr>
                            ))}
                        </Tbody>
                    </Table>
                    {indexes.some((index) => !index.valid) && (
                        <p className="mt-2 text-sm text-amber-700 dark:text-amber-300">
                            Un índice «no válido» quedó a medias tras un CREATE INDEX CONCURRENTLY que falló: no se usa
                            y estorba. Elimínalo y vuelve a crearlo.
                        </p>
                    )}
                </Section>
            )}

            {(relation.kind === 'tables' || relation.kind === 'foreign-tables') && (
                <Section
                    title="Restricciones"
                    count={constraints.length}
                    action={
                        editable && (
                            <Button variant="secondary" onClick={() => setDialog({ type: 'constraint' })}>
                                <FontAwesomeIcon icon={faPlus} />
                                Añadir restricción
                            </Button>
                        )
                    }
                >
                    <Table>
                        <Thead>
                            <Th>Nombre</Th>
                            <Th>Tipo</Th>
                            <Th>Definición</Th>
                            <Th>Estado</Th>
                            {editable && <Th className="text-right">Acciones</Th>}
                        </Thead>
                        <Tbody>
                            {constraints.length === 0 && (
                                <EmptyRow columns={editable ? 5 : 4}>Sin restricciones.</EmptyRow>
                            )}
                            {constraints.map((constraint) => (
                                <tr key={constraint.name}>
                                    <Td className="font-medium break-all">{constraint.name}</Td>
                                    <Td>{CONSTRAINT_LABELS[constraint.kind]}</Td>
                                    <Td className={code}>
                                        {constraint.definition}
                                        <ReferenceLink database={database} constraint={constraint} />
                                    </Td>
                                    <Td>
                                        <span className="inline-flex flex-wrap gap-1">
                                            {!constraint.validated && <Badge tone="amber">sin validar</Badge>}
                                            {!constraint.enforced && <Badge tone="amber">no se aplica</Badge>}
                                            {constraint.deferrable && (
                                                <Badge>{constraint.deferred ? 'diferida' : 'diferible'}</Badge>
                                            )}
                                        </span>
                                    </Td>
                                    {editable && (
                                        <RowActions>
                                            {!constraint.validated && (
                                                <ActionLink
                                                    onClick={() =>
                                                        setDialog({ type: 'validate-constraint', constraint })
                                                    }
                                                >
                                                    Validar
                                                </ActionLink>
                                            )}
                                            <ActionLink
                                                onClick={() => setDialog({ type: 'rename-constraint', constraint })}
                                            >
                                                Renombrar
                                            </ActionLink>
                                            <ActionLink
                                                danger
                                                onClick={() => setDialog({ type: 'drop-constraint', constraint })}
                                            >
                                                Eliminar
                                            </ActionLink>
                                        </RowActions>
                                    )}
                                </tr>
                            ))}
                        </Tbody>
                    </Table>
                </Section>
            )}

            {referencedBy.length > 0 && (
                <Section title="Referenciada por" count={referencedBy.length}>
                    <Table>
                        <Thead>
                            <Th>Tabla</Th>
                            <Th>Restricción</Th>
                        </Thead>
                        <Tbody>
                            {referencedBy.map((referrer) => (
                                <tr key={`${referrer.schema}.${referrer.table}.${referrer.constraint}`}>
                                    <Td>
                                        <Link
                                            href={urls.relation(database, referrer.schema, 'tables', referrer.table)}
                                            className="text-blue-700 hover:underline dark:text-blue-300"
                                        >
                                            {referrer.schema}.{referrer.table}
                                        </Link>
                                    </Td>
                                    <Td className="break-all">{referrer.constraint}</Td>
                                </tr>
                            ))}
                        </Tbody>
                    </Table>
                </Section>
            )}

            {partitioning && (
                <PartitionSection database={database} schema={schema} name={name} partitioning={partitioning} />
            )}

            {(relation.kind === 'tables' || relation.kind === 'views' || relation.kind === 'foreign-tables') && (
                <TriggerSection
                    database={database}
                    schema={schema}
                    kind={relation.kind}
                    name={name}
                    triggers={triggers}
                    columns={columnNames}
                    functions={triggerFunctions}
                />
            )}

            {security && (
                <SecuritySection database={database} schema={schema} name={name} security={security} roles={roles} />
            )}

            {alteringSequence && sequence && (
                <SequenceDialog
                    database={database}
                    schema={schema}
                    existing={{ name, facts: sequence }}
                    onClose={() => setAlteringSequence(false)}
                />
            )}

            {showingCreate && (
                <DdlDialog database={database} schema={schema} names={[name]} onClose={() => setShowingCreate(false)} />
            )}

            {editable && dialog && (
                <StructureDialog
                    dialog={dialog}
                    database={database}
                    schema={schema}
                    table={name}
                    columns={columnNames}
                    indexMethods={indexMethods}
                    onClose={closeDialog}
                />
            )}
        </>
    );
}

/** A foreign key's target, as a link to its table. */
function ReferenceLink({ database, constraint }: { database: string; constraint: TableConstraint }) {
    const target = constraint.references;

    if (!target) {
        return null;
    }

    return (
        <div className="mt-1 font-sans text-sm">
            <Link
                href={urls.relation(database, target.schema, 'tables', target.table)}
                className="text-blue-700 hover:underline dark:text-blue-300"
            >
                Ir a {target.schema}.{target.table}
            </Link>
        </div>
    );
}

/** The dialog that `dialog` asks for. Each is mounted when it opens, so none keeps what was typed in the last one. */
function StructureDialog({
    dialog,
    database,
    schema,
    table,
    columns,
    indexMethods,
    onClose,
}: {
    dialog: Dialog;
    database: string;
    schema: string;
    table: string;
    columns: string[];
    indexMethods: string[];
    onClose: () => void;
}) {
    switch (dialog.type) {
        case 'column':
            return (
                <ColumnDialog
                    database={database}
                    schema={schema}
                    table={table}
                    column={dialog.column}
                    onClose={onClose}
                />
            );
        case 'drop-column':
            return (
                <DropDialog
                    title="Eliminar columna"
                    name={dialog.column.name}
                    url={urls.relationColumn(database, schema, table, dialog.column.name)}
                    warning={
                        <>
                            Se eliminará la columna <strong>{dialog.column.name}</strong> y todos sus valores. No se
                            puede deshacer.
                        </>
                    }
                    options={{ cascade: 'Eliminar también lo que dependa de ella (vistas, índices, restricciones)' }}
                    onClose={onClose}
                />
            );
        case 'index':
            return (
                <IndexDialog
                    database={database}
                    schema={schema}
                    table={table}
                    columns={columns}
                    methods={indexMethods}
                    onClose={onClose}
                />
            );
        case 'rename-index':
            return (
                <RenameDialog
                    title="Renombrar índice"
                    current={dialog.index.name}
                    url={urls.relationIndex(database, schema, table, dialog.index.name)}
                    onClose={onClose}
                />
            );
        case 'drop-index':
            return (
                <DropDialog
                    title="Eliminar índice"
                    name={dialog.index.name}
                    url={urls.relationIndex(database, schema, table, dialog.index.name)}
                    warning={
                        <>
                            Se eliminará el índice <strong>{dialog.index.name}</strong>. Los datos de la tabla no
                            cambian, pero las consultas que lo usaban pueden volverse más lentas.
                        </>
                    }
                    options={{ concurrently: true, cascade: 'Eliminar también lo que dependa de él' }}
                    onClose={onClose}
                />
            );
        case 'constraint':
            return (
                <ConstraintDialog
                    database={database}
                    schema={schema}
                    table={table}
                    columns={columns}
                    onClose={onClose}
                />
            );
        case 'rename-constraint':
            return (
                <RenameDialog
                    title="Renombrar restricción"
                    current={dialog.constraint.name}
                    url={urls.relationConstraint(database, schema, table, dialog.constraint.name)}
                    onClose={onClose}
                />
            );
        case 'validate-constraint':
            return (
                <ValidateDialog
                    name={dialog.constraint.name}
                    url={`${urls.relationConstraint(database, schema, table, dialog.constraint.name)}/validation`}
                    onClose={onClose}
                />
            );
        case 'drop-constraint':
            return (
                <DropDialog
                    title="Eliminar restricción"
                    name={dialog.constraint.name}
                    url={urls.relationConstraint(database, schema, table, dialog.constraint.name)}
                    warning={
                        <>
                            Se eliminará la restricción <strong>{dialog.constraint.name}</strong>
                            {dialog.constraint.kind === 'primary-key' || dialog.constraint.kind === 'unique'
                                ? ' y el índice que la sostiene'
                                : ''}
                            . Las filas dejarán de comprobarse contra ella.
                        </>
                    }
                    options={{ cascade: 'Eliminar también las claves foráneas que dependan de ella' }}
                    onClose={onClose}
                />
            );
    }
}
