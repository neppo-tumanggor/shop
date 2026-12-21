"use client";

import { Tabs as BaseTabs } from "@base-ui/react/tabs";
import type { ReactNode } from "react";

/** Satu tab beserta isinya. */
export type TabItem = { value: string; label: string; content: ReactNode };

/** Tab dengan navigasi panah keyboard sesuai pola WAI-ARIA. */
export function Tabs({
  tabs,
  defaultValue,
  label,
}: {
  tabs: readonly TabItem[];
  defaultValue?: string;
  label: string;
}) {
  const first = tabs[0]?.value;
  return (
    <BaseTabs.Root defaultValue={defaultValue ?? first}>
      <BaseTabs.List aria-label={label} className="flex gap-1 border-b border-border">
        {tabs.map((tab) => (
          <BaseTabs.Tab
            key={tab.value}
            value={tab.value}
            className="transition-base min-h-11 border-b-2 border-transparent px-4 font-semibold text-text-muted data-active:border-primary data-active:text-text"
          >
            {tab.label}
          </BaseTabs.Tab>
        ))}
      </BaseTabs.List>
      {tabs.map((tab) => (
        <BaseTabs.Panel key={tab.value} value={tab.value} className="pt-4">
          {tab.content}
        </BaseTabs.Panel>
      ))}
    </BaseTabs.Root>
  );
}
