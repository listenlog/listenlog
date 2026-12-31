import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";

const STACK_CREDITS = [
  { name: "Rust & Cargo", role: "Core engine, CLI, and HTTP server" },
  { name: "rusqlite (Bundled SQLite)", role: "Local-first WAL storage & analytics" },
  { name: "Axum & Tokio", role: "Async HTTP/SSE server & live scrobbler" },
  { name: "BLAKE3 & ts-rs", role: "Content hashing & Rust-to-TypeScript contracts" },
  { name: "React, Vite & Tailwind CSS", role: "Embedded Web Console" },
  { name: "TanStack (Query, Router, Virtual)", role: "Data caching, routing & 250k+ row virtualization" },
  { name: "Base UI (@base-ui/react)", role: "Accessible dialog and control primitives" },
  { name: "IBM Plex Sans & Mono", role: "Self-hosted technical typography (SIL OFL 1.1)" },
];

export function SettingsAbout() {
  const health = useQuery({ queryKey: ["health"], queryFn: api.health });

  return (
    <div className="flex flex-col gap-4">
      <section className="p-5 panel flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h2 className="section-label m-0">About ListenLog</h2>
            <p className="text-sm text-ink m-0 mt-1.5">
              A fast, local-first canonical listening history hub, normalizer, and converter written
              in Rust.
            </p>
          </div>
          <span className="tabular text-xs px-2.5 py-1 border border-accent-border bg-accent-soft text-accent">
            v0.4.0 · Schema v{health.data?.user_version ?? 5}
          </span>
        </div>

        <p className="text-xs text-muted m-0">
          ListenLog stores every imported play immutably in your local SQLite database, deduplicates
          overlapping plays deterministically, and never phones home or transmits telemetry.
        </p>

        <div className="flex flex-wrap gap-2 pt-1 text-xs">
          <a
            href="https://github.com/listenlog/listenlog"
            target="_blank"
            rel="noreferrer"
            className="px-3 py-1.5 border border-border bg-bg text-ink hover:border-accent hover:text-accent no-underline"
          >
            GitHub Repository ↗
          </a>
          <a
            href="https://github.com/listenlog/listenlog/issues"
            target="_blank"
            rel="noreferrer"
            className="px-3 py-1.5 border border-border bg-bg text-ink hover:border-accent hover:text-accent no-underline"
          >
            Report an Issue ↗
          </a>
          <a
            href="https://github.com/listenlog/listenlog/blob/main/CHANGELOG.md"
            target="_blank"
            rel="noreferrer"
            className="px-3 py-1.5 border border-border bg-bg text-ink hover:border-accent hover:text-accent no-underline"
          >
            Changelog ↗
          </a>
        </div>
      </section>

      <section className="p-5 panel flex flex-col gap-3">
        <h3 className="section-label m-0">License</h3>
        <p className="text-xs text-muted m-0">
          ListenLog is dual-licensed under your choice of the{" "}
          <strong className="text-ink">MIT License</strong> or the{" "}
          <strong className="text-ink">Apache License, Version 2.0</strong>. You may use, modify,
          and distribute this software under the terms of either license.
        </p>
      </section>

      <section className="p-5 panel flex flex-col gap-3">
        <h3 className="section-label m-0">Open-Source Credits</h3>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 text-xs">
          {STACK_CREDITS.map((c) => (
            <div key={c.name} className="p-2.5 bg-bg border border-border-subtle">
              <div className="font-medium text-ink">{c.name}</div>
              <div className="text-muted mt-0.5">{c.role}</div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
