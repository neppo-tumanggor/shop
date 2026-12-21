"use client";

import dynamic from "next/dynamic";
import { Component, type ReactNode } from "react";

import { Skeleton } from "@/components/ui";

const QrCode = dynamic(() => import("./qr-code"), {
  ssr: false,
  loading: () => <Skeleton className="size-48" />,
});

class QrBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  override render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Memuat kode QR secara malas; bila gagal dimuat, rahasia teks tetap tampil di sekitarnya. */
export function LazyQr({ value }: { value: string }) {
  return (
    <QrBoundary>
      <QrCode value={value} />
    </QrBoundary>
  );
}
