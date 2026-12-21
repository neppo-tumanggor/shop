import type { Metadata, Viewport } from "next";
import { Plus_Jakarta_Sans } from "next/font/google";
import type { ReactNode } from "react";

import { messages } from "@/lib/messages";
import { DEFAULT_PRIMARY, themeStyle } from "@/lib/theme";

import "@/styles/globals.css";

const font = Plus_Jakarta_Sans({
  subsets: ["latin"],
  weight: ["400", "500", "600", "700"],
  display: "swap",
  variable: "--font-plus-jakarta",
});

export const metadata: Metadata = {
  title: { default: messages.store.name, template: `%s · ${messages.store.name}` },
  description: messages.store.placeholderBody,
};

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
};

/** Tata letak akar: bahasa Indonesia, font, tema bawaan. */
export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="id" className={font.variable} style={themeStyle(DEFAULT_PRIMARY)}>
      <body>{children}</body>
    </html>
  );
}
