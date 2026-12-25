"use client";

import { Search } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

import { api } from "@/lib/api/client";
import { messages } from "@/lib/messages";

import type { Suggestions } from "./types";

/** Jeda mengetik sebelum meminta saran (R6.2). */
export const SUGGEST_DELAY_MS = 250;
/** Panjang minimum untuk meminta saran (R6.2). */
export const SUGGEST_MIN_CHARS = 2;

type Entry = { key: string; label: string; href: string; group: "product" | "category" };

function toEntries(s: Suggestions): Entry[] {
  return [
    ...s.categories.map((c) => ({
      key: `c-${c.slug}`,
      label: c.name,
      href: `/c/${c.slug}`,
      group: "category" as const,
    })),
    ...s.products.map((p) => ({
      key: `p-${p.slug}`,
      label: p.name,
      href: `/p/${p.slug}`,
      group: "product" as const,
    })),
  ];
}

/**
 * Kolom pencarian: awalnya formulir GET biasa ke `/cari` (bekerja tanpa JavaScript, R6.4),
 * kemudian ditingkatkan menjadi combobox WAI-ARIA dengan saran. Jawaban yang terlambat tidak
 * menimpa saran terbaru (nomor urut + pembatalan), dan kegagalan saran diam saja (R6.2 sampai 6.4).
 */
export function SearchBox({
  initialQuery = "",
  idPrefix,
}: {
  initialQuery?: string;
  idPrefix?: string;
}) {
  const m = messages.store.search;
  const router = useRouter();
  const generated = useId();
  const base = idPrefix ?? generated;
  const listId = `${base}-saran`;
  const [text, setText] = useState(initialQuery);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const sequence = useRef(0);
  const controller = useRef<AbortController | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
      controller.current?.abort();
    },
    [],
  );

  function request(value: string) {
    controller.current?.abort();
    sequence.current += 1;
    const mine = sequence.current;
    const abort = new AbortController();
    controller.current = abort;
    api
      .GET("/search/suggestions", { params: { query: { q: value } }, signal: abort.signal })
      .then((result) => {
        if (mine !== sequence.current || !result.data) return;
        setEntries(toEntries(result.data));
        setActive(-1);
        setOpen(true);
      })
      .catch(() => {
        // Saran bersifat tambahan: kegagalan tidak boleh mengganggu pencarian biasa (R6.4).
      });
  }

  function onChange(value: string) {
    setText(value);
    if (timer.current) clearTimeout(timer.current);
    if (value.trim().length < SUGGEST_MIN_CHARS) {
      controller.current?.abort();
      sequence.current += 1;
      setEntries([]);
      setOpen(false);
      return;
    }
    timer.current = setTimeout(() => {
      request(value.trim());
    }, SUGGEST_DELAY_MS);
  }

  function close() {
    setOpen(false);
    setActive(-1);
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      if (open) {
        event.preventDefault();
        close();
      }
      return;
    }
    if (!open || entries.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((i) => (i + 1) % entries.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((i) => (i <= 0 ? entries.length - 1 : i - 1));
    } else if (event.key === "Enter" && active >= 0) {
      event.preventDefault();
      const entry = entries[active];
      if (entry) {
        close();
        router.push(entry.href);
      }
    }
  }

  const expanded = open && entries.length > 0;
  return (
    <form role="search" action="/cari" method="get" className="relative">
      <label htmlFor={`${base}-q`} className="sr-only">
        {m.label}
      </label>
      <div className="flex items-center">
        <input
          id={`${base}-q`}
          name="q"
          type="search"
          role="combobox"
          aria-expanded={expanded}
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={active >= 0 ? `${base}-opt-${String(active)}` : undefined}
          autoComplete="off"
          placeholder={m.placeholder}
          value={text}
          onChange={(event) => {
            onChange(event.target.value);
          }}
          onKeyDown={onKeyDown}
          onBlur={() => {
            // Beri waktu klik pada saran sebelum menutup.
            setTimeout(close, 150);
          }}
          className="min-h-11 w-full rounded-l-field border border-border bg-bg px-3"
        />
        <button
          type="submit"
          aria-label={m.submit}
          className="inline-flex min-h-11 min-w-11 items-center justify-center rounded-r-field bg-primary text-primary-foreground"
        >
          <Search aria-hidden="true" className="size-5" />
        </button>
      </div>
      <ul
        id={listId}
        role="listbox"
        aria-label={m.suggestions}
        hidden={!expanded}
        className="absolute inset-x-0 top-full z-30 mt-1 max-h-80 overflow-auto rounded-card border border-border bg-bg shadow-lg"
      >
        {entries.map((entry, i) => (
          <li
            key={entry.key}
            id={`${base}-opt-${String(i)}`}
            role="option"
            aria-selected={i === active}
            onMouseDown={(event) => {
              event.preventDefault();
              close();
              router.push(entry.href);
            }}
            className={`flex min-h-11 cursor-pointer items-center justify-between gap-2 px-3 text-sm ${i === active ? "bg-surface" : ""}`}
          >
            <span>{entry.label}</span>
            <span className="text-xs text-text-muted">
              {entry.group === "product" ? m.productGroup : m.categoryGroup}
            </span>
          </li>
        ))}
      </ul>
      <p role="status" aria-live="polite" className="sr-only">
        {expanded ? m.suggestionsCount(entries.length) : ""}
      </p>
    </form>
  );
}
