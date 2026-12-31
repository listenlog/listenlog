export function SkeletonLine({ className = "h-4 w-full" }: { className?: string }) {
  return <div className={`animate-pulse bg-surface-alt rounded-xs ${className}`} aria-hidden="true" />;
}

export function SkeletonRows({ rows = 5, cols = 4 }: { rows?: number; cols?: number }) {
  return (
    <div className="flex flex-col gap-2.5 py-1" role="status" aria-label="Loading">
      {Array.from({ length: rows }).map((_, r) => (
        <div key={r} className="grid gap-3" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
          {Array.from({ length: cols }).map((_, c) => (
            <SkeletonLine key={c} className="h-4 w-full" />
          ))}
        </div>
      ))}
    </div>
  );
}

export function SkeletonCards({ count = 3 }: { count?: number }) {
  return (
    <div className="flex flex-col gap-2.5" role="status" aria-label="Loading">
      {Array.from({ length: count }).map((_, i) => (
        <div key={i} className="p-3.5 bg-bg border border-border flex flex-col gap-2">
          <div className="flex items-center justify-between gap-3">
            <SkeletonLine className="h-4 w-48" />
            <SkeletonLine className="h-4 w-28" />
          </div>
          <SkeletonLine className="h-3.5 w-32" />
        </div>
      ))}
    </div>
  );
}
