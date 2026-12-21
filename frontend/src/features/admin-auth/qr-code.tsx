"use client";

import { encode } from "uqr";
import { useMemo } from "react";

import { messages } from "@/lib/messages";

const QUIET = 2;

/** Kode QR sebagai SVG (dimuat malas lewat `next/dynamic`; tidak masuk bundel awal). */
export default function QrCode({ value }: { value: string }) {
  const path = useMemo(() => {
    const matrix = encode(value, { border: 0 }).data;
    let d = "";
    matrix.forEach((row, y) => {
      row.forEach((on, x) => {
        if (on) d += `M${String(x + QUIET)} ${String(y + QUIET)}h1v1h-1z`;
      });
    });
    return { d, size: matrix.length + QUIET * 2 };
  }, [value]);
  return (
    <svg
      role="img"
      aria-label={messages.auth.enrollQrLabel}
      viewBox={`0 0 ${String(path.size)} ${String(path.size)}`}
      className="size-48 rounded-field bg-white text-black"
      shapeRendering="crispEdges"
    >
      <path d={path.d} fill="currentColor" />
    </svg>
  );
}
