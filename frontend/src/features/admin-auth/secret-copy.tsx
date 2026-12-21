"use client";

import { Check, Copy } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui";
import { messages } from "@/lib/messages";

/** Rahasia 2FA dalam kelompok 4 karakter dengan tombol salin (R8.2). */
export function SecretCopy({ secret }: { secret: string }) {
  const [copied, setCopied] = useState(false);
  const grouped = secret.replace(/(.{4})/g, "$1 ").trim();
  return (
    <div className="flex w-full flex-col items-center gap-2 text-center">
      <p className="text-sm font-semibold">{messages.auth.enrollSecretLabel}</p>
      <code className="rounded-field bg-surface px-3 py-2 font-mono text-base tracking-wider break-all">
        {grouped}
      </code>
      <Button
        variant="outline"
        size="sm"
        onClick={() => {
          void navigator.clipboard.writeText(secret).then(() => {
            setCopied(true);
          });
        }}
      >
        {copied ? (
          <Check aria-hidden="true" className="size-4" />
        ) : (
          <Copy aria-hidden="true" className="size-4" />
        )}
        {copied ? messages.common.copied : messages.common.copy}
      </Button>
    </div>
  );
}
