"use client";

import { useCallback, useEffect, useState } from "react";

/**
 * Hitung mundur detik (R5.3). `start(n)` memulai dari `n`; `remaining` turun satu per detik
 * dan berhenti tepat di 0 (tidak pernah negatif). Pembersihan timer otomatis.
 */
export function useCountdown(): { remaining: number; start: (seconds: number) => void } {
  const [remaining, setRemaining] = useState(0);

  useEffect(() => {
    if (remaining <= 0) return;
    const id = setTimeout(() => {
      setRemaining((value) => Math.max(0, value - 1));
    }, 1000);
    return () => {
      clearTimeout(id);
    };
  }, [remaining]);

  const start = useCallback((seconds: number) => {
    setRemaining(Math.max(0, Math.floor(seconds)));
  }, []);

  return { remaining, start };
}
