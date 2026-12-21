import { render, type RenderResult } from "@testing-library/react";
import type { ReactElement } from "react";
import { axe } from "vitest-axe";

import { ToastProvider } from "@/components/ui";

/** Merender dengan penyedia Toast yang dipakai aplikasi. */
export function renderWithProviders(ui: ReactElement): RenderResult {
  return render(<ToastProvider>{ui}</ToastProvider>);
}

/** Menjalankan axe pada seluruh dokumen (portal ikut terperiksa). */
export async function checkA11y(): Promise<unknown> {
  return axe(document.body, {
    rules: { "color-contrast": { enabled: false }, region: { enabled: false } },
  });
}
